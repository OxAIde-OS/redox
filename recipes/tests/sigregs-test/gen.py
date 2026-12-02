#!/usr/bin/env python3
"""Generates project/src/main.rs (the aarch64 asm loops are long and regular)."""
import random
random.seed(0x5167)
def dbl():  # valid, distinct, non-NaN normal double bit pattern
    return 0x3FF0000000000000 | random.getrandbits(52)
gpr = [dbl() for _ in range(31)]
vec = [(random.getrandbits(64), random.getrandbits(64)) for _ in range(32)]

def loop(name, s0, s1):
    """s0/s1: the two scratch vector registers (not checked in this variant)."""
    o = []
    a = o.append
    a(f".global {name}\n{name}:")
    a("    sub sp, sp, #208\n    str x18, [sp, #192]")
    a("    str x0, [sp]")                      # iteration count
    a("    stp x19, x20, [sp, #16]\n    stp x21, x22, [sp, #32]\n    stp x23, x24, [sp, #48]\n    stp x25, x26, [sp, #64]\n    stp x27, x28, [sp, #80]")
    a("    stp x29, x30, [sp, #96]")
    a("    stp d8, d9, [sp, #112]\n    stp d10, d11, [sp, #128]\n    stp d12, d13, [sp, #144]\n    stp d14, d15, [sp, #160]")
    for n in range(32):
        a(f"    ldr q{n}, .Lv{n}_{name}")
    for n in range(31):
        a(f"    ldr x{n}, .Lg{n}_{name}")
    a(f".Lloop_{name}:")
    for n in range(31):
        a(f"    fmov d{s0}, x{n}\n    ldr d{s1}, .Lg{n}_{name}\n    fcmp d{s0}, d{s1}\n    b.ne .Lbadg{n}_{name}")
        a(f".Lokg{n}_{name}:")
    for n in range(32):
        if n in (s0, s1):
            continue
        a(f"    ldr q{s1}, .Lv{n}_{name}\n    eor v{s1}.16b, v{n}.16b, v{s1}.16b\n    umaxv b{s0}, v{s1}.16b\n    fcmp d{s0}, #0.0\n    b.ne .Lbadv{n}_{name}")
        a(f".Lokv{n}_{name}:")
    # next iteration (x0 spilled in the pad slot, flags survive the ldr/str)
    a("    str x0, [sp, #8]\n    ldr x0, [sp]\n    subs x0, x0, #1\n    str x0, [sp]\n    ldr x0, [sp, #8]")
    a(f"    b.ne .Lloop_{name}")
    a("    ldp x19, x20, [sp, #16]\n    ldp x21, x22, [sp, #32]\n    ldp x23, x24, [sp, #48]\n    ldp x25, x26, [sp, #64]\n    ldp x27, x28, [sp, #80]")
    a("    ldp x29, x30, [sp, #96]")
    a("    ldp d8, d9, [sp, #112]\n    ldp d10, d11, [sp, #128]\n    ldp d12, d13, [sp, #144]\n    ldp d14, d15, [sp, #160]")
    a("    ldr x18, [sp, #192]\n    mov x0, xzr\n    add sp, sp, #208\n    ret")
    def rec(bit):
        return [
            "    stp x0, x1, [sp, #-16]!",
            "    adrp x0, sigregs_bad\n    add x0, x0, :lo12:sigregs_bad",
            f"    ldr x1, [x0]\n    mov x1, x1\n    stp x2, x3, [sp, #-16]!\n    mov x2, #{bit % 16 * 0 + 1}\n    lsl x2, x2, #{bit}\n    orr x1, x1, x2\n    ldp x2, x3, [sp], #16\n    str x1, [x0]",
            "    adrp x0, sigregs_nbad\n    add x0, x0, :lo12:sigregs_nbad\n    ldr x1, [x0]\n    add x1, x1, #1\n    str x1, [x0]",
            "    ldp x0, x1, [sp], #16",
        ]
    for n in range(31):
        a(f".Lbadg{n}_{name}:")
        o.extend(rec(n))
        a(f"    ldr x{n}, .Lg{n}_{name}\n    b .Lokg{n}_{name}")
    for n in range(32):
        if n in (s0, s1):
            continue
        a(f".Lbadv{n}_{name}:")
        o.extend(rec(32 + n))
        a(f"    ldr q{n}, .Lv{n}_{name}\n    b .Lokv{n}_{name}")
    a(".balign 16")
    for n in range(32):
        a(f".Lv{n}_{name}:\n    .quad {vec[n][0]}, {vec[n][1]}")
    for n in range(31):
        a(f".Lg{n}_{name}:\n    .quad {gpr[n]}")
    return "\n".join(o)

asm = ".text\n.balign 16\n" + loop("sigregs_run_a", 30, 31) + "\n.balign 16\n" + loop("sigregs_run_b", 28, 29) + "\n.data\n.balign 8\n.global sigregs_bad\nsigregs_bad: .quad 0\n.global sigregs_nbad\nsigregs_nbad: .quad 0\n"

clob_g = "\n".join(f'            "movn x{n}, #{n}",' for n in range(18))
clob_v = "\n".join(f'            "movi v{n}.16b, #0xa{n % 16:x}",' for n in range(32))
outs = ", ".join(f'out("x{n}") _' for n in range(18)) + ",\n            " + ", ".join(f'out("v{n}") _' for n in range(32))

src = r'''//! Register preservation across asynchronous signals, aarch64 port (old-tracker#7, #11; the x86_64 original is
//! recipes/tests/sigregs-test in the SP3 tree).
//!
//! Tight assembly loops keep a known pattern in x0-x30 (all of them, including x18, fp and lr) and in v0-v31 and
//! check every register on every iteration, while SIGALRM (a helper thread, cross-thread), SIGUSR1 and SIGCHLD (the
//! helper forks children that exit at once) interrupt them mid-loop. The signal handler clobbers x0-x17 and v0-v31.
//! A trampoline that does not save/restore properly (the x1/x2 swap of #7 was this class) is caught: mismatches
//! are counted per register in `mask` (bits 0-30: x0-x30; bits 32-63: v0-v31). The checks use two scratch vector
//! registers, so two loop variants alternate: (v30,v31 scratch) and (v28,v29 scratch).
//! GPRs are compared through `fmov`/`fcmp` (all patterns are normal doubles), vectors via eor/umaxv.
//!
//! usage: sigregs-test [seconds=10] [alarm_interval_us=300] [usr1_interval_us=700 (0: no helper)] [fork_every=8 (0: none)]
//! A quiet run (`sigregs-test 20 100000 0 0`) measures the delivery latency without flooding the process manager.
use std::arch::{asm, global_asm};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

global_asm!(r#"
@@ASM@@
"#);

extern "C" {
    fn sigregs_run_a(n: u64) -> u64;
    fn sigregs_run_b(n: u64) -> u64;
    static mut sigregs_bad: u64;
    static mut sigregs_nbad: u64;
}

static ALRM: AtomicU64 = AtomicU64::new(0);
static USR1: AtomicU64 = AtomicU64::new(0);
static CHLD: AtomicU64 = AtomicU64::new(0);
// Signal delivery latency: the sender stamps SENT_NS (monotonic ns) before pthread_kill, the handler
// accumulates now - stamp (first delivery after a stamp only).
static SENT_NS: AtomicU64 = AtomicU64::new(0);
static LAT_SUM_NS: AtomicU64 = AtomicU64::new(0);
static LAT_MAX_NS: AtomicU64 = AtomicU64::new(0);
static LAT_N: AtomicU64 = AtomicU64::new(0);

fn now_ns() -> u64 {
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handler(sig: libc::c_int) {
    let sent = SENT_NS.swap(0, Ordering::Relaxed);
    if sent != 0 {
        let d = now_ns().saturating_sub(sent);
        LAT_SUM_NS.fetch_add(d, Ordering::Relaxed);
        LAT_N.fetch_add(1, Ordering::Relaxed);
        LAT_MAX_NS.fetch_max(d, Ordering::Relaxed);
    }
    match sig {
        libc::SIGALRM => ALRM.fetch_add(1, Ordering::Relaxed),
        libc::SIGUSR1 => USR1.fetch_add(1, Ordering::Relaxed),
        _ => CHLD.fetch_add(1, Ordering::Relaxed),
    };
    // Clobber every caller-saved GPR and all vector registers.
    unsafe {
        asm!(
@@CLOB_G@@
@@CLOB_V@@
            @@OUTS@@,
        );
    }
}

fn install(sig: libc::c_int) {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = handler as usize;
        sa.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut sa.sa_mask);
        assert_eq!(libc::sigaction(sig, &sa, std::ptr::null_mut()), 0, "sigaction {sig}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let alarm_us: i64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(300);
    let usr1_us: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(700);
    let fork_every: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(8);
    println!("sigregs-test (aarch64): {secs} s, SIGALRM (thread) every {alarm_us} us, helper thread SIGUSR1 {usr1_us} us + SIGCHLD every {fork_every}");

    install(libc::SIGALRM);
    install(libc::SIGUSR1);
    install(libc::SIGCHLD);

    let main_thread = unsafe { libc::pthread_self() } as usize;
    let helper = std::thread::spawn(move || {
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            libc::sigaddset(&mut set, libc::SIGALRM);
            libc::sigaddset(&mut set, libc::SIGCHLD);
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        }
        let mut n = 0u64;
        while usr1_us != 0 && !STOP.load(Ordering::Relaxed) {
            unsafe {
                libc::pthread_kill(main_thread as libc::pthread_t, libc::SIGUSR1);
                if fork_every != 0 && n % fork_every == 0 {
                    let pid = libc::fork();
                    if pid == 0 {
                        libc::_exit(0);
                    } else if pid > 0 {
                        let mut st = 0;
                        libc::waitpid(pid, &mut st, 0);
                    }
                }
            }
            n += 1;
            std::thread::sleep(Duration::from_micros(usr1_us));
        }
    });

    // setitimer is not implemented in relibc on Redox: a helper thread raises SIGALRM at the main thread.
    let alarm_thread = std::thread::spawn(move || {
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            libc::sigaddset(&mut set, libc::SIGUSR1);
            libc::sigaddset(&mut set, libc::SIGCHLD);
            libc::sigaddset(&mut set, libc::SIGALRM);
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        }
        while !STOP.load(Ordering::Relaxed) {
            if SENT_NS.load(Ordering::Relaxed) == 0 {
                SENT_NS.store(now_ns(), Ordering::Relaxed);
            }
            unsafe { libc::pthread_kill(main_thread as libc::pthread_t, libc::SIGALRM) };
            std::thread::sleep(Duration::from_micros(alarm_us as u64));
        }
    });

    let start = Instant::now();
    let mut rounds = 0u64;
    let mut last = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        unsafe {
            if rounds % 2 == 0 {
                sigregs_run_a(20_000)
            } else {
                sigregs_run_b(20_000)
            }
        };
        rounds += 1;
        if last.elapsed() >= Duration::from_secs(2) {
            last = Instant::now();
            let (bad, nbad) = unsafe { (sigregs_bad, sigregs_nbad) };
            println!(
                "  t={:>3}s rounds {} signals: ALRM {} USR1 {} CHLD {}; mismatches {} (mask {:#x})",
                start.elapsed().as_secs(), rounds, ALRM.load(Ordering::Relaxed), USR1.load(Ordering::Relaxed),
                CHLD.load(Ordering::Relaxed), nbad, bad
            );
        }
    }
    STOP.store(true, Ordering::Relaxed);
    let _ = helper.join();
    let _ = alarm_thread.join();
    let (bad, nbad) = unsafe { (sigregs_bad, sigregs_nbad) };
    let total = ALRM.load(Ordering::Relaxed) + USR1.load(Ordering::Relaxed) + CHLD.load(Ordering::Relaxed);
    let n = LAT_N.load(Ordering::Relaxed).max(1);
    println!(
        "sigregs-test: delivery latency (SIGALRM stamped just before pthread_kill): {} samples, avg {:.2} ms, max {:.2} ms",
        LAT_N.load(Ordering::Relaxed),
        LAT_SUM_NS.load(Ordering::Relaxed) as f64 / n as f64 / 1e6,
        LAT_MAX_NS.load(Ordering::Relaxed) as f64 / 1e6
    );
    println!(
        "sigregs-test: {} rounds, {} signals (ALRM {} USR1 {} CHLD {}), mismatches {} (mask {:#x}: bits 0-30 x0-x30, 32-63 v0-v31)",
        rounds, total, ALRM.load(Ordering::Relaxed), USR1.load(Ordering::Relaxed), CHLD.load(Ordering::Relaxed), nbad, bad
    );
    if nbad == 0 && total > 0 {
        println!("sigregs-test: PASS");
    } else if total == 0 {
        println!("sigregs-test: FAIL (no signal was delivered mid-loop)");
        std::process::exit(2);
    } else {
        println!("sigregs-test: FAIL");
        std::process::exit(1);
    }
}
'''
src = src.replace("@@ASM@@", asm).replace("@@CLOB_G@@", clob_g).replace("@@CLOB_V@@", clob_v).replace("@@OUTS@@", outs)
open("project/src/main.rs", "w").write(src)
