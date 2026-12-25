//! greetd for Redox: the greetd IPC protocol over a unix socket, authentication through redox_users.
//! Own implementation (written from the protocol description). Usage:
//!
//!     greetd [--socket PATH] [--greeter-user NAME] -- GREETER-COMMAND [ARGS...]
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
use std::sync::{Arc, Mutex};
use std::time::Duration;

use auth::{Auth, RedoxUsers};
use conn::PendingSession;

const DEFAULT_SOCKET: &str = "/tmp/greetd.sock";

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
    while let Some(a) = args.next() {
        match a.as_str() {
            "--socket" => socket = args.next().expect("greetd: --socket needs a path"),
            "--" => {
                greeter = args.by_ref().collect();
                break;
            }
            _ => {
                eprintln!("usage: greetd [--socket PATH] -- GREETER-COMMAND [ARGS...]");
                std::process::exit(2);
            }
        }
    }
    if greeter.is_empty() {
        eprintln!("greetd: no greeter command");
        std::process::exit(2);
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
                std::thread::spawn(move || conn::serve(stream, &*auth, &pending));
            }
        });
    }

    loop {
        *pending.lock().unwrap() = None;
        eprintln!("greetd: starting the greeter {:?}", greeter);
        let started = std::time::Instant::now();
        match Command::new(&greeter[0]).args(&greeter[1..]).env("GREETD_SOCK", &socket).spawn() {
            Ok(mut child) => {
                let status = child.wait();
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
                        let status = child.wait();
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
