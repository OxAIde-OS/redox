//! condvar-stress: would a pthread_cond_signal that wakes ONE waiter (instead
//! of broadcasting) lose a wake-up or wake the wrong thread?
//!
//! Every test uses `Condvar::notify_one` for its hand-offs. A lost wake-up
//! shows as a hang, which the watchdog turns into a report (test name and
//! counters) and exit code 1. Std only.
//!
//! Usage: condvar-stress [scale] [test-name]
//!   scale: default 1.0, iteration counts scale; test-name: run only tests
//!   whose name contains it (ping-pong, producer-consumer, many-waiters,
//!   timed-waits, stale-timeouts), e.g. `condvar-stress 1 stale-timeouts`.
//! Exit 0 and a final "SUMMARY: ALL PASS" when everything passed.

use std::collections::VecDeque;
use std::env;
use std::process::exit;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const STALL: Duration = Duration::from_secs(10);

static PROGRESS: AtomicU64 = AtomicU64::new(0);
static COUNTERS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static TEST: Mutex<&'static str> = Mutex::new("(none)");

fn progress() {
    PROGRESS.fetch_add(1, Relaxed);
}

fn start_test(name: &'static str) {
    *TEST.lock().unwrap() = name;
    PROGRESS.store(0, Relaxed);
    for c in &COUNTERS {
        c.store(0, Relaxed);
    }
}

fn watchdog() {
    thread::spawn(|| {
        let mut last = u64::MAX;
        let mut since = Instant::now();
        let mut test = "";
        loop {
            thread::sleep(Duration::from_millis(250));
            let (p, t) = (PROGRESS.load(Relaxed), *TEST.lock().unwrap());
            if p != last || t != test {
                last = p;
                test = t;
                since = Instant::now();
            } else if since.elapsed() >= STALL {
                println!(
                    "HANG: test '{t}' made no progress for {}s; progress={p} counters={:?}",
                    STALL.as_secs(),
                    COUNTERS.iter().map(|c| c.load(Relaxed)).collect::<Vec<_>>()
                );
                println!("FAIL {t} (hang)");
                println!("SUMMARY: FAIL");
                exit(1);
            }
        }
    });
}

fn scaled(n: u64, scale: f64) -> u64 {
    ((n as f64 * scale) as u64).max(1)
}

fn report(name: &str, ok: bool, detail: String, t0: Instant, failed: &mut u32) {
    println!(
        "{} {name} ({:.1}s) {detail}",
        if ok { "PASS" } else { "FAIL" },
        t0.elapsed().as_secs_f64()
    );
    if !ok {
        *failed += 1;
    }
}

/// 1. Two threads alternate through one Mutex + Condvar.
fn ping_pong(n: u64) -> (bool, String) {
    let shared = Arc::new((Mutex::new(0u8), Condvar::new())); // whose turn
    let mut hs = Vec::new();
    for me in 0..2u8 {
        let s = Arc::clone(&shared);
        hs.push(thread::spawn(move || {
            let (m, cv) = &*s;
            let mut done = 0u64;
            for _ in 0..n {
                let mut turn = m.lock().unwrap();
                while *turn != me {
                    turn = cv.wait(turn).unwrap();
                }
                *turn = 1 - me;
                cv.notify_one();
                drop(turn);
                done += 1;
                COUNTERS[me as usize].store(done, Relaxed);
                progress();
            }
            done
        }));
    }
    let r: Vec<u64> = hs.into_iter().map(|h| h.join().unwrap()).collect();
    (r == [n, n], format!("rounds {n}, done {r:?}"))
}

/// 2. Bounded queue, notify_one only. Every item exactly once.
fn producer_consumer(producers: u64, consumers: u64, total: u64) -> (bool, String) {
    const CAP: usize = 16;
    struct Q {
        q: Mutex<VecDeque<u64>>,
        not_empty: Condvar,
        not_full: Condvar,
    }
    let per = total / producers;
    let total = per * producers;
    let q = Arc::new(Q {
        q: Mutex::new(VecDeque::new()),
        not_empty: Condvar::new(),
        not_full: Condvar::new(),
    });
    let seen: Arc<Vec<AtomicU8>> = Arc::new((0..=total).map(|_| AtomicU8::new(0)).collect());
    let push = |q: &Q, v: u64| {
        let mut g = q.q.lock().unwrap();
        while g.len() >= CAP {
            g = q.not_full.wait(g).unwrap();
        }
        g.push_back(v);
        q.not_empty.notify_one();
    };
    let mut cons = Vec::new();
    for _ in 0..consumers {
        let (q, seen) = (Arc::clone(&q), Arc::clone(&seen));
        cons.push(thread::spawn(move || {
            let (mut count, mut sum, mut dup) = (0u64, 0u64, 0u64);
            loop {
                let v = {
                    let mut g = q.q.lock().unwrap();
                    loop {
                        if let Some(v) = g.pop_front() {
                            q.not_full.notify_one();
                            break v;
                        }
                        g = q.not_empty.wait(g).unwrap();
                    }
                };
                if v == 0 {
                    break; // sentinel
                }
                if seen[v as usize].fetch_add(1, Relaxed) != 0 {
                    dup += 1;
                }
                count += 1;
                sum += v;
                COUNTERS[0].fetch_add(1, Relaxed);
                progress();
            }
            (count, sum, dup)
        }));
    }
    let mut prods = Vec::new();
    for p in 0..producers {
        let q = Arc::clone(&q);
        prods.push(thread::spawn(move || {
            for k in 0..per {
                push(&q, p * per + k + 1);
                COUNTERS[1].fetch_add(1, Relaxed);
                progress();
            }
        }));
    }
    for p in prods {
        p.join().unwrap();
    }
    for _ in 0..consumers {
        push(&q, 0);
    }
    let (mut count, mut sum, mut dup) = (0, 0, 0);
    for c in cons {
        let (a, b, d) = c.join().unwrap();
        count += a;
        sum += b;
        dup += d;
    }
    let missing = (1..=total as usize).filter(|&i| seen[i].load(Relaxed) != 1).count();
    let want_sum = total * (total + 1) / 2;
    (
        count == total && sum == want_sum && dup == 0 && missing == 0,
        format!(
            "{producers}x{consumers}: items {count}/{total} sum {sum}/{want_sum} duplicates {dup} missing {missing}"
        ),
    )
}

/// 3. Many waiters, tokens handed out one at a time with notify_one, then
/// notify_all releases the rest.
fn many_waiters(waiters: usize, tokens: u64) -> (bool, String) {
    struct S {
        m: Mutex<(u64, bool)>, // (tokens available, released)
        cv: Condvar,           // waiters
        taken: Condvar,        // main waits for a token to be taken
    }
    let s = Arc::new(S {
        m: Mutex::new((0, false)),
        cv: Condvar::new(),
        taken: Condvar::new(),
    });
    let mut hs = Vec::new();
    for i in 0..waiters {
        let s = Arc::clone(&s);
        hs.push(thread::spawn(move || {
            let (mut took, mut wakes) = (0u64, 0u64);
            let mut g = s.m.lock().unwrap();
            loop {
                while g.0 == 0 && !g.1 {
                    g = s.cv.wait(g).unwrap();
                    wakes += 1;
                }
                if g.0 > 0 {
                    g.0 -= 1;
                    took += 1;
                    COUNTERS[0].fetch_add(1, Relaxed);
                    progress();
                    s.taken.notify_one();
                } else {
                    break; // released
                }
            }
            let _ = i;
            (took, wakes)
        }));
    }
    for _ in 0..tokens {
        let mut g = s.m.lock().unwrap();
        g.0 += 1;
        s.cv.notify_one();
        while g.0 != 0 {
            g = s.taken.wait(g).unwrap();
        }
    }
    {
        let mut g = s.m.lock().unwrap();
        g.1 = true;
        s.cv.notify_all();
    }
    let r: Vec<(u64, u64)> = hs.into_iter().map(|h| h.join().unwrap()).collect();
    let took: u64 = r.iter().map(|x| x.0).sum();
    let wakes: u64 = r.iter().map(|x| x.1).sum();
    // Each token needs one wake; the final release wakes the rest. Wakes
    // beyond took + waiters are spurious/extra (what a broadcast produces).
    let extra = wakes.saturating_sub(took + waiters as u64);
    (
        took == tokens,
        format!(
            "{waiters} waiters, tokens {took}/{tokens}, wakes {wakes}, extra wakes {extra} (info), per-waiter took min {} max {}",
            r.iter().map(|x| x.0).min().unwrap(),
            r.iter().map(|x| x.0).max().unwrap()
        ),
    )
}

/// 4. wait_timeout (1-5 ms) mixed with notify_one.
fn timed_waits(waiters: usize, tokens: u64) -> (bool, String) {
    struct S {
        m: Mutex<(u64, bool)>, // (tokens, done)
        cv: Condvar,
    }
    let s = Arc::new(S {
        m: Mutex::new((0, false)),
        cv: Condvar::new(),
    });
    let mut hs = Vec::new();
    for i in 0..waiters {
        let s = Arc::clone(&s);
        hs.push(thread::spawn(move || {
            let mut rng = 0x9E3779B97F4A7C15u64 ^ (i as u64 + 1).wrapping_mul(0xD1B54A32D192ED03);
            let (mut took, mut timeouts, mut notified) = (0u64, 0u64, 0u64);
            let mut g = s.m.lock().unwrap();
            loop {
                if g.0 > 0 {
                    g.0 -= 1;
                    took += 1;
                    COUNTERS[0].fetch_add(1, Relaxed);
                    progress();
                    continue;
                }
                if g.1 {
                    break;
                }
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                let ms = 1 + rng % 5;
                let (ng, res) = s.cv.wait_timeout(g, Duration::from_millis(ms)).unwrap();
                g = ng;
                if res.timed_out() {
                    timeouts += 1;
                    COUNTERS[1].fetch_add(1, Relaxed);
                } else {
                    notified += 1;
                }
                progress(); // a timed-out wait returning is progress too
            }
            (took, timeouts, notified)
        }));
    }
    for i in 0..tokens {
        {
            let mut g = s.m.lock().unwrap();
            g.0 += 1;
            s.cv.notify_one();
        }
        // Let some waiters time out between signals.
        if i % 8 == 0 {
            thread::sleep(Duration::from_millis(1));
        } else {
            thread::yield_now();
        }
    }
    {
        let mut g = s.m.lock().unwrap();
        g.1 = true;
        s.cv.notify_all();
    }
    let r: Vec<(u64, u64, u64)> = hs.into_iter().map(|h| h.join().unwrap()).collect();
    let took: u64 = r.iter().map(|x| x.0).sum();
    let timeouts: u64 = r.iter().map(|x| x.1).sum();
    let notified: u64 = r.iter().map(|x| x.2).sum();
    (
        took == tokens,
        format!("{waiters} waiters, tokens {took}/{tokens}, timeouts {timeouts}, notified wakes {notified}"),
    )
}

/// 5. Stale timed-out waiters on one condvar must not swallow notify_one.
///
/// A FUTEX_WAIT that timed out must leave the futex wait list; if its entry
/// stays, a later FUTEX_WAKE(1) can pick that dead entry as "the" wake and the
/// real waiter sleeps forever. Phase A piles up timed-out waits on the
/// condvar, phase B ping-pongs on the SAME condvar with notify_one and plain
/// waits, while a few threads keep timing out on it. A hang = the bug.
/// (The timeout threads forward a notify they consume, so a correct kernel
/// can never hang: otherwise notify_one waking a timed waiter instead of the
/// partner would be a legitimate lost wake-up of this test itself.)
fn stale_timeouts(rounds: u64) -> (bool, String) {
    use std::sync::atomic::AtomicBool;
    struct S {
        m: Mutex<u8>, // whose turn (0 / 1)
        cv: Condvar,
    }
    let s = Arc::new(S {
        m: Mutex::new(0),
        cv: Condvar::new(),
    });

    // Phase A: timeouts only, no notify at all.
    let a_threads = 8usize;
    let per_thread = 50u64;
    let mut hs = Vec::new();
    for _ in 0..a_threads {
        let s = Arc::clone(&s);
        hs.push(thread::spawn(move || {
            let mut timeouts = 0u64;
            for _ in 0..per_thread {
                let g = s.m.lock().unwrap();
                let (g, res) = s.cv.wait_timeout(g, Duration::from_millis(1)).unwrap();
                drop(g);
                if res.timed_out() {
                    timeouts += 1;
                }
                COUNTERS[1].fetch_add(1, Relaxed);
                progress();
            }
            timeouts
        }));
    }
    let timeouts_a: u64 = hs.into_iter().map(|h| h.join().unwrap()).sum();

    // Phase B: ping-pong with notify_one + untimed wait, plus timeout noise.
    let stop = Arc::new(AtomicBool::new(false));
    let mut noise = Vec::new();
    for i in 0..3u64 {
        let (s, stop) = (Arc::clone(&s), Arc::clone(&stop));
        noise.push(thread::spawn(move || {
            let mut n = 0u64;
            while !stop.load(Relaxed) {
                let g = s.m.lock().unwrap();
                let (g, res) = s.cv.wait_timeout(g, Duration::from_millis(1 + i)).unwrap();
                if !res.timed_out() {
                    // We consumed a notify meant for the ping-pong: pass it on.
                    s.cv.notify_one();
                } else {
                    n += 1;
                }
                drop(g);
                thread::yield_now();
            }
            n
        }));
    }
    let mut players = Vec::new();
    for me in 0..2u8 {
        let s = Arc::clone(&s);
        players.push(thread::spawn(move || {
            for _ in 0..rounds {
                let mut turn = s.m.lock().unwrap();
                while *turn != me {
                    turn = s.cv.wait(turn).unwrap();
                }
                *turn = 1 - me;
                s.cv.notify_one();
                drop(turn);
                COUNTERS[(me as usize) + 2].fetch_add(1, Relaxed);
                progress();
            }
        }));
    }
    for p in players {
        p.join().unwrap();
    }
    stop.store(true, Relaxed);
    // The noise threads may be asleep in wait_timeout; they wake within ms.
    let timeouts_b: u64 = noise.into_iter().map(|h| h.join().unwrap()).sum();
    (
        true,
        format!(
            "phase A: {} timed-out waits of {} ({} threads x {}); phase B: {} rounds each, {} more timeouts meanwhile",
            timeouts_a,
            a_threads as u64 * per_thread,
            a_threads,
            per_thread,
            rounds,
            timeouts_b
        ),
    )
}

fn main() {
    let scale: f64 = env::args()
        .nth(1)
        .map(|a| a.parse().expect("usage: condvar-stress [scale] [test-name]"))
        .unwrap_or(1.0);
    // Optional: run only the tests whose name contains this text.
    let only: Option<String> = env::args().nth(2);
    println!("condvar-stress: scale {scale}, watchdog {}s", STALL.as_secs());
    watchdog();
    let mut failed = 0u32;

    let mut ran = 0u32;
    let mut run = |name: &'static str, f: &dyn Fn() -> (bool, String)| {
        if only.as_deref().is_some_and(|o| !name.contains(o)) {
            return;
        }
        ran += 1;
        start_test(name);
        let t0 = Instant::now();
        let (ok, detail) = f();
        report(name, ok, detail, t0, &mut failed);
    };

    run("ping-pong", &|| ping_pong(scaled(200_000, scale)));
    run("producer-consumer 4x8", &|| {
        producer_consumer(4, 8, scaled(100_000, scale))
    });
    run("producer-consumer 8x4", &|| {
        producer_consumer(8, 4, scaled(100_000, scale))
    });
    run("many-waiters", &|| many_waiters(16, scaled(20_000, scale)));
    run("timed-waits", &|| timed_waits(8, scaled(5_000, scale)));
    run("stale-timeouts", &|| stale_timeouts(scaled(20_000, scale)));

    if ran == 0 {
        println!("no test matches {:?}", only);
        println!("SUMMARY: FAIL (no test run)");
        exit(1);
    }

    if failed == 0 {
        println!("SUMMARY: ALL PASS");
    } else {
        println!("SUMMARY: FAIL ({failed} failed)");
        exit(1);
    }
}
