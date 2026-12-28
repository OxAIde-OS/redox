//! greetd for Redox: the greetd IPC protocol over a unix socket, authentication through redox_users.
//! Own implementation (written from the protocol description). Usage:
//!
//!     greetd [--socket PATH] [--greeter-user NAME] [--autologin-blank] -- GREETER-COMMAND [ARGS...]
//!
//! It starts the greeter with GREETD_SOCK set, serves its requests, and when the greeter exits after a
//! successful start_session it starts that session as the user, waits for it and starts the greeter again.

mod auth;
mod conn;
mod proto;

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use auth::{Auth, RedoxUsers};
use conn::PendingSession;

const DEFAULT_SOCKET: &str = "/tmp/greetd.sock";

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_sig: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Wait for a child, polling so that a SIGTERM/SIGINT to greetd can stop it (the greeter's own children end with it).
fn wait_or_stop(child: &mut Child) -> std::io::Result<std::process::ExitStatus> {
    loop {
        if let Some(st) = child.try_wait()? {
            return Ok(st);
        }
        if STOP.load(Ordering::SeqCst) {
            let _ = child.kill();
            return child.wait();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn start_session(s: &PendingSession) -> std::io::Result<Child> {
    let acct = auth::account(&s.user)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no such user"))?;
    // XDG_RUNTIME_DIR like sp3-session: a private directory of the user
    let runtime = format!("/tmp/xdg-run-{}", acct.uid);
    let _ = std::fs::create_dir_all(&runtime);
    let _ = std::os::unix::fs::chown(&runtime, Some(acct.uid), Some(acct.gid));
    let _ = std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700));

    let mut cmd = Command::new(&s.cmd[0]);
    cmd.args(&s.cmd[1..])
        .uid(acct.uid)
        .gid(acct.gid)
        .current_dir(&acct.home)
        .env("USER", &acct.user)
        .env("LOGNAME", &acct.user)
        .env("UID", acct.uid.to_string())
        .env("GROUPS", acct.gid.to_string())
        .env("HOME", &acct.home)
        .env("SHELL", &acct.shell)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("XDG_SESSION_TYPE", "wayland");
    for kv in &s.env {
        if let Some((k, v)) = kv.split_once('=') {
            cmd.env(k, v);
        }
    }
    cmd.spawn()
}

fn main() {
    let mut socket = DEFAULT_SOCKET.to_string();
    let mut args = std::env::args().skip(1);
    let mut greeter: Vec<String> = Vec::new();
    let mut greeter_user: Option<String> = None;
    let mut autologin_blank = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--socket" => socket = args.next().expect("greetd: --socket needs a path"),
            "--autologin-blank" => autologin_blank = true,
            "--greeter-user" => greeter_user = Some(args.next().expect("greetd: --greeter-user needs a name")),
            "--" => {
                greeter = args.by_ref().collect();
                break;
            }
            _ => {
                eprintln!("usage: greetd [--socket PATH] [--greeter-user NAME] [--autologin-blank] -- GREETER-COMMAND [ARGS...]");
                std::process::exit(2);
            }
        }
    }
    if greeter.is_empty() {
        eprintln!("greetd: no greeter command");
        std::process::exit(2);
    }

    unsafe {
        libc::signal(libc::SIGTERM, on_term as extern "C" fn(libc::c_int) as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_term as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).unwrap_or_else(|e| panic!("greetd: binding {socket}: {e}"));
    let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));
    let auth: Arc<dyn Auth> = Arc::new(RedoxUsers);
    let pending: Arc<Mutex<Option<PendingSession>>> = Arc::new(Mutex::new(None));

    {
        let (auth, pending) = (auth.clone(), pending.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (auth, pending) = (auth.clone(), pending.clone());
                std::thread::spawn(move || conn::serve(stream, &*auth, &pending, autologin_blank));
            }
        });
    }

    while !STOP.load(Ordering::SeqCst) {
        *pending.lock().unwrap() = None;
        eprintln!("greetd: starting the greeter {:?}", greeter);
        let started = std::time::Instant::now();
        let mut gcmd = Command::new(&greeter[0]);
        gcmd.args(&greeter[1..]).env("GREETD_SOCK", &socket);
        if let Some(name) = &greeter_user {
            match auth::account(name) {
                Some(a) => {
                    let runtime = format!("/tmp/xdg-run-{}", a.uid);
                    let _ = std::fs::create_dir_all(&runtime);
                    let _ = std::os::unix::fs::chown(&runtime, Some(a.uid), Some(a.gid));
                    let _ = std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700));
                    // XDG dirs of the greeter user (the parent's, e.g. root's, would be inherited otherwise and not writable)
                    let dirs = [
                        ("XDG_CONFIG_HOME", format!("{}/.config", a.home)),
                        ("XDG_DATA_HOME", format!("{}/.local/share", a.home)),
                        ("XDG_CACHE_HOME", format!("{}/.cache", a.home)),
                        ("XDG_STATE_HOME", format!("{}/.local/state", a.home)),
                    ];
                    let _ = std::fs::create_dir_all(&a.home);
                    let _ = std::os::unix::fs::chown(&a.home, Some(a.uid), Some(a.gid));
                    for (key, dir) in &dirs {
                        let mut path = std::path::PathBuf::new();
                        for part in std::path::Path::new(dir).strip_prefix(&a.home).unwrap().components() {
                            path.push(part);
                            let full = std::path::Path::new(&a.home).join(&path);
                            let _ = std::fs::create_dir_all(&full);
                            let _ = std::os::unix::fs::chown(&full, Some(a.uid), Some(a.gid));
                        }
                        gcmd.env(key, dir);
                    }
                    gcmd.uid(a.uid).gid(a.gid).current_dir(&a.home).env("HOME", &a.home).env("USER", &a.user)
                        .env("XDG_RUNTIME_DIR", &runtime);
                    // the socket must be reachable by the greeter user
                    let _ = std::os::unix::fs::chown(&socket, Some(a.uid), Some(a.gid));
                }
                None => eprintln!("greetd: greeter user {name} does not exist, running the greeter as the current user"),
            }
        }
        match gcmd.spawn() {
            Ok(mut child) => {
                let status = wait_or_stop(&mut child);
                eprintln!("greetd: the greeter ended: {status:?}");
            }
            Err(e) => eprintln!("greetd: cannot start the greeter: {e}"),
        }
        let session = pending.lock().unwrap().take();
        match session {
            Some(s) => {
                eprintln!("greetd: starting the session of {}: {:?}", s.user, s.cmd);
                match start_session(&s) {
                    Ok(mut child) => {
                        let status = wait_or_stop(&mut child);
                        eprintln!("greetd: the session of {} ended: {status:?}", s.user);
                    }
                    Err(e) => eprintln!("greetd: cannot start the session: {e}"),
                }
            }
            None => {
                // A greeter that dies at once must not spin
                if started.elapsed() < Duration::from_secs(5) {
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        }
    }
}
