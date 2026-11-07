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

fn main() {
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
