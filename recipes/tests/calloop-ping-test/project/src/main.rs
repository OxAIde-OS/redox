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

fn main() {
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
