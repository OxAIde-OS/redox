//! Does a calloop Ping from another thread (plain thread / tokio timer task) wake a loop that is
//! blocked in dispatch(None)? The COSMIC applets' clock (#12) only advances when something else
//! wakes the loop. Output: timestamped lines, also /tmp/calloop-ping-test.log.
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn log(start: Instant, msg: &str) {
    let line = format!("[{:8.3}s] {msg}\n", start.elapsed().as_secs_f64());
    print!("{line}");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("/tmp/calloop-ping-test.log") {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Burst mode (`burst`): mimic the applet's startup: several threads ping at random intervals for
/// 3 s (some pings land while the loop is mid-dispatch), a unix socket fd is registered like the
/// wayland connection and receives traffic, then single pings every 8 s while the loop blocks in
/// dispatch(None). A missed wake shows as a WATCHDOG line.
fn burst_main() {
    use calloop::generic::Generic;
    use calloop::{Interest, Mode, PostAction};
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    let start = Instant::now();
    let mut event_loop: calloop::EventLoop<'static, (u32, u32)> = calloop::EventLoop::try_new().unwrap();
    let handle = event_loop.handle();
    let (ping, source) = calloop::ping::make_ping().unwrap();
    handle.insert_source(source, |_, _, d| { d.0 += 1; }).unwrap();
    let (mut rd, mut wr) = UnixStream::pair().unwrap();
    rd.set_nonblocking(true).unwrap();
    handle
        .insert_source(Generic::new(rd, Interest::READ, Mode::Level), |_, sock, d| {
            let mut b = [0u8; 256];
            // like WaylandSource: read what is there
            loop {
                match unsafe { sock.get_mut() }.read(&mut b) {
                    Ok(0) => return Ok(PostAction::Remove),
                    Ok(_) => d.1 += 1,
                    Err(_) => break,
                }
            }
            Ok(PostAction::Continue)
        })
        .unwrap();
    for t in 0..3u64 {
        let ping = ping.clone();
        std::thread::spawn(move || {
            let mut x = 0x9e3779b97f4a7c15u64 ^ t;
            let begin = Instant::now();
            while begin.elapsed() < Duration::from_secs(3) {
                x ^= x << 13; x ^= x >> 7; x ^= x << 17;
                std::thread::sleep(Duration::from_millis(x % 7));
                ping.ping();
            }
        });
    }
    std::thread::spawn(move || {
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(3));
            let _ = wr.write_all(b"x");
        }
        loop { std::thread::sleep(Duration::from_secs(3600)); }
    });
    let idle_ping = ping.clone();
    let sent = Arc::new(AtomicU32::new(0));
    let sent2 = sent.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        loop {
            std::thread::sleep(Duration::from_secs(8));
            sent2.fetch_add(1, Ordering::Relaxed);
            log(Instant::now(), "idle ping sent");
            idle_ping.ping();
        }
    });
    let last_idle = Arc::new(AtomicU32::new(0));
    {
        let (sent, last) = (sent.clone(), last_idle.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            let _ = (&sent, &last);
        });
    }
    let mut data = (0u32, 0u32);
    let mut idle_wakes_seen = 0u32;
    log(start, "burst test: loop running dispatch(None); idle pings start after 5 s");
    let mut last_report = (0u32, 0u32);
    let wd = Arc::new(AtomicU32::new(0));
    {
        let (wd, sent) = (wd.clone(), sent.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            // an idle ping that was sent but never answered by the loop for > 6 s
            if sent.load(Ordering::Relaxed) > wd.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(4));
                if sent.load(Ordering::Relaxed) > wd.load(Ordering::Relaxed) {
                    log(Instant::now(), "WATCHDOG: an idle ping was not seen by dispatch(None) within 6 s (lost wake-up)");
                    std::process::exit(2);
                }
            }
        });
    }
    let end = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(40u64);
    while start.elapsed() < Duration::from_secs(end) {
        event_loop.dispatch(None, &mut data).unwrap();
        if data != last_report {
            if start.elapsed() > Duration::from_secs(5) && data.0 != last_report.0 {
                idle_wakes_seen += 1;
                wd.store(idle_wakes_seen.min(sent.load(Ordering::Relaxed)), Ordering::Relaxed);
                log(start, &format!("woken by ping (pings seen {}, socket reads {})", data.0, data.1));
            }
            last_report = data;
        }
    }
    log(start, "burst test done: no lost wake-up");
}

/// `sockflag`: does recv/recvmsg with MSG_DONTWAIT on an EMPTY unix stream socket return EAGAIN
/// promptly (as wayland-backend/libwayland rely on), or block? Cases: socketpair, bound+accepted
/// pair, a connection to the real compositor socket. Each runs in a thread with a 4 s watchdog.
fn sockflag_main() {
    use std::os::fd::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    fn probe(name: &str, fd: i32) {
        let start = Instant::now();
        let name = name.to_string();
        let done = Arc::new(AtomicU32::new(0));
        let d2 = done.clone();
        let n2 = name.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            if d2.load(Ordering::SeqCst) == 0 {
                println!("[{n2}] BLOCKED: recv(MSG_DONTWAIT) on an empty socket did not return in 4 s");
                std::process::exit(2);
            }
        });
        let mut buf = [0u8; 64];
        // plain recv
        let r = unsafe { libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT) };
        let e = std::io::Error::last_os_error();
        println!("[{name}] recv(MSG_DONTWAIT) -> {r} ({}) after {:?}", if r < 0 { e.to_string() } else { "data/eof".into() }, start.elapsed());
        // recvmsg with cmsg space like libwayland/wayland-backend
        let mut iov = libc::iovec { iov_base: buf.as_mut_ptr().cast(), iov_len: buf.len() };
        let mut cmsg = [0u8; 128];
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cmsg.as_mut_ptr().cast();
        msg.msg_controllen = cmsg.len() as _;
        let r = unsafe { libc::recvmsg(fd, &mut msg, libc::MSG_DONTWAIT) };
        let e = std::io::Error::last_os_error();
        println!("[{name}] recvmsg(MSG_DONTWAIT) -> {r} ({}) after {:?}", if r < 0 { e.to_string() } else { "data/eof".into() }, start.elapsed());
        // rustix, what wayland-backend's rs backend uses
        let bfd = unsafe { rustix::fd::BorrowedFd::borrow_raw(fd) };
        let mut rbuf = [std::mem::MaybeUninit::<u8>::uninit(); 64];
        let r = rustix::net::recv(bfd, &mut rbuf[..], rustix::net::RecvFlags::DONTWAIT);
        println!("[{name}] rustix recv(DONTWAIT) -> {:?} after {:?}", r.map(|x| x.0), start.elapsed());
        done.store(1, Ordering::SeqCst);
    }
    let (a, _b) = UnixStream::pair().unwrap();
    probe("socketpair", a.as_raw_fd());
    let path = format!("/tmp/sockflag-{}.sock", std::process::id());
    let _ = std::fs::remove_file(&path);
    let l = UnixListener::bind(&path).unwrap();
    let t = std::thread::spawn(move || l.accept().unwrap().0);
    let c = UnixStream::connect(&path).unwrap();
    let s = t.join().unwrap();
    probe("bound client end", c.as_raw_fd());
    probe("bound accepted end", s.as_raw_fd());
    let _ = std::fs::remove_file(&path);
    // the real compositor socket (cosmic-comp), if one is given / found
    let real = std::env::args().nth(3).or_else(|| {
        let dir = std::env::var("XDG_RUNTIME_DIR").ok()?;
        let d = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-1".into());
        Some(format!("{dir}/{d}"))
    });
    if let Some(p) = real {
        match UnixStream::connect(&p) {
            Ok(w) => probe(&format!("wayland socket {p}"), w.as_raw_fd()),
            Err(e) => println!("cannot connect to {p}: {e}"),
        }
    }
    println!("sockflag: all probes returned (no blocking recv)");
}

/// `stale`: is a persistent epoll's readiness event stale after ANOTHER reader drained the socket,
/// and does a FRESH epoll (open, add, wait(0)) report the true state? (#12: libwayland multi-reader
/// deadlock needs an exact readiness check before read_events.)
fn stale_main() {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    fn epoll_ready(epfd: i32, timeout_ms: i32) -> usize {
        let mut ev: [libc::epoll_event; 4] = unsafe { std::mem::zeroed() };
        let n = unsafe { libc::epoll_wait(epfd, ev.as_mut_ptr(), 4, timeout_ms) };
        if n < 0 { 0 } else { n as usize }
    }
    fn new_epoll(fd: i32) -> i32 {
        let ep = unsafe { libc::epoll_create1(0) };
        let mut ev: libc::epoll_event = unsafe { std::mem::zeroed() };
        ev.events = libc::EPOLLIN as u32;
        ev.u64 = 7;
        unsafe { libc::epoll_ctl(ep, libc::EPOLL_CTL_ADD, fd, &mut ev) };
        ep
    }
    fn fresh_readable(fd: i32) -> bool {
        let ep = new_epoll(fd);
        let n = epoll_ready(ep, 0);
        unsafe { libc::close(ep) };
        n > 0
    }
    let (mut a, mut b) = UnixStream::pair().unwrap();
    a.set_nonblocking(true).unwrap();
    let fd = a.as_raw_fd();
    let persistent = new_epoll(fd);
    println!("1. empty socket: persistent wait(0) = {} events (want 0), fresh readable = {} (want false)", epoll_ready(persistent, 0), fresh_readable(fd));
    b.write_all(b"hello").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    println!("2. after write: fresh readable = {} (want true)", fresh_readable(fd));
    // another reader drains the data WITHOUT the persistent epoll having consumed its event
    let mut buf = [0u8; 16];
    let n = a.read(&mut buf).unwrap();
    println!("3. other reader drained {n} bytes");
    println!("4. socket now empty: fresh readable = {} (want false)", fresh_readable(fd));
    let t = Instant::now();
    let n = epoll_ready(persistent, 1000);
    println!("5. persistent epoll_wait(1000) = {n} event(s) after {:?}: {}", t.elapsed(), if n > 0 { "STALE readiness event (spurious wake) -- theory confirmed" } else { "no stale event delivered (relibc validation active, #17 fixed)" });
    // poll() variant
    {
        let mut b2 = [0u8; 1];
        let _ = (&mut b2, &fd);
        let (mut c, mut d) = UnixStream::pair().unwrap();
        c.set_nonblocking(true).unwrap();
        let cfd = c.as_raw_fd();
        let mut pfd = libc::pollfd { fd: cfd, events: libc::POLLIN, revents: 0 };
        // register interest on poll()'s cached queue, then make it stale
        unsafe { libc::poll(&mut pfd, 1, 0) };
        d.write_all(b"x").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let mut x = [0u8; 4];
        let _ = c.read(&mut x);
        let t = Instant::now();
        pfd.revents = 0;
        let n = unsafe { libc::poll(&mut pfd, 1, 1000) };
        println!("5b. poll(1000) after the data was drained by another reader = {n} after {:?}: {}", t.elapsed(), if n > 0 { "STALE poll readiness" } else { "no stale poll event" });
    }
    println!("6. fresh readable after the stale wake = {} (want false: this is the check the fix uses)", fresh_readable(fd));
}

fn main() {
    if std::env::args().nth(2).as_deref() == Some("stale") {
        return stale_main();
    }
    if std::env::args().nth(2).as_deref() == Some("sockflag") {
        return sockflag_main();
    }
    if std::env::args().nth(2).as_deref() == Some("burst") {
        return burst_main();
    }
    real_main()
}

fn real_main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(12);
    // `none`: block with NO timeout like winit's ControlFlow::Wait (a missed wake-up then hangs the
    // test; a watchdog thread prints and exits after `secs`+8 s).
    let blocking = std::env::args().nth(2).as_deref() == Some("none");
    if blocking {
        let start = Instant::now();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(secs + 8));
            log(start, "WATCHDOG: dispatch(None) never returned => the ping did not wake a loop blocked without timeout");
            std::process::exit(2);
        });
    }
    let start = Instant::now();
    let mut event_loop: calloop::EventLoop<'static, (u32, u32)> = calloop::EventLoop::try_new().unwrap();
    let (ping_a, source_a) = calloop::ping::make_ping().unwrap();
    let (ping_b, source_b) = calloop::ping::make_ping().unwrap();
    let handle = event_loop.handle();
    handle.insert_source(source_a, move |_, _, d| { d.0 += 1; }).unwrap();
    handle.insert_source(source_b, move |_, _, d| { d.1 += 1; }).unwrap();

    // A: plain thread pings once a second
    let sent_a = Arc::new(AtomicU32::new(0));
    {
        let sent = sent_a.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            sent.fetch_add(1, Ordering::Relaxed);
            ping_a.ping();
        });
    }
    // B: tokio timer task pings once a second (like the applet's time subscription)
    let sent_b = Arc::new(AtomicU32::new(0));
    {
        let sent = sent_b.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
            rt.block_on(async move {
                let mut t = tokio::time::interval(Duration::from_secs(1));
                loop {
                    t.tick().await;
                    sent.fetch_add(1, Ordering::Relaxed);
                    ping_b.ping();
                }
            });
        });
    }

    let mut data = (0u32, 0u32);
    let mut last = (0, 0);
    log(start, "loop starting, dispatch(None) (blocks until woken)");
    while start.elapsed() < Duration::from_secs(secs) {
        // Safety net so the test ends: a 4 s timeout shows 'timeout wake' if no ping woke us.
        let woke_at = Instant::now();
        event_loop.dispatch(if blocking { None } else { Some(Duration::from_secs(4)) }, &mut data).unwrap();
        let timed_out = data == last;
        log(
            start,
            &format!(
                "dispatch returned after {:.3}s: {} (thread pings seen {}/{} sent, tokio pings seen {}/{} sent)",
                woke_at.elapsed().as_secs_f64(),
                if timed_out { "TIMEOUT (no ping woke the loop)" } else { "woken by ping" },
                data.0, sent_a.load(Ordering::Relaxed), data.1, sent_b.load(Ordering::Relaxed)
            ),
        );
        last = data;
    }
    log(start, "done");
}
