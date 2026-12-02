//! Register preservation across asynchronous signals, aarch64 port (old-tracker#7, #11; the x86_64 original is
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
.text
.balign 16
.global sigregs_run_a
sigregs_run_a:
    sub sp, sp, #208
    str x18, [sp, #192]
    str x0, [sp]
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    stp x29, x30, [sp, #96]
    stp d8, d9, [sp, #112]
    stp d10, d11, [sp, #128]
    stp d12, d13, [sp, #144]
    stp d14, d15, [sp, #160]
    ldr q0, .Lv0_sigregs_run_a
    ldr q1, .Lv1_sigregs_run_a
    ldr q2, .Lv2_sigregs_run_a
    ldr q3, .Lv3_sigregs_run_a
    ldr q4, .Lv4_sigregs_run_a
    ldr q5, .Lv5_sigregs_run_a
    ldr q6, .Lv6_sigregs_run_a
    ldr q7, .Lv7_sigregs_run_a
    ldr q8, .Lv8_sigregs_run_a
    ldr q9, .Lv9_sigregs_run_a
    ldr q10, .Lv10_sigregs_run_a
    ldr q11, .Lv11_sigregs_run_a
    ldr q12, .Lv12_sigregs_run_a
    ldr q13, .Lv13_sigregs_run_a
    ldr q14, .Lv14_sigregs_run_a
    ldr q15, .Lv15_sigregs_run_a
    ldr q16, .Lv16_sigregs_run_a
    ldr q17, .Lv17_sigregs_run_a
    ldr q18, .Lv18_sigregs_run_a
    ldr q19, .Lv19_sigregs_run_a
    ldr q20, .Lv20_sigregs_run_a
    ldr q21, .Lv21_sigregs_run_a
    ldr q22, .Lv22_sigregs_run_a
    ldr q23, .Lv23_sigregs_run_a
    ldr q24, .Lv24_sigregs_run_a
    ldr q25, .Lv25_sigregs_run_a
    ldr q26, .Lv26_sigregs_run_a
    ldr q27, .Lv27_sigregs_run_a
    ldr q28, .Lv28_sigregs_run_a
    ldr q29, .Lv29_sigregs_run_a
    ldr q30, .Lv30_sigregs_run_a
    ldr q31, .Lv31_sigregs_run_a
    ldr x0, .Lg0_sigregs_run_a
    ldr x1, .Lg1_sigregs_run_a
    ldr x2, .Lg2_sigregs_run_a
    ldr x3, .Lg3_sigregs_run_a
    ldr x4, .Lg4_sigregs_run_a
    ldr x5, .Lg5_sigregs_run_a
    ldr x6, .Lg6_sigregs_run_a
    ldr x7, .Lg7_sigregs_run_a
    ldr x8, .Lg8_sigregs_run_a
    ldr x9, .Lg9_sigregs_run_a
    ldr x10, .Lg10_sigregs_run_a
    ldr x11, .Lg11_sigregs_run_a
    ldr x12, .Lg12_sigregs_run_a
    ldr x13, .Lg13_sigregs_run_a
    ldr x14, .Lg14_sigregs_run_a
    ldr x15, .Lg15_sigregs_run_a
    ldr x16, .Lg16_sigregs_run_a
    ldr x17, .Lg17_sigregs_run_a
    ldr x18, .Lg18_sigregs_run_a
    ldr x19, .Lg19_sigregs_run_a
    ldr x20, .Lg20_sigregs_run_a
    ldr x21, .Lg21_sigregs_run_a
    ldr x22, .Lg22_sigregs_run_a
    ldr x23, .Lg23_sigregs_run_a
    ldr x24, .Lg24_sigregs_run_a
    ldr x25, .Lg25_sigregs_run_a
    ldr x26, .Lg26_sigregs_run_a
    ldr x27, .Lg27_sigregs_run_a
    ldr x28, .Lg28_sigregs_run_a
    ldr x29, .Lg29_sigregs_run_a
    ldr x30, .Lg30_sigregs_run_a
.Lloop_sigregs_run_a:
    fmov d30, x0
    ldr d31, .Lg0_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg0_sigregs_run_a
.Lokg0_sigregs_run_a:
    fmov d30, x1
    ldr d31, .Lg1_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg1_sigregs_run_a
.Lokg1_sigregs_run_a:
    fmov d30, x2
    ldr d31, .Lg2_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg2_sigregs_run_a
.Lokg2_sigregs_run_a:
    fmov d30, x3
    ldr d31, .Lg3_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg3_sigregs_run_a
.Lokg3_sigregs_run_a:
    fmov d30, x4
    ldr d31, .Lg4_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg4_sigregs_run_a
.Lokg4_sigregs_run_a:
    fmov d30, x5
    ldr d31, .Lg5_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg5_sigregs_run_a
.Lokg5_sigregs_run_a:
    fmov d30, x6
    ldr d31, .Lg6_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg6_sigregs_run_a
.Lokg6_sigregs_run_a:
    fmov d30, x7
    ldr d31, .Lg7_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg7_sigregs_run_a
.Lokg7_sigregs_run_a:
    fmov d30, x8
    ldr d31, .Lg8_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg8_sigregs_run_a
.Lokg8_sigregs_run_a:
    fmov d30, x9
    ldr d31, .Lg9_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg9_sigregs_run_a
.Lokg9_sigregs_run_a:
    fmov d30, x10
    ldr d31, .Lg10_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg10_sigregs_run_a
.Lokg10_sigregs_run_a:
    fmov d30, x11
    ldr d31, .Lg11_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg11_sigregs_run_a
.Lokg11_sigregs_run_a:
    fmov d30, x12
    ldr d31, .Lg12_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg12_sigregs_run_a
.Lokg12_sigregs_run_a:
    fmov d30, x13
    ldr d31, .Lg13_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg13_sigregs_run_a
.Lokg13_sigregs_run_a:
    fmov d30, x14
    ldr d31, .Lg14_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg14_sigregs_run_a
.Lokg14_sigregs_run_a:
    fmov d30, x15
    ldr d31, .Lg15_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg15_sigregs_run_a
.Lokg15_sigregs_run_a:
    fmov d30, x16
    ldr d31, .Lg16_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg16_sigregs_run_a
.Lokg16_sigregs_run_a:
    fmov d30, x17
    ldr d31, .Lg17_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg17_sigregs_run_a
.Lokg17_sigregs_run_a:
    fmov d30, x18
    ldr d31, .Lg18_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg18_sigregs_run_a
.Lokg18_sigregs_run_a:
    fmov d30, x19
    ldr d31, .Lg19_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg19_sigregs_run_a
.Lokg19_sigregs_run_a:
    fmov d30, x20
    ldr d31, .Lg20_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg20_sigregs_run_a
.Lokg20_sigregs_run_a:
    fmov d30, x21
    ldr d31, .Lg21_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg21_sigregs_run_a
.Lokg21_sigregs_run_a:
    fmov d30, x22
    ldr d31, .Lg22_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg22_sigregs_run_a
.Lokg22_sigregs_run_a:
    fmov d30, x23
    ldr d31, .Lg23_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg23_sigregs_run_a
.Lokg23_sigregs_run_a:
    fmov d30, x24
    ldr d31, .Lg24_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg24_sigregs_run_a
.Lokg24_sigregs_run_a:
    fmov d30, x25
    ldr d31, .Lg25_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg25_sigregs_run_a
.Lokg25_sigregs_run_a:
    fmov d30, x26
    ldr d31, .Lg26_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg26_sigregs_run_a
.Lokg26_sigregs_run_a:
    fmov d30, x27
    ldr d31, .Lg27_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg27_sigregs_run_a
.Lokg27_sigregs_run_a:
    fmov d30, x28
    ldr d31, .Lg28_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg28_sigregs_run_a
.Lokg28_sigregs_run_a:
    fmov d30, x29
    ldr d31, .Lg29_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg29_sigregs_run_a
.Lokg29_sigregs_run_a:
    fmov d30, x30
    ldr d31, .Lg30_sigregs_run_a
    fcmp d30, d31
    b.ne .Lbadg30_sigregs_run_a
.Lokg30_sigregs_run_a:
    ldr q31, .Lv0_sigregs_run_a
    eor v31.16b, v0.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv0_sigregs_run_a
.Lokv0_sigregs_run_a:
    ldr q31, .Lv1_sigregs_run_a
    eor v31.16b, v1.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv1_sigregs_run_a
.Lokv1_sigregs_run_a:
    ldr q31, .Lv2_sigregs_run_a
    eor v31.16b, v2.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv2_sigregs_run_a
.Lokv2_sigregs_run_a:
    ldr q31, .Lv3_sigregs_run_a
    eor v31.16b, v3.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv3_sigregs_run_a
.Lokv3_sigregs_run_a:
    ldr q31, .Lv4_sigregs_run_a
    eor v31.16b, v4.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv4_sigregs_run_a
.Lokv4_sigregs_run_a:
    ldr q31, .Lv5_sigregs_run_a
    eor v31.16b, v5.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv5_sigregs_run_a
.Lokv5_sigregs_run_a:
    ldr q31, .Lv6_sigregs_run_a
    eor v31.16b, v6.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv6_sigregs_run_a
.Lokv6_sigregs_run_a:
    ldr q31, .Lv7_sigregs_run_a
    eor v31.16b, v7.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv7_sigregs_run_a
.Lokv7_sigregs_run_a:
    ldr q31, .Lv8_sigregs_run_a
    eor v31.16b, v8.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv8_sigregs_run_a
.Lokv8_sigregs_run_a:
    ldr q31, .Lv9_sigregs_run_a
    eor v31.16b, v9.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv9_sigregs_run_a
.Lokv9_sigregs_run_a:
    ldr q31, .Lv10_sigregs_run_a
    eor v31.16b, v10.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv10_sigregs_run_a
.Lokv10_sigregs_run_a:
    ldr q31, .Lv11_sigregs_run_a
    eor v31.16b, v11.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv11_sigregs_run_a
.Lokv11_sigregs_run_a:
    ldr q31, .Lv12_sigregs_run_a
    eor v31.16b, v12.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv12_sigregs_run_a
.Lokv12_sigregs_run_a:
    ldr q31, .Lv13_sigregs_run_a
    eor v31.16b, v13.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv13_sigregs_run_a
.Lokv13_sigregs_run_a:
    ldr q31, .Lv14_sigregs_run_a
    eor v31.16b, v14.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv14_sigregs_run_a
.Lokv14_sigregs_run_a:
    ldr q31, .Lv15_sigregs_run_a
    eor v31.16b, v15.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv15_sigregs_run_a
.Lokv15_sigregs_run_a:
    ldr q31, .Lv16_sigregs_run_a
    eor v31.16b, v16.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv16_sigregs_run_a
.Lokv16_sigregs_run_a:
    ldr q31, .Lv17_sigregs_run_a
    eor v31.16b, v17.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv17_sigregs_run_a
.Lokv17_sigregs_run_a:
    ldr q31, .Lv18_sigregs_run_a
    eor v31.16b, v18.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv18_sigregs_run_a
.Lokv18_sigregs_run_a:
    ldr q31, .Lv19_sigregs_run_a
    eor v31.16b, v19.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv19_sigregs_run_a
.Lokv19_sigregs_run_a:
    ldr q31, .Lv20_sigregs_run_a
    eor v31.16b, v20.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv20_sigregs_run_a
.Lokv20_sigregs_run_a:
    ldr q31, .Lv21_sigregs_run_a
    eor v31.16b, v21.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv21_sigregs_run_a
.Lokv21_sigregs_run_a:
    ldr q31, .Lv22_sigregs_run_a
    eor v31.16b, v22.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv22_sigregs_run_a
.Lokv22_sigregs_run_a:
    ldr q31, .Lv23_sigregs_run_a
    eor v31.16b, v23.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv23_sigregs_run_a
.Lokv23_sigregs_run_a:
    ldr q31, .Lv24_sigregs_run_a
    eor v31.16b, v24.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv24_sigregs_run_a
.Lokv24_sigregs_run_a:
    ldr q31, .Lv25_sigregs_run_a
    eor v31.16b, v25.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv25_sigregs_run_a
.Lokv25_sigregs_run_a:
    ldr q31, .Lv26_sigregs_run_a
    eor v31.16b, v26.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv26_sigregs_run_a
.Lokv26_sigregs_run_a:
    ldr q31, .Lv27_sigregs_run_a
    eor v31.16b, v27.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv27_sigregs_run_a
.Lokv27_sigregs_run_a:
    ldr q31, .Lv28_sigregs_run_a
    eor v31.16b, v28.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv28_sigregs_run_a
.Lokv28_sigregs_run_a:
    ldr q31, .Lv29_sigregs_run_a
    eor v31.16b, v29.16b, v31.16b
    umaxv b30, v31.16b
    fcmp d30, #0.0
    b.ne .Lbadv29_sigregs_run_a
.Lokv29_sigregs_run_a:
    str x0, [sp, #8]
    ldr x0, [sp]
    subs x0, x0, #1
    str x0, [sp]
    ldr x0, [sp, #8]
    b.ne .Lloop_sigregs_run_a
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp x29, x30, [sp, #96]
    ldp d8, d9, [sp, #112]
    ldp d10, d11, [sp, #128]
    ldp d12, d13, [sp, #144]
    ldp d14, d15, [sp, #160]
    ldr x18, [sp, #192]
    mov x0, xzr
    add sp, sp, #208
    ret
.Lbadg0_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #0
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x0, .Lg0_sigregs_run_a
    b .Lokg0_sigregs_run_a
.Lbadg1_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #1
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x1, .Lg1_sigregs_run_a
    b .Lokg1_sigregs_run_a
.Lbadg2_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #2
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x2, .Lg2_sigregs_run_a
    b .Lokg2_sigregs_run_a
.Lbadg3_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #3
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x3, .Lg3_sigregs_run_a
    b .Lokg3_sigregs_run_a
.Lbadg4_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #4
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x4, .Lg4_sigregs_run_a
    b .Lokg4_sigregs_run_a
.Lbadg5_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #5
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x5, .Lg5_sigregs_run_a
    b .Lokg5_sigregs_run_a
.Lbadg6_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #6
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x6, .Lg6_sigregs_run_a
    b .Lokg6_sigregs_run_a
.Lbadg7_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #7
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x7, .Lg7_sigregs_run_a
    b .Lokg7_sigregs_run_a
.Lbadg8_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #8
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x8, .Lg8_sigregs_run_a
    b .Lokg8_sigregs_run_a
.Lbadg9_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #9
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x9, .Lg9_sigregs_run_a
    b .Lokg9_sigregs_run_a
.Lbadg10_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #10
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x10, .Lg10_sigregs_run_a
    b .Lokg10_sigregs_run_a
.Lbadg11_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #11
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x11, .Lg11_sigregs_run_a
    b .Lokg11_sigregs_run_a
.Lbadg12_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #12
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x12, .Lg12_sigregs_run_a
    b .Lokg12_sigregs_run_a
.Lbadg13_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #13
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x13, .Lg13_sigregs_run_a
    b .Lokg13_sigregs_run_a
.Lbadg14_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #14
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x14, .Lg14_sigregs_run_a
    b .Lokg14_sigregs_run_a
.Lbadg15_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #15
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x15, .Lg15_sigregs_run_a
    b .Lokg15_sigregs_run_a
.Lbadg16_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #16
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x16, .Lg16_sigregs_run_a
    b .Lokg16_sigregs_run_a
.Lbadg17_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #17
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x17, .Lg17_sigregs_run_a
    b .Lokg17_sigregs_run_a
.Lbadg18_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #18
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x18, .Lg18_sigregs_run_a
    b .Lokg18_sigregs_run_a
.Lbadg19_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #19
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x19, .Lg19_sigregs_run_a
    b .Lokg19_sigregs_run_a
.Lbadg20_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #20
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x20, .Lg20_sigregs_run_a
    b .Lokg20_sigregs_run_a
.Lbadg21_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #21
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x21, .Lg21_sigregs_run_a
    b .Lokg21_sigregs_run_a
.Lbadg22_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #22
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x22, .Lg22_sigregs_run_a
    b .Lokg22_sigregs_run_a
.Lbadg23_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #23
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x23, .Lg23_sigregs_run_a
    b .Lokg23_sigregs_run_a
.Lbadg24_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #24
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x24, .Lg24_sigregs_run_a
    b .Lokg24_sigregs_run_a
.Lbadg25_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #25
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x25, .Lg25_sigregs_run_a
    b .Lokg25_sigregs_run_a
.Lbadg26_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #26
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x26, .Lg26_sigregs_run_a
    b .Lokg26_sigregs_run_a
.Lbadg27_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #27
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x27, .Lg27_sigregs_run_a
    b .Lokg27_sigregs_run_a
.Lbadg28_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #28
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x28, .Lg28_sigregs_run_a
    b .Lokg28_sigregs_run_a
.Lbadg29_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #29
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x29, .Lg29_sigregs_run_a
    b .Lokg29_sigregs_run_a
.Lbadg30_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #30
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x30, .Lg30_sigregs_run_a
    b .Lokg30_sigregs_run_a
.Lbadv0_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #32
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q0, .Lv0_sigregs_run_a
    b .Lokv0_sigregs_run_a
.Lbadv1_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #33
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q1, .Lv1_sigregs_run_a
    b .Lokv1_sigregs_run_a
.Lbadv2_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #34
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q2, .Lv2_sigregs_run_a
    b .Lokv2_sigregs_run_a
.Lbadv3_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #35
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q3, .Lv3_sigregs_run_a
    b .Lokv3_sigregs_run_a
.Lbadv4_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #36
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q4, .Lv4_sigregs_run_a
    b .Lokv4_sigregs_run_a
.Lbadv5_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #37
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q5, .Lv5_sigregs_run_a
    b .Lokv5_sigregs_run_a
.Lbadv6_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #38
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q6, .Lv6_sigregs_run_a
    b .Lokv6_sigregs_run_a
.Lbadv7_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #39
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q7, .Lv7_sigregs_run_a
    b .Lokv7_sigregs_run_a
.Lbadv8_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #40
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q8, .Lv8_sigregs_run_a
    b .Lokv8_sigregs_run_a
.Lbadv9_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #41
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q9, .Lv9_sigregs_run_a
    b .Lokv9_sigregs_run_a
.Lbadv10_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #42
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q10, .Lv10_sigregs_run_a
    b .Lokv10_sigregs_run_a
.Lbadv11_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #43
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q11, .Lv11_sigregs_run_a
    b .Lokv11_sigregs_run_a
.Lbadv12_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #44
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q12, .Lv12_sigregs_run_a
    b .Lokv12_sigregs_run_a
.Lbadv13_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #45
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q13, .Lv13_sigregs_run_a
    b .Lokv13_sigregs_run_a
.Lbadv14_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #46
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q14, .Lv14_sigregs_run_a
    b .Lokv14_sigregs_run_a
.Lbadv15_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #47
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q15, .Lv15_sigregs_run_a
    b .Lokv15_sigregs_run_a
.Lbadv16_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #48
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q16, .Lv16_sigregs_run_a
    b .Lokv16_sigregs_run_a
.Lbadv17_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #49
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q17, .Lv17_sigregs_run_a
    b .Lokv17_sigregs_run_a
.Lbadv18_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #50
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q18, .Lv18_sigregs_run_a
    b .Lokv18_sigregs_run_a
.Lbadv19_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #51
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q19, .Lv19_sigregs_run_a
    b .Lokv19_sigregs_run_a
.Lbadv20_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #52
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q20, .Lv20_sigregs_run_a
    b .Lokv20_sigregs_run_a
.Lbadv21_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #53
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q21, .Lv21_sigregs_run_a
    b .Lokv21_sigregs_run_a
.Lbadv22_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #54
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q22, .Lv22_sigregs_run_a
    b .Lokv22_sigregs_run_a
.Lbadv23_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #55
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q23, .Lv23_sigregs_run_a
    b .Lokv23_sigregs_run_a
.Lbadv24_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #56
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q24, .Lv24_sigregs_run_a
    b .Lokv24_sigregs_run_a
.Lbadv25_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #57
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q25, .Lv25_sigregs_run_a
    b .Lokv25_sigregs_run_a
.Lbadv26_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #58
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q26, .Lv26_sigregs_run_a
    b .Lokv26_sigregs_run_a
.Lbadv27_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #59
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q27, .Lv27_sigregs_run_a
    b .Lokv27_sigregs_run_a
.Lbadv28_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #60
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q28, .Lv28_sigregs_run_a
    b .Lokv28_sigregs_run_a
.Lbadv29_sigregs_run_a:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #61
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q29, .Lv29_sigregs_run_a
    b .Lokv29_sigregs_run_a
.balign 16
.Lv0_sigregs_run_a:
    .quad 10504851733148667724, 8245689269081739201
.Lv1_sigregs_run_a:
    .quad 14536745877725652448, 14018249006313257139
.Lv2_sigregs_run_a:
    .quad 6146651012361080074, 15040053225167654957
.Lv3_sigregs_run_a:
    .quad 9773702205951951588, 10736284009945707924
.Lv4_sigregs_run_a:
    .quad 12261696938910494156, 10019400014202464008
.Lv5_sigregs_run_a:
    .quad 8411078300203100415, 12415379566657393210
.Lv6_sigregs_run_a:
    .quad 17978661150957241308, 11596587189416364463
.Lv7_sigregs_run_a:
    .quad 14592738014993703393, 8543376628483790013
.Lv8_sigregs_run_a:
    .quad 11926746856389307668, 16562469221367394687
.Lv9_sigregs_run_a:
    .quad 9998788810513939282, 434023991762876223
.Lv10_sigregs_run_a:
    .quad 3569445173951663750, 471454445538361281
.Lv11_sigregs_run_a:
    .quad 7078004057018745895, 7946731544886155434
.Lv12_sigregs_run_a:
    .quad 4756810481894147236, 6101339626345012361
.Lv13_sigregs_run_a:
    .quad 8104297141586461815, 17692840873879805519
.Lv14_sigregs_run_a:
    .quad 6988062401285143764, 17272046443783334435
.Lv15_sigregs_run_a:
    .quad 4958187007797911805, 16565933954182181485
.Lv16_sigregs_run_a:
    .quad 10404102662621037586, 937825532239018566
.Lv17_sigregs_run_a:
    .quad 12190526350545856959, 8064312507651735278
.Lv18_sigregs_run_a:
    .quad 4232829939627881746, 6289963864773070162
.Lv19_sigregs_run_a:
    .quad 17461747121812079144, 13482600294423762708
.Lv20_sigregs_run_a:
    .quad 11234264876820248372, 11560161003998614421
.Lv21_sigregs_run_a:
    .quad 12970337821921972076, 10683285551334649414
.Lv22_sigregs_run_a:
    .quad 14039521722736525154, 13133097601462538459
.Lv23_sigregs_run_a:
    .quad 1168046038866438726, 910391988884711540
.Lv24_sigregs_run_a:
    .quad 1838720332792935092, 8108088320871941841
.Lv25_sigregs_run_a:
    .quad 7856179225287117309, 4751355603055834466
.Lv26_sigregs_run_a:
    .quad 1553254320158396014, 186369487619499608
.Lv27_sigregs_run_a:
    .quad 3053140707404643177, 5377230310517192412
.Lv28_sigregs_run_a:
    .quad 8788279561893470171, 9145653583236083409
.Lv29_sigregs_run_a:
    .quad 5224039108515341819, 6400425465926540267
.Lv30_sigregs_run_a:
    .quad 5934215233911835240, 4841287012115770999
.Lv31_sigregs_run_a:
    .quad 14996907524591770526, 834639784291587997
.Lg0_sigregs_run_a:
    .quad 4607798979770365872
.Lg1_sigregs_run_a:
    .quad 4607615857419824331
.Lg2_sigregs_run_a:
    .quad 4608526265215839561
.Lg3_sigregs_run_a:
    .quad 4608560104472744626
.Lg4_sigregs_run_a:
    .quad 4610172913328845158
.Lg5_sigregs_run_a:
    .quad 4608958230963709222
.Lg6_sigregs_run_a:
    .quad 4609411870307552143
.Lg7_sigregs_run_a:
    .quad 4610499522112317190
.Lg8_sigregs_run_a:
    .quad 4610758233156074098
.Lg9_sigregs_run_a:
    .quad 4607496398397879033
.Lg10_sigregs_run_a:
    .quad 4610544510433963780
.Lg11_sigregs_run_a:
    .quad 4610585745384924424
.Lg12_sigregs_run_a:
    .quad 4610053608929449646
.Lg13_sigregs_run_a:
    .quad 4610135514219339105
.Lg14_sigregs_run_a:
    .quad 4611264804919349348
.Lg15_sigregs_run_a:
    .quad 4609377660171042033
.Lg16_sigregs_run_a:
    .quad 4609394477211895712
.Lg17_sigregs_run_a:
    .quad 4611236254804858275
.Lg18_sigregs_run_a:
    .quad 4608371178728753487
.Lg19_sigregs_run_a:
    .quad 4611555024156152323
.Lg20_sigregs_run_a:
    .quad 4608622229204093046
.Lg21_sigregs_run_a:
    .quad 4607934448662043529
.Lg22_sigregs_run_a:
    .quad 4607748344475590713
.Lg23_sigregs_run_a:
    .quad 4610932151799103353
.Lg24_sigregs_run_a:
    .quad 4610401116725506312
.Lg25_sigregs_run_a:
    .quad 4608738164137716331
.Lg26_sigregs_run_a:
    .quad 4610205544108003916
.Lg27_sigregs_run_a:
    .quad 4608190781299753512
.Lg28_sigregs_run_a:
    .quad 4609017024735653793
.Lg29_sigregs_run_a:
    .quad 4611514249527911202
.Lg30_sigregs_run_a:
    .quad 4608902740787177624
.balign 16
.global sigregs_run_b
sigregs_run_b:
    sub sp, sp, #208
    str x18, [sp, #192]
    str x0, [sp]
    stp x19, x20, [sp, #16]
    stp x21, x22, [sp, #32]
    stp x23, x24, [sp, #48]
    stp x25, x26, [sp, #64]
    stp x27, x28, [sp, #80]
    stp x29, x30, [sp, #96]
    stp d8, d9, [sp, #112]
    stp d10, d11, [sp, #128]
    stp d12, d13, [sp, #144]
    stp d14, d15, [sp, #160]
    ldr q0, .Lv0_sigregs_run_b
    ldr q1, .Lv1_sigregs_run_b
    ldr q2, .Lv2_sigregs_run_b
    ldr q3, .Lv3_sigregs_run_b
    ldr q4, .Lv4_sigregs_run_b
    ldr q5, .Lv5_sigregs_run_b
    ldr q6, .Lv6_sigregs_run_b
    ldr q7, .Lv7_sigregs_run_b
    ldr q8, .Lv8_sigregs_run_b
    ldr q9, .Lv9_sigregs_run_b
    ldr q10, .Lv10_sigregs_run_b
    ldr q11, .Lv11_sigregs_run_b
    ldr q12, .Lv12_sigregs_run_b
    ldr q13, .Lv13_sigregs_run_b
    ldr q14, .Lv14_sigregs_run_b
    ldr q15, .Lv15_sigregs_run_b
    ldr q16, .Lv16_sigregs_run_b
    ldr q17, .Lv17_sigregs_run_b
    ldr q18, .Lv18_sigregs_run_b
    ldr q19, .Lv19_sigregs_run_b
    ldr q20, .Lv20_sigregs_run_b
    ldr q21, .Lv21_sigregs_run_b
    ldr q22, .Lv22_sigregs_run_b
    ldr q23, .Lv23_sigregs_run_b
    ldr q24, .Lv24_sigregs_run_b
    ldr q25, .Lv25_sigregs_run_b
    ldr q26, .Lv26_sigregs_run_b
    ldr q27, .Lv27_sigregs_run_b
    ldr q28, .Lv28_sigregs_run_b
    ldr q29, .Lv29_sigregs_run_b
    ldr q30, .Lv30_sigregs_run_b
    ldr q31, .Lv31_sigregs_run_b
    ldr x0, .Lg0_sigregs_run_b
    ldr x1, .Lg1_sigregs_run_b
    ldr x2, .Lg2_sigregs_run_b
    ldr x3, .Lg3_sigregs_run_b
    ldr x4, .Lg4_sigregs_run_b
    ldr x5, .Lg5_sigregs_run_b
    ldr x6, .Lg6_sigregs_run_b
    ldr x7, .Lg7_sigregs_run_b
    ldr x8, .Lg8_sigregs_run_b
    ldr x9, .Lg9_sigregs_run_b
    ldr x10, .Lg10_sigregs_run_b
    ldr x11, .Lg11_sigregs_run_b
    ldr x12, .Lg12_sigregs_run_b
    ldr x13, .Lg13_sigregs_run_b
    ldr x14, .Lg14_sigregs_run_b
    ldr x15, .Lg15_sigregs_run_b
    ldr x16, .Lg16_sigregs_run_b
    ldr x17, .Lg17_sigregs_run_b
    ldr x18, .Lg18_sigregs_run_b
    ldr x19, .Lg19_sigregs_run_b
    ldr x20, .Lg20_sigregs_run_b
    ldr x21, .Lg21_sigregs_run_b
    ldr x22, .Lg22_sigregs_run_b
    ldr x23, .Lg23_sigregs_run_b
    ldr x24, .Lg24_sigregs_run_b
    ldr x25, .Lg25_sigregs_run_b
    ldr x26, .Lg26_sigregs_run_b
    ldr x27, .Lg27_sigregs_run_b
    ldr x28, .Lg28_sigregs_run_b
    ldr x29, .Lg29_sigregs_run_b
    ldr x30, .Lg30_sigregs_run_b
.Lloop_sigregs_run_b:
    fmov d28, x0
    ldr d29, .Lg0_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg0_sigregs_run_b
.Lokg0_sigregs_run_b:
    fmov d28, x1
    ldr d29, .Lg1_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg1_sigregs_run_b
.Lokg1_sigregs_run_b:
    fmov d28, x2
    ldr d29, .Lg2_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg2_sigregs_run_b
.Lokg2_sigregs_run_b:
    fmov d28, x3
    ldr d29, .Lg3_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg3_sigregs_run_b
.Lokg3_sigregs_run_b:
    fmov d28, x4
    ldr d29, .Lg4_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg4_sigregs_run_b
.Lokg4_sigregs_run_b:
    fmov d28, x5
    ldr d29, .Lg5_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg5_sigregs_run_b
.Lokg5_sigregs_run_b:
    fmov d28, x6
    ldr d29, .Lg6_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg6_sigregs_run_b
.Lokg6_sigregs_run_b:
    fmov d28, x7
    ldr d29, .Lg7_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg7_sigregs_run_b
.Lokg7_sigregs_run_b:
    fmov d28, x8
    ldr d29, .Lg8_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg8_sigregs_run_b
.Lokg8_sigregs_run_b:
    fmov d28, x9
    ldr d29, .Lg9_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg9_sigregs_run_b
.Lokg9_sigregs_run_b:
    fmov d28, x10
    ldr d29, .Lg10_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg10_sigregs_run_b
.Lokg10_sigregs_run_b:
    fmov d28, x11
    ldr d29, .Lg11_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg11_sigregs_run_b
.Lokg11_sigregs_run_b:
    fmov d28, x12
    ldr d29, .Lg12_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg12_sigregs_run_b
.Lokg12_sigregs_run_b:
    fmov d28, x13
    ldr d29, .Lg13_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg13_sigregs_run_b
.Lokg13_sigregs_run_b:
    fmov d28, x14
    ldr d29, .Lg14_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg14_sigregs_run_b
.Lokg14_sigregs_run_b:
    fmov d28, x15
    ldr d29, .Lg15_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg15_sigregs_run_b
.Lokg15_sigregs_run_b:
    fmov d28, x16
    ldr d29, .Lg16_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg16_sigregs_run_b
.Lokg16_sigregs_run_b:
    fmov d28, x17
    ldr d29, .Lg17_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg17_sigregs_run_b
.Lokg17_sigregs_run_b:
    fmov d28, x18
    ldr d29, .Lg18_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg18_sigregs_run_b
.Lokg18_sigregs_run_b:
    fmov d28, x19
    ldr d29, .Lg19_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg19_sigregs_run_b
.Lokg19_sigregs_run_b:
    fmov d28, x20
    ldr d29, .Lg20_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg20_sigregs_run_b
.Lokg20_sigregs_run_b:
    fmov d28, x21
    ldr d29, .Lg21_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg21_sigregs_run_b
.Lokg21_sigregs_run_b:
    fmov d28, x22
    ldr d29, .Lg22_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg22_sigregs_run_b
.Lokg22_sigregs_run_b:
    fmov d28, x23
    ldr d29, .Lg23_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg23_sigregs_run_b
.Lokg23_sigregs_run_b:
    fmov d28, x24
    ldr d29, .Lg24_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg24_sigregs_run_b
.Lokg24_sigregs_run_b:
    fmov d28, x25
    ldr d29, .Lg25_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg25_sigregs_run_b
.Lokg25_sigregs_run_b:
    fmov d28, x26
    ldr d29, .Lg26_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg26_sigregs_run_b
.Lokg26_sigregs_run_b:
    fmov d28, x27
    ldr d29, .Lg27_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg27_sigregs_run_b
.Lokg27_sigregs_run_b:
    fmov d28, x28
    ldr d29, .Lg28_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg28_sigregs_run_b
.Lokg28_sigregs_run_b:
    fmov d28, x29
    ldr d29, .Lg29_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg29_sigregs_run_b
.Lokg29_sigregs_run_b:
    fmov d28, x30
    ldr d29, .Lg30_sigregs_run_b
    fcmp d28, d29
    b.ne .Lbadg30_sigregs_run_b
.Lokg30_sigregs_run_b:
    ldr q29, .Lv0_sigregs_run_b
    eor v29.16b, v0.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv0_sigregs_run_b
.Lokv0_sigregs_run_b:
    ldr q29, .Lv1_sigregs_run_b
    eor v29.16b, v1.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv1_sigregs_run_b
.Lokv1_sigregs_run_b:
    ldr q29, .Lv2_sigregs_run_b
    eor v29.16b, v2.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv2_sigregs_run_b
.Lokv2_sigregs_run_b:
    ldr q29, .Lv3_sigregs_run_b
    eor v29.16b, v3.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv3_sigregs_run_b
.Lokv3_sigregs_run_b:
    ldr q29, .Lv4_sigregs_run_b
    eor v29.16b, v4.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv4_sigregs_run_b
.Lokv4_sigregs_run_b:
    ldr q29, .Lv5_sigregs_run_b
    eor v29.16b, v5.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv5_sigregs_run_b
.Lokv5_sigregs_run_b:
    ldr q29, .Lv6_sigregs_run_b
    eor v29.16b, v6.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv6_sigregs_run_b
.Lokv6_sigregs_run_b:
    ldr q29, .Lv7_sigregs_run_b
    eor v29.16b, v7.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv7_sigregs_run_b
.Lokv7_sigregs_run_b:
    ldr q29, .Lv8_sigregs_run_b
    eor v29.16b, v8.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv8_sigregs_run_b
.Lokv8_sigregs_run_b:
    ldr q29, .Lv9_sigregs_run_b
    eor v29.16b, v9.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv9_sigregs_run_b
.Lokv9_sigregs_run_b:
    ldr q29, .Lv10_sigregs_run_b
    eor v29.16b, v10.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv10_sigregs_run_b
.Lokv10_sigregs_run_b:
    ldr q29, .Lv11_sigregs_run_b
    eor v29.16b, v11.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv11_sigregs_run_b
.Lokv11_sigregs_run_b:
    ldr q29, .Lv12_sigregs_run_b
    eor v29.16b, v12.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv12_sigregs_run_b
.Lokv12_sigregs_run_b:
    ldr q29, .Lv13_sigregs_run_b
    eor v29.16b, v13.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv13_sigregs_run_b
.Lokv13_sigregs_run_b:
    ldr q29, .Lv14_sigregs_run_b
    eor v29.16b, v14.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv14_sigregs_run_b
.Lokv14_sigregs_run_b:
    ldr q29, .Lv15_sigregs_run_b
    eor v29.16b, v15.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv15_sigregs_run_b
.Lokv15_sigregs_run_b:
    ldr q29, .Lv16_sigregs_run_b
    eor v29.16b, v16.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv16_sigregs_run_b
.Lokv16_sigregs_run_b:
    ldr q29, .Lv17_sigregs_run_b
    eor v29.16b, v17.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv17_sigregs_run_b
.Lokv17_sigregs_run_b:
    ldr q29, .Lv18_sigregs_run_b
    eor v29.16b, v18.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv18_sigregs_run_b
.Lokv18_sigregs_run_b:
    ldr q29, .Lv19_sigregs_run_b
    eor v29.16b, v19.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv19_sigregs_run_b
.Lokv19_sigregs_run_b:
    ldr q29, .Lv20_sigregs_run_b
    eor v29.16b, v20.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv20_sigregs_run_b
.Lokv20_sigregs_run_b:
    ldr q29, .Lv21_sigregs_run_b
    eor v29.16b, v21.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv21_sigregs_run_b
.Lokv21_sigregs_run_b:
    ldr q29, .Lv22_sigregs_run_b
    eor v29.16b, v22.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv22_sigregs_run_b
.Lokv22_sigregs_run_b:
    ldr q29, .Lv23_sigregs_run_b
    eor v29.16b, v23.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv23_sigregs_run_b
.Lokv23_sigregs_run_b:
    ldr q29, .Lv24_sigregs_run_b
    eor v29.16b, v24.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv24_sigregs_run_b
.Lokv24_sigregs_run_b:
    ldr q29, .Lv25_sigregs_run_b
    eor v29.16b, v25.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv25_sigregs_run_b
.Lokv25_sigregs_run_b:
    ldr q29, .Lv26_sigregs_run_b
    eor v29.16b, v26.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv26_sigregs_run_b
.Lokv26_sigregs_run_b:
    ldr q29, .Lv27_sigregs_run_b
    eor v29.16b, v27.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv27_sigregs_run_b
.Lokv27_sigregs_run_b:
    ldr q29, .Lv30_sigregs_run_b
    eor v29.16b, v30.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv30_sigregs_run_b
.Lokv30_sigregs_run_b:
    ldr q29, .Lv31_sigregs_run_b
    eor v29.16b, v31.16b, v29.16b
    umaxv b28, v29.16b
    fcmp d28, #0.0
    b.ne .Lbadv31_sigregs_run_b
.Lokv31_sigregs_run_b:
    str x0, [sp, #8]
    ldr x0, [sp]
    subs x0, x0, #1
    str x0, [sp]
    ldr x0, [sp, #8]
    b.ne .Lloop_sigregs_run_b
    ldp x19, x20, [sp, #16]
    ldp x21, x22, [sp, #32]
    ldp x23, x24, [sp, #48]
    ldp x25, x26, [sp, #64]
    ldp x27, x28, [sp, #80]
    ldp x29, x30, [sp, #96]
    ldp d8, d9, [sp, #112]
    ldp d10, d11, [sp, #128]
    ldp d12, d13, [sp, #144]
    ldp d14, d15, [sp, #160]
    ldr x18, [sp, #192]
    mov x0, xzr
    add sp, sp, #208
    ret
.Lbadg0_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #0
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x0, .Lg0_sigregs_run_b
    b .Lokg0_sigregs_run_b
.Lbadg1_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #1
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x1, .Lg1_sigregs_run_b
    b .Lokg1_sigregs_run_b
.Lbadg2_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #2
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x2, .Lg2_sigregs_run_b
    b .Lokg2_sigregs_run_b
.Lbadg3_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #3
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x3, .Lg3_sigregs_run_b
    b .Lokg3_sigregs_run_b
.Lbadg4_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #4
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x4, .Lg4_sigregs_run_b
    b .Lokg4_sigregs_run_b
.Lbadg5_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #5
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x5, .Lg5_sigregs_run_b
    b .Lokg5_sigregs_run_b
.Lbadg6_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #6
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x6, .Lg6_sigregs_run_b
    b .Lokg6_sigregs_run_b
.Lbadg7_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #7
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x7, .Lg7_sigregs_run_b
    b .Lokg7_sigregs_run_b
.Lbadg8_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #8
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x8, .Lg8_sigregs_run_b
    b .Lokg8_sigregs_run_b
.Lbadg9_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #9
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x9, .Lg9_sigregs_run_b
    b .Lokg9_sigregs_run_b
.Lbadg10_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #10
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x10, .Lg10_sigregs_run_b
    b .Lokg10_sigregs_run_b
.Lbadg11_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #11
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x11, .Lg11_sigregs_run_b
    b .Lokg11_sigregs_run_b
.Lbadg12_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #12
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x12, .Lg12_sigregs_run_b
    b .Lokg12_sigregs_run_b
.Lbadg13_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #13
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x13, .Lg13_sigregs_run_b
    b .Lokg13_sigregs_run_b
.Lbadg14_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #14
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x14, .Lg14_sigregs_run_b
    b .Lokg14_sigregs_run_b
.Lbadg15_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #15
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x15, .Lg15_sigregs_run_b
    b .Lokg15_sigregs_run_b
.Lbadg16_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #16
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x16, .Lg16_sigregs_run_b
    b .Lokg16_sigregs_run_b
.Lbadg17_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #17
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x17, .Lg17_sigregs_run_b
    b .Lokg17_sigregs_run_b
.Lbadg18_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #18
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x18, .Lg18_sigregs_run_b
    b .Lokg18_sigregs_run_b
.Lbadg19_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #19
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x19, .Lg19_sigregs_run_b
    b .Lokg19_sigregs_run_b
.Lbadg20_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #20
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x20, .Lg20_sigregs_run_b
    b .Lokg20_sigregs_run_b
.Lbadg21_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #21
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x21, .Lg21_sigregs_run_b
    b .Lokg21_sigregs_run_b
.Lbadg22_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #22
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x22, .Lg22_sigregs_run_b
    b .Lokg22_sigregs_run_b
.Lbadg23_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #23
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x23, .Lg23_sigregs_run_b
    b .Lokg23_sigregs_run_b
.Lbadg24_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #24
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x24, .Lg24_sigregs_run_b
    b .Lokg24_sigregs_run_b
.Lbadg25_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #25
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x25, .Lg25_sigregs_run_b
    b .Lokg25_sigregs_run_b
.Lbadg26_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #26
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x26, .Lg26_sigregs_run_b
    b .Lokg26_sigregs_run_b
.Lbadg27_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #27
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x27, .Lg27_sigregs_run_b
    b .Lokg27_sigregs_run_b
.Lbadg28_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #28
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x28, .Lg28_sigregs_run_b
    b .Lokg28_sigregs_run_b
.Lbadg29_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #29
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x29, .Lg29_sigregs_run_b
    b .Lokg29_sigregs_run_b
.Lbadg30_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #30
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr x30, .Lg30_sigregs_run_b
    b .Lokg30_sigregs_run_b
.Lbadv0_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #32
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q0, .Lv0_sigregs_run_b
    b .Lokv0_sigregs_run_b
.Lbadv1_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #33
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q1, .Lv1_sigregs_run_b
    b .Lokv1_sigregs_run_b
.Lbadv2_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #34
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q2, .Lv2_sigregs_run_b
    b .Lokv2_sigregs_run_b
.Lbadv3_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #35
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q3, .Lv3_sigregs_run_b
    b .Lokv3_sigregs_run_b
.Lbadv4_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #36
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q4, .Lv4_sigregs_run_b
    b .Lokv4_sigregs_run_b
.Lbadv5_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #37
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q5, .Lv5_sigregs_run_b
    b .Lokv5_sigregs_run_b
.Lbadv6_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #38
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q6, .Lv6_sigregs_run_b
    b .Lokv6_sigregs_run_b
.Lbadv7_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #39
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q7, .Lv7_sigregs_run_b
    b .Lokv7_sigregs_run_b
.Lbadv8_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #40
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q8, .Lv8_sigregs_run_b
    b .Lokv8_sigregs_run_b
.Lbadv9_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #41
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q9, .Lv9_sigregs_run_b
    b .Lokv9_sigregs_run_b
.Lbadv10_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #42
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q10, .Lv10_sigregs_run_b
    b .Lokv10_sigregs_run_b
.Lbadv11_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #43
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q11, .Lv11_sigregs_run_b
    b .Lokv11_sigregs_run_b
.Lbadv12_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #44
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q12, .Lv12_sigregs_run_b
    b .Lokv12_sigregs_run_b
.Lbadv13_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #45
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q13, .Lv13_sigregs_run_b
    b .Lokv13_sigregs_run_b
.Lbadv14_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #46
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q14, .Lv14_sigregs_run_b
    b .Lokv14_sigregs_run_b
.Lbadv15_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #47
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q15, .Lv15_sigregs_run_b
    b .Lokv15_sigregs_run_b
.Lbadv16_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #48
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q16, .Lv16_sigregs_run_b
    b .Lokv16_sigregs_run_b
.Lbadv17_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #49
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q17, .Lv17_sigregs_run_b
    b .Lokv17_sigregs_run_b
.Lbadv18_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #50
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q18, .Lv18_sigregs_run_b
    b .Lokv18_sigregs_run_b
.Lbadv19_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #51
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q19, .Lv19_sigregs_run_b
    b .Lokv19_sigregs_run_b
.Lbadv20_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #52
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q20, .Lv20_sigregs_run_b
    b .Lokv20_sigregs_run_b
.Lbadv21_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #53
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q21, .Lv21_sigregs_run_b
    b .Lokv21_sigregs_run_b
.Lbadv22_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #54
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q22, .Lv22_sigregs_run_b
    b .Lokv22_sigregs_run_b
.Lbadv23_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #55
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q23, .Lv23_sigregs_run_b
    b .Lokv23_sigregs_run_b
.Lbadv24_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #56
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q24, .Lv24_sigregs_run_b
    b .Lokv24_sigregs_run_b
.Lbadv25_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #57
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q25, .Lv25_sigregs_run_b
    b .Lokv25_sigregs_run_b
.Lbadv26_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #58
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q26, .Lv26_sigregs_run_b
    b .Lokv26_sigregs_run_b
.Lbadv27_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #59
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q27, .Lv27_sigregs_run_b
    b .Lokv27_sigregs_run_b
.Lbadv30_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #62
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q30, .Lv30_sigregs_run_b
    b .Lokv30_sigregs_run_b
.Lbadv31_sigregs_run_b:
    stp x0, x1, [sp, #-16]!
    adrp x0, sigregs_bad
    add x0, x0, :lo12:sigregs_bad
    ldr x1, [x0]
    mov x1, x1
    stp x2, x3, [sp, #-16]!
    mov x2, #1
    lsl x2, x2, #63
    orr x1, x1, x2
    ldp x2, x3, [sp], #16
    str x1, [x0]
    adrp x0, sigregs_nbad
    add x0, x0, :lo12:sigregs_nbad
    ldr x1, [x0]
    add x1, x1, #1
    str x1, [x0]
    ldp x0, x1, [sp], #16
    ldr q31, .Lv31_sigregs_run_b
    b .Lokv31_sigregs_run_b
.balign 16
.Lv0_sigregs_run_b:
    .quad 10504851733148667724, 8245689269081739201
.Lv1_sigregs_run_b:
    .quad 14536745877725652448, 14018249006313257139
.Lv2_sigregs_run_b:
    .quad 6146651012361080074, 15040053225167654957
.Lv3_sigregs_run_b:
    .quad 9773702205951951588, 10736284009945707924
.Lv4_sigregs_run_b:
    .quad 12261696938910494156, 10019400014202464008
.Lv5_sigregs_run_b:
    .quad 8411078300203100415, 12415379566657393210
.Lv6_sigregs_run_b:
    .quad 17978661150957241308, 11596587189416364463
.Lv7_sigregs_run_b:
    .quad 14592738014993703393, 8543376628483790013
.Lv8_sigregs_run_b:
    .quad 11926746856389307668, 16562469221367394687
.Lv9_sigregs_run_b:
    .quad 9998788810513939282, 434023991762876223
.Lv10_sigregs_run_b:
    .quad 3569445173951663750, 471454445538361281
.Lv11_sigregs_run_b:
    .quad 7078004057018745895, 7946731544886155434
.Lv12_sigregs_run_b:
    .quad 4756810481894147236, 6101339626345012361
.Lv13_sigregs_run_b:
    .quad 8104297141586461815, 17692840873879805519
.Lv14_sigregs_run_b:
    .quad 6988062401285143764, 17272046443783334435
.Lv15_sigregs_run_b:
    .quad 4958187007797911805, 16565933954182181485
.Lv16_sigregs_run_b:
    .quad 10404102662621037586, 937825532239018566
.Lv17_sigregs_run_b:
    .quad 12190526350545856959, 8064312507651735278
.Lv18_sigregs_run_b:
    .quad 4232829939627881746, 6289963864773070162
.Lv19_sigregs_run_b:
    .quad 17461747121812079144, 13482600294423762708
.Lv20_sigregs_run_b:
    .quad 11234264876820248372, 11560161003998614421
.Lv21_sigregs_run_b:
    .quad 12970337821921972076, 10683285551334649414
.Lv22_sigregs_run_b:
    .quad 14039521722736525154, 13133097601462538459
.Lv23_sigregs_run_b:
    .quad 1168046038866438726, 910391988884711540
.Lv24_sigregs_run_b:
    .quad 1838720332792935092, 8108088320871941841
.Lv25_sigregs_run_b:
    .quad 7856179225287117309, 4751355603055834466
.Lv26_sigregs_run_b:
    .quad 1553254320158396014, 186369487619499608
.Lv27_sigregs_run_b:
    .quad 3053140707404643177, 5377230310517192412
.Lv28_sigregs_run_b:
    .quad 8788279561893470171, 9145653583236083409
.Lv29_sigregs_run_b:
    .quad 5224039108515341819, 6400425465926540267
.Lv30_sigregs_run_b:
    .quad 5934215233911835240, 4841287012115770999
.Lv31_sigregs_run_b:
    .quad 14996907524591770526, 834639784291587997
.Lg0_sigregs_run_b:
    .quad 4607798979770365872
.Lg1_sigregs_run_b:
    .quad 4607615857419824331
.Lg2_sigregs_run_b:
    .quad 4608526265215839561
.Lg3_sigregs_run_b:
    .quad 4608560104472744626
.Lg4_sigregs_run_b:
    .quad 4610172913328845158
.Lg5_sigregs_run_b:
    .quad 4608958230963709222
.Lg6_sigregs_run_b:
    .quad 4609411870307552143
.Lg7_sigregs_run_b:
    .quad 4610499522112317190
.Lg8_sigregs_run_b:
    .quad 4610758233156074098
.Lg9_sigregs_run_b:
    .quad 4607496398397879033
.Lg10_sigregs_run_b:
    .quad 4610544510433963780
.Lg11_sigregs_run_b:
    .quad 4610585745384924424
.Lg12_sigregs_run_b:
    .quad 4610053608929449646
.Lg13_sigregs_run_b:
    .quad 4610135514219339105
.Lg14_sigregs_run_b:
    .quad 4611264804919349348
.Lg15_sigregs_run_b:
    .quad 4609377660171042033
.Lg16_sigregs_run_b:
    .quad 4609394477211895712
.Lg17_sigregs_run_b:
    .quad 4611236254804858275
.Lg18_sigregs_run_b:
    .quad 4608371178728753487
.Lg19_sigregs_run_b:
    .quad 4611555024156152323
.Lg20_sigregs_run_b:
    .quad 4608622229204093046
.Lg21_sigregs_run_b:
    .quad 4607934448662043529
.Lg22_sigregs_run_b:
    .quad 4607748344475590713
.Lg23_sigregs_run_b:
    .quad 4610932151799103353
.Lg24_sigregs_run_b:
    .quad 4610401116725506312
.Lg25_sigregs_run_b:
    .quad 4608738164137716331
.Lg26_sigregs_run_b:
    .quad 4610205544108003916
.Lg27_sigregs_run_b:
    .quad 4608190781299753512
.Lg28_sigregs_run_b:
    .quad 4609017024735653793
.Lg29_sigregs_run_b:
    .quad 4611514249527911202
.Lg30_sigregs_run_b:
    .quad 4608902740787177624
.data
.balign 8
.global sigregs_bad
sigregs_bad: .quad 0
.global sigregs_nbad
sigregs_nbad: .quad 0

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
            "movn x0, #0",
            "movn x1, #1",
            "movn x2, #2",
            "movn x3, #3",
            "movn x4, #4",
            "movn x5, #5",
            "movn x6, #6",
            "movn x7, #7",
            "movn x8, #8",
            "movn x9, #9",
            "movn x10, #10",
            "movn x11, #11",
            "movn x12, #12",
            "movn x13, #13",
            "movn x14, #14",
            "movn x15, #15",
            "movn x16, #16",
            "movn x17, #17",
            "movi v0.16b, #0xa0",
            "movi v1.16b, #0xa1",
            "movi v2.16b, #0xa2",
            "movi v3.16b, #0xa3",
            "movi v4.16b, #0xa4",
            "movi v5.16b, #0xa5",
            "movi v6.16b, #0xa6",
            "movi v7.16b, #0xa7",
            "movi v8.16b, #0xa8",
            "movi v9.16b, #0xa9",
            "movi v10.16b, #0xaa",
            "movi v11.16b, #0xab",
            "movi v12.16b, #0xac",
            "movi v13.16b, #0xad",
            "movi v14.16b, #0xae",
            "movi v15.16b, #0xaf",
            "movi v16.16b, #0xa0",
            "movi v17.16b, #0xa1",
            "movi v18.16b, #0xa2",
            "movi v19.16b, #0xa3",
            "movi v20.16b, #0xa4",
            "movi v21.16b, #0xa5",
            "movi v22.16b, #0xa6",
            "movi v23.16b, #0xa7",
            "movi v24.16b, #0xa8",
            "movi v25.16b, #0xa9",
            "movi v26.16b, #0xaa",
            "movi v27.16b, #0xab",
            "movi v28.16b, #0xac",
            "movi v29.16b, #0xad",
            "movi v30.16b, #0xae",
            "movi v31.16b, #0xaf",
            out("x0") _, out("x1") _, out("x2") _, out("x3") _, out("x4") _, out("x5") _, out("x6") _, out("x7") _, out("x8") _, out("x9") _, out("x10") _, out("x11") _, out("x12") _, out("x13") _, out("x14") _, out("x15") _, out("x16") _, out("x17") _,
            out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _, out("v5") _, out("v6") _, out("v7") _, out("v8") _, out("v9") _, out("v10") _, out("v11") _, out("v12") _, out("v13") _, out("v14") _, out("v15") _, out("v16") _, out("v17") _, out("v18") _, out("v19") _, out("v20") _, out("v21") _, out("v22") _, out("v23") _, out("v24") _, out("v25") _, out("v26") _, out("v27") _, out("v28") _, out("v29") _, out("v30") _, out("v31") _,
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
