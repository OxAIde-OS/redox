//! futex-stress: look for lost wakeups in thread parking, Condvar and Mutex.
//!
//! xhcid on Redox sometimes never resumed a thread after waking it (and even
//! past `park_timeout`). This program hammers the std primitives that sit on
//! futexes and counts stalls: points where a thread should have been woken
//! but made no progress. A watchdog detects a stall, records it, then wakes
//! the threads again so the test can keep counting.
//!
//! Usage: futex-stress [seconds-per-test] [pairs]
//! Output lines start with RESULT so they're easy to grep.

use std::env;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const STALL_AFTER: Duration = Duration::from_secs(2);

/// Watch `progress` counters; on no progress for STALL_AFTER, call `kick` and
/// count a stall. Returns total stalls once `done` is set.
fn watchdog(
    name: &str,
    progress: Vec<Arc<AtomicU64>>,
    done: Arc<AtomicBool>,
    kick: impl Fn(usize),
) -> u64 {
    let mut last: Vec<u64> = progress.iter().map(|p| p.load(Ordering::Relaxed)).collect();
    let mut since: Vec<Instant> = vec![Instant::now(); progress.len()];
    let mut stalls = 0;
    while !done.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(200));
        for (i, p) in progress.iter().enumerate() {
            let now = p.load(Ordering::Relaxed);
            if now != last[i] {
                last[i] = now;
                since[i] = Instant::now();
            } else if since[i].elapsed() >= STALL_AFTER && !done.load(Ordering::Acquire) {
                stalls += 1;
                println!("STALL {name} worker {i} at iteration {now}; re-waking");
                kick(i);
                since[i] = Instant::now();
            }
        }
    }
    stalls
}

/// Pairs of threads alternate a counter, handing the turn over with unpark().
fn park_pingpong(secs: u64, pairs: usize) {
    let done = Arc::new(AtomicBool::new(false));
    let mut progress = Vec::new();
    let mut handles = Vec::new();
    let mut threads_per_pair = Vec::new();

    for _ in 0..pairs {
        let turn = Arc::new(AtomicU64::new(0));
        progress.push(Arc::clone(&turn));
        // Each side needs the other's Thread handle; exchange through a slot.
        let slot: Arc<Mutex<Vec<Option<thread::Thread>>>> = Arc::new(Mutex::new(vec![None, None]));
        let ready = Arc::new(std::sync::Barrier::new(3));
        let mut pair = Vec::new();
        for me in 0..2u64 {
            let (turn, slot, done, ready) =
                (Arc::clone(&turn), Arc::clone(&slot), Arc::clone(&done), Arc::clone(&ready));
            let h = thread::spawn(move || {
                slot.lock().unwrap()[me as usize] = Some(thread::current());
                ready.wait();
                let other = slot.lock().unwrap()[1 - me as usize].clone().unwrap();
                while !done.load(Ordering::Acquire) {
                    // Wait for our turn.
                    while turn.load(Ordering::Acquire) % 2 != me {
                        if done.load(Ordering::Acquire) {
                            return;
                        }
                        thread::park();
                    }
                    turn.fetch_add(1, Ordering::AcqRel);
                    other.unpark();
                }
                other.unpark();
            });
            pair.push(h.thread().clone());
            handles.push(h);
        }
        ready.wait();
        threads_per_pair.push(pair);
    }

    let wd = {
        let (progress, done) = (progress.clone(), Arc::clone(&done));
        let threads = threads_per_pair.clone();
        thread::spawn(move || {
            watchdog("park", progress, done, |i| {
                for t in &threads[i] {
                    t.unpark();
                }
            })
        })
    };
    thread::sleep(Duration::from_secs(secs));
    done.store(true, Ordering::Release);
    for pair in &threads_per_pair {
        for t in pair {
            t.unpark();
        }
    }
    for h in handles {
        h.join().unwrap();
    }
    let stalls = wd.join().unwrap();
    let total: u64 = progress.iter().map(|p| p.load(Ordering::Relaxed)).sum();
    println!(
        "RESULT park_pingpong pairs {pairs} handoffs {total} ({}/s) stalls {stalls}",
        total / secs.max(1)
    );
}

/// Threads park_timeout(1 ms) with nobody unparking; a timeout that fails to
/// fire shows up as a huge overshoot.
fn park_timeout_check(secs: u64, threads: usize) {
    let done = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::new();
    for _ in 0..threads {
        let done = Arc::clone(&done);
        handles.push(thread::spawn(move || {
            let (mut n, mut worst, mut over_100ms, mut over_1s) = (0u64, Duration::ZERO, 0u64, 0u64);
            while !done.load(Ordering::Acquire) {
                let t = Instant::now();
                thread::park_timeout(Duration::from_millis(1));
                let e = t.elapsed();
                n += 1;
                worst = worst.max(e);
                if e > Duration::from_millis(100) {
                    over_100ms += 1;
                }
                if e > Duration::from_secs(1) {
                    over_1s += 1;
                }
            }
            (n, worst, over_100ms, over_1s)
        }));
    }
    thread::sleep(Duration::from_secs(secs));
    done.store(true, Ordering::Release);
    // A thread stuck forever in park_timeout never sees `done`; give each a
    // bounded chance by unparking, and report it as stuck if still running.
    let (mut n, mut worst, mut o100, mut o1s, mut stuck) = (0, Duration::ZERO, 0, 0, 0);
    for h in handles {
        h.thread().unpark();
        let t = Instant::now();
        while !h.is_finished() && t.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(10));
        }
        if !h.is_finished() {
            stuck += 1;
            continue;
        }
        let (a, b, c, d) = h.join().unwrap();
        n += a;
        worst = worst.max(b);
        o100 += c;
        o1s += d;
    }
    println!(
        "RESULT park_timeout threads {threads} calls {n} worst {:?} over100ms {o100} over1s {o1s} stuck_forever {stuck}",
        worst
    );
}

/// Pairs alternate a counter using Mutex + Condvar.
fn condvar_pingpong(secs: u64, pairs: usize) {
    let done = Arc::new(AtomicBool::new(false));
    let mut progress = Vec::new();
    let mut cvs = Vec::new();
    let mut handles = Vec::new();
    for _ in 0..pairs {
        let state = Arc::new((Mutex::new(0u64), Condvar::new()));
        let count = Arc::new(AtomicU64::new(0));
        progress.push(Arc::clone(&count));
        cvs.push(Arc::clone(&state));
        for me in 0..2u64 {
            let (state, done, count) = (Arc::clone(&state), Arc::clone(&done), Arc::clone(&count));
            handles.push(thread::spawn(move || {
                let (lock, cv) = &*state;
                let mut turn = lock.lock().unwrap();
                while !done.load(Ordering::Acquire) {
                    if *turn % 2 == me {
                        *turn += 1;
                        count.store(*turn, Ordering::Relaxed);
                        cv.notify_one();
                    } else {
                        turn = cv.wait(turn).unwrap();
                    }
                }
                cv.notify_all();
            }));
        }
    }
    let wd = {
        let (progress, done, cvs) = (progress.clone(), Arc::clone(&done), cvs.clone());
        thread::spawn(move || watchdog("condvar", progress, done, |i| cvs[i].1.notify_all()))
    };
    thread::sleep(Duration::from_secs(secs));
    done.store(true, Ordering::Release);
    for s in &cvs {
        s.1.notify_all();
    }
    for h in handles {
        h.join().unwrap();
    }
    let stalls = wd.join().unwrap();
    let total: u64 = progress.iter().map(|p| p.load(Ordering::Relaxed)).sum();
    println!(
        "RESULT condvar_pingpong pairs {pairs} handoffs {total} ({}/s) stalls {stalls}",
        total / secs.max(1)
    );
}

/// Threads hammer one Mutex. Contended unlock must wake a waiter.
fn mutex_contention(secs: u64, threads: usize) {
    let done = Arc::new(AtomicBool::new(false));
    let counter = Arc::new(Mutex::new(0u64));
    let mut progress = Vec::new();
    let mut handles = Vec::new();
    for _ in 0..threads {
        let (done, counter) = (Arc::clone(&done), Arc::clone(&counter));
        let mine = Arc::new(AtomicU64::new(0));
        progress.push(Arc::clone(&mine));
        handles.push(thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                *counter.lock().unwrap() += 1;
                mine.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }
    let wd = {
        let (progress, done) = (progress.clone(), Arc::clone(&done));
        // Nothing to kick for a mutex; just count.
        thread::spawn(move || watchdog("mutex", progress, done, |_| {}))
    };
    thread::sleep(Duration::from_secs(secs));
    done.store(true, Ordering::Release);
    let mut stuck = 0;
    for h in handles {
        let t = Instant::now();
        while !h.is_finished() && t.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(10));
        }
        if h.is_finished() {
            h.join().unwrap();
        } else {
            stuck += 1;
        }
    }
    let stalls = wd.join().unwrap();
    let total: u64 = progress.iter().map(|p| p.load(Ordering::Relaxed)).sum();
    let counted = counter.try_lock().map(|g| *g).unwrap_or(u64::MAX);
    println!(
        "RESULT mutex threads {threads} locks {total} counter_matches {} stalls {stalls} stuck_forever {stuck}",
        counted == total
    );
}

/// Timed waits on an otherwise idle system. `threads` threads each repeat a
/// timed wait of `dur` for `secs` seconds and record how late it returned.
fn timed_wait_check(kind: &str, dur: Duration, secs: u64, threads: usize) {
    let mut handles = Vec::new();
    for _ in 0..threads {
        let kind = kind.to_string();
        handles.push(thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(secs);
            let (mut n, mut worst, mut late100, mut late1s) = (0u64, Duration::ZERO, 0u64, 0u64);
            while Instant::now() < deadline {
                let t = Instant::now();
                match kind.as_str() {
                    "sleep" => thread::sleep(dur),
                    _ => thread::park_timeout(dur),
                }
                let over = t.elapsed().saturating_sub(dur);
                n += 1;
                worst = worst.max(over);
                if over > Duration::from_millis(100) {
                    late100 += 1;
                }
                if over > Duration::from_secs(1) {
                    late1s += 1;
                }
            }
            (n, worst, late100, late1s)
        }));
    }
    let (mut n, mut worst, mut l100, mut l1s) = (0, Duration::ZERO, 0, 0);
    for h in handles {
        let (a, b, c, d) = h.join().unwrap();
        n += a;
        worst = worst.max(b);
        l100 += c;
        l1s += d;
    }
    println!(
        "RESULT timer {kind} {:?} threads {threads}: waits {n} worst_overshoot {:?} late>100ms {l100} late>1s {l1s}",
        dur, worst
    );
}

fn timers(secs: u64) {
    for &(kind, ms, threads) in &[
        ("sleep", 1, 1),
        ("sleep", 10, 1),
        ("sleep", 100, 1),
        ("sleep", 1, 4),
        ("park_timeout", 1, 1),
        ("park_timeout", 10, 1),
        ("park_timeout", 1, 4),
    ] {
        timed_wait_check(kind, Duration::from_millis(ms), secs, threads);
    }
    println!("RESULT done");
}

/// Sleeper threads loop on 1 ms sleeps while the main thread spawns child
/// processes (fork + exec). xhcid on Redox had worker threads whose 1 ms
/// thread::sleep never returned while it spawned USB class drivers.
fn forksleep(secs: u64, sleepers: usize) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    let start = Instant::now();
    let progress: Arc<Vec<AtomicU64>> = Arc::new((0..sleepers).map(|_| AtomicU64::new(0)).collect());
    for i in 0..sleepers {
        let progress = Arc::clone(&progress);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(1 + (i as u64 % 5)));
            progress[i].store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
        });
    }
    let mut spawns = 0u64;
    let mut stuck_reported = vec![false; sleepers];
    let mut stuck_total = 0;
    while start.elapsed() < Duration::from_secs(secs) {
        let _ = std::process::Command::new("/usr/bin/true").status();
        spawns += 1;
        let now = start.elapsed().as_millis() as u64;
        for i in 0..sleepers {
            let last = progress[i].load(Ordering::Relaxed);
            if now > 1000 && now - last > 1000 && !stuck_reported[i] {
                stuck_reported[i] = true;
                stuck_total += 1;
                println!("forksleep: sleeper {} STUCK (last progress {} ms ago) after {} spawns", i, now - last, spawns);
            }
        }
    }
    println!("forksleep: {} spawns in {} s, {}/{} sleepers stuck", spawns, secs, stuck_total, sleepers);
}

/// Like xhcid's scheme workers: each worker blocks reading its request pipe,
/// then naps a few times (1 ms thread::sleep) before replying. xhcid workers
/// got stuck forever inside such a nap on Redox.
fn readsleep(secs: u64, workers: usize) {
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;
    let mut req_tx = Vec::new();
    let mut rep_rx = Vec::new();
    for i in 0..workers {
        let mut a = [0i32; 2];
        let mut b = [0i32; 2];
        unsafe {
            assert_eq!(libc_pipe(a.as_mut_ptr()), 0);
            assert_eq!(libc_pipe(b.as_mut_ptr()), 0);
        }
        let mut req_r = unsafe { std::fs::File::from_raw_fd(a[0]) };
        req_tx.push(unsafe { std::fs::File::from_raw_fd(a[1]) });
        rep_rx.push(unsafe { std::fs::File::from_raw_fd(b[0]) });
        let mut rep_w = unsafe { std::fs::File::from_raw_fd(b[1]) };
        thread::Builder::new().name(format!("w{i}")).spawn(move || {
            let mut byte = [0u8; 1];
            while req_r.read_exact(&mut byte).is_ok() {
                for k in 0..3 {
                    thread::sleep(Duration::from_millis(1 + k));
                }
                if rep_w.write_all(&byte).is_err() {
                    break;
                }
            }
        }).unwrap();
    }
    let start = Instant::now();
    let mut rounds = 0u64;
    let mut worst = Duration::ZERO;
    while start.elapsed() < Duration::from_secs(secs) {
        for i in 0..workers {
            req_tx[i].write_all(&[i as u8]).unwrap();
        }
        let t = Instant::now();
        for i in 0..workers {
            let mut byte = [0u8; 1];
            rep_rx[i].read_exact(&mut byte).unwrap();
        }
        let took = t.elapsed();
        if took > worst {
            worst = took;
        }
        if took > Duration::from_secs(2) {
            println!("readsleep: round {} took {:?} (STALL)", rounds, took);
        }
        rounds += 1;
    }
    println!("readsleep: {} rounds x {} workers in {} s, worst round {:?}", rounds, workers, secs, worst);
}

extern "C" {
    #[link_name = "pipe"]
    fn libc_pipe(fds: *mut i32) -> i32;
}

/// Threads loop on very short sleeps (default 10 us, i915's usleep_range in a
/// port detect loop) while busy threads keep the CPUs loaded. On the Surface
/// Pro 3 one such nanosleep never returned. A sleeper with no progress for
/// over 2 s is reported as STUCK (once per sleeper).
fn microsleep(secs: u64, sleepers: usize, us: u64, busy: usize) {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Arc;
    let start = Instant::now();
    let stop = Arc::new(AtomicBool::new(false));
    let progress: Arc<Vec<AtomicU64>> = Arc::new((0..sleepers).map(|_| AtomicU64::new(0)).collect());
    let iters: Arc<Vec<AtomicU64>> = Arc::new((0..sleepers).map(|_| AtomicU64::new(0)).collect());
    for i in 0..sleepers {
        let (progress, iters, stop) = (Arc::clone(&progress), Arc::clone(&iters), Arc::clone(&stop));
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_micros(us));
                iters[i].fetch_add(1, Ordering::Relaxed);
                progress[i].store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
            }
        });
    }
    for _ in 0..busy {
        let stop = Arc::clone(&stop);
        thread::spawn(move || {
            let mut x = 0u64;
            while !stop.load(Ordering::Relaxed) {
                for k in 0..10_000 {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(k);
                }
                std::hint::black_box(x);
            }
        });
    }
    let mut stuck = vec![false; sleepers];
    let mut stuck_total = 0;
    while start.elapsed() < Duration::from_secs(secs) {
        thread::sleep(Duration::from_millis(250));
        let now = start.elapsed().as_millis() as u64;
        for i in 0..sleepers {
            let last = progress[i].load(Ordering::Relaxed);
            if now > 2000 && now.saturating_sub(last) > 2000 && !stuck[i] {
                stuck[i] = true;
                stuck_total += 1;
                println!(
                    "microsleep: sleeper {i} STUCK ({} ms without progress, {} iterations)",
                    now - last,
                    iters[i].load(Ordering::Relaxed)
                );
            }
        }
    }
    stop.store(true, Ordering::Relaxed);
    let total: u64 = iters.iter().map(|c| c.load(Ordering::Relaxed)).sum();
    println!(
        "RESULT microsleep {us}us sleepers={sleepers} busy={busy} secs={secs}: {total} sleeps, {stuck_total} stuck"
    );
}

fn main() {
    if env::args().nth(1).as_deref() == Some("readsleep") {
        let secs = env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(20);
        let n = env::args().nth(3).and_then(|a| a.parse().ok()).unwrap_or(32);
        readsleep(secs, n);
        return;
    }
    if env::args().nth(1).as_deref() == Some("forksleep") {
        let secs = env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(20);
        let n = env::args().nth(3).and_then(|a| a.parse().ok()).unwrap_or(8);
        forksleep(secs, n);
        return;
    }
    if env::args().nth(1).as_deref() == Some("microsleep") {
        let arg = |n: usize, d: u64| env::args().nth(n).and_then(|a| a.parse().ok()).unwrap_or(d);
        microsleep(arg(2, 60), arg(3, 8) as usize, arg(4, 10), arg(5, 2) as usize);
        std::process::exit(0);
    }
    if env::args().nth(1).as_deref() == Some("timers") {
        let secs = env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(15);
        timers(secs);
        return;
    }
    let mut args = env::args().skip(1);
    let secs: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(20);
    let pairs: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(4);
    println!("futex-stress: {secs}s per test, {pairs} pairs / {} threads", pairs * 2);
    park_pingpong(secs, pairs);
    park_timeout_check(secs, pairs * 2);
    condvar_pingpong(secs, pairs);
    mutex_contention(secs, pairs * 2);
    println!("RESULT done");
}
