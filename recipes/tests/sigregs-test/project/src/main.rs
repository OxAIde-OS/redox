//! Register preservation across asynchronous signals (old-tracker#10).
//!
//! A tight assembly loop keeps known patterns in every general purpose register (phase A),
//! xmm0-15 + MXCSR (phase B) and the upper halves of ymm0-15 (phase C, AVX only) and checks them
//! on every iteration, while SIGALRM (setitimer), SIGUSR1 (a helper thread, cross-thread) and
//! SIGCHLD (the helper forks children that exit at once) interrupt it mid-loop. The signal
//! handler deliberately clobbers every caller-saved register, xmm0-15 and MXCSR, so a trampoline
//! that does not save/restore properly (the aarch64 x1/x2 swap of #7 was this class) is caught.
//!
//! usage: sigregs-test [seconds=10] [alarm_interval_us=300] [usr1_interval_us=700 (0: no helper)] [fork_every=8 (0: none)]
//! A quiet run (`sigregs-test 20 100000 0 0`) measures the delivery latency without flooding the process manager.
use std::arch::{asm, global_asm};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

global_asm!(r#"
.data
.balign 32
sr_exp_gpr:
    .quad 1239145715825564926
    .quad 2378295627156680653
    .quad 3535455813765758684
    .quad 4712736788357024171
    .quad 5869896974966102202
    .quad 7009046886297217929
    .quad 8166207072906295960
    .quad 9343788278310192487
    .quad 10500948464919270518
    .quad 11640098376250386245
    .quad 12797258562859464276
    .quad 13974539537450729763
    .quad 15131699724059807794
    .quad 16270849635390923521
    .quad 17428009822000001552
.balign 32
sr_exp_xmm:
    .quad 14954747701995071307, 11274216527810697383
    .quad 16111907888604149338, 12557481627217669046
    .quad 12389272468616315177, 13570526625750891141
    .quad 13546432655225393208, 4804159853920732564
    .quad 9785666171977409287, 6105435228605666403
    .quad 10942826358586487318, 7388700328012638066
    .quad 8805193089807998181, 8401745326545860161
    .quad 5188541794635870196, 211539076206494032
    .quad 6778047545472515779, 936353698588004415
    .quad 2911296937408825810, 4525461807208669966
    .quad 4212572312093759649, 3232663796528198173
    .quad 595921016921631664, 14065397454576737516
    .quad 456044510848006815, 17798620751273259003
    .quad 17918641968823616878, 16649937928668643018
    .quad 16914074334294856829, 10621459499467114969
    .quad 15603266048336422732, 9472776676862498984
.balign 32
sr_exp_ymmhi:
    .quad 15194224406824235523, 4290223784381736831
    .quad 4409679853494394130, 3141540961777120846
    .quad 937143746398121953, 6912895321733792093
    .quad 2094303933007199984, 5764212499129176108
    .quad 8459731678329276895, 8920975043522274107
    .quad 7311048855724660910, 7772292220917658122
    .quad 6144355757842082749, 9669884218263133465
    .quad 4995672935237466764, 12970761950732087272
    .quad 13667243920585868699, 12254424692355038967
    .quad 12518561097981252714, 15881663864235854278
    .quad 11351868000098674553, 14877096229707094229
    .quad 10203185177494058568, 18177973962176048036
    .quad 17721534427422982487, 16885175951495576243
    .quad 16572851604818366502, 1489510528176047490
    .quad 15406158506935788341, 484942893647287441
    .quad 14257475684331172356, 3785820626116241248
.balign 32
sr_tmp: .space 64
sr_mxcsr_val: .long 0x7f80
sr_mxcsr_def: .long 0x1f80
.balign 8
sr_n: .quad 0
sr_cnt: .quad 0
.globl sigregs_bad
sigregs_bad: .quad 0
.globl sigregs_nbad
sigregs_nbad: .quad 0

.text
.globl sigregs_run
sigregs_run:
    push rbx
    push rbp
    push r12
    push r13
    push r14
    push r15
    mov [rip+sr_n], rdi
    mov [rip+sr_cnt], rdi
    // phase A: all general purpose registers
    mov rax, [rip+sr_exp_gpr+0]
    mov rbx, [rip+sr_exp_gpr+8]
    mov rcx, [rip+sr_exp_gpr+16]
    mov rdx, [rip+sr_exp_gpr+24]
    mov rsi, [rip+sr_exp_gpr+32]
    mov rdi, [rip+sr_exp_gpr+40]
    mov rbp, [rip+sr_exp_gpr+48]
    mov r8, [rip+sr_exp_gpr+56]
    mov r9, [rip+sr_exp_gpr+64]
    mov r10, [rip+sr_exp_gpr+72]
    mov r11, [rip+sr_exp_gpr+80]
    mov r12, [rip+sr_exp_gpr+88]
    mov r13, [rip+sr_exp_gpr+96]
    mov r14, [rip+sr_exp_gpr+104]
    mov r15, [rip+sr_exp_gpr+112]
.LA_loop:
    cmp rax, [rip+sr_exp_gpr+0]
    jne .LA_bad0
    cmp rbx, [rip+sr_exp_gpr+8]
    jne .LA_bad1
    cmp rcx, [rip+sr_exp_gpr+16]
    jne .LA_bad2
    cmp rdx, [rip+sr_exp_gpr+24]
    jne .LA_bad3
    cmp rsi, [rip+sr_exp_gpr+32]
    jne .LA_bad4
    cmp rdi, [rip+sr_exp_gpr+40]
    jne .LA_bad5
    cmp rbp, [rip+sr_exp_gpr+48]
    jne .LA_bad6
    cmp r8, [rip+sr_exp_gpr+56]
    jne .LA_bad7
    cmp r9, [rip+sr_exp_gpr+64]
    jne .LA_bad8
    cmp r10, [rip+sr_exp_gpr+72]
    jne .LA_bad9
    cmp r11, [rip+sr_exp_gpr+80]
    jne .LA_bad10
    cmp r12, [rip+sr_exp_gpr+88]
    jne .LA_bad11
    cmp r13, [rip+sr_exp_gpr+96]
    jne .LA_bad12
    cmp r14, [rip+sr_exp_gpr+104]
    jne .LA_bad13
    cmp r15, [rip+sr_exp_gpr+112]
    jne .LA_bad14
.LA_next:
    dec qword ptr [rip+sr_cnt]
    jnz .LA_loop
    jmp .LA_done
.LA_bad0:
    bts qword ptr [rip+sigregs_bad], 0
    inc qword ptr [rip+sigregs_nbad]
    mov rax, [rip+sr_exp_gpr+0]
    jmp .LA_next
.LA_bad1:
    bts qword ptr [rip+sigregs_bad], 1
    inc qword ptr [rip+sigregs_nbad]
    mov rbx, [rip+sr_exp_gpr+8]
    jmp .LA_next
.LA_bad2:
    bts qword ptr [rip+sigregs_bad], 2
    inc qword ptr [rip+sigregs_nbad]
    mov rcx, [rip+sr_exp_gpr+16]
    jmp .LA_next
.LA_bad3:
    bts qword ptr [rip+sigregs_bad], 3
    inc qword ptr [rip+sigregs_nbad]
    mov rdx, [rip+sr_exp_gpr+24]
    jmp .LA_next
.LA_bad4:
    bts qword ptr [rip+sigregs_bad], 4
    inc qword ptr [rip+sigregs_nbad]
    mov rsi, [rip+sr_exp_gpr+32]
    jmp .LA_next
.LA_bad5:
    bts qword ptr [rip+sigregs_bad], 5
    inc qword ptr [rip+sigregs_nbad]
    mov rdi, [rip+sr_exp_gpr+40]
    jmp .LA_next
.LA_bad6:
    bts qword ptr [rip+sigregs_bad], 6
    inc qword ptr [rip+sigregs_nbad]
    mov rbp, [rip+sr_exp_gpr+48]
    jmp .LA_next
.LA_bad7:
    bts qword ptr [rip+sigregs_bad], 7
    inc qword ptr [rip+sigregs_nbad]
    mov r8, [rip+sr_exp_gpr+56]
    jmp .LA_next
.LA_bad8:
    bts qword ptr [rip+sigregs_bad], 8
    inc qword ptr [rip+sigregs_nbad]
    mov r9, [rip+sr_exp_gpr+64]
    jmp .LA_next
.LA_bad9:
    bts qword ptr [rip+sigregs_bad], 9
    inc qword ptr [rip+sigregs_nbad]
    mov r10, [rip+sr_exp_gpr+72]
    jmp .LA_next
.LA_bad10:
    bts qword ptr [rip+sigregs_bad], 10
    inc qword ptr [rip+sigregs_nbad]
    mov r11, [rip+sr_exp_gpr+80]
    jmp .LA_next
.LA_bad11:
    bts qword ptr [rip+sigregs_bad], 11
    inc qword ptr [rip+sigregs_nbad]
    mov r12, [rip+sr_exp_gpr+88]
    jmp .LA_next
.LA_bad12:
    bts qword ptr [rip+sigregs_bad], 12
    inc qword ptr [rip+sigregs_nbad]
    mov r13, [rip+sr_exp_gpr+96]
    jmp .LA_next
.LA_bad13:
    bts qword ptr [rip+sigregs_bad], 13
    inc qword ptr [rip+sigregs_nbad]
    mov r14, [rip+sr_exp_gpr+104]
    jmp .LA_next
.LA_bad14:
    bts qword ptr [rip+sigregs_bad], 14
    inc qword ptr [rip+sigregs_nbad]
    mov r15, [rip+sr_exp_gpr+112]
    jmp .LA_next
.LA_done:
    // phase B: xmm0-15 and MXCSR (checked by spilling to memory; r15 is the scratch)
    mov rax, [rip+sr_n]
    mov [rip+sr_cnt], rax
    movdqu xmm0, [rip+sr_exp_xmm+0]
    movdqu xmm1, [rip+sr_exp_xmm+16]
    movdqu xmm2, [rip+sr_exp_xmm+32]
    movdqu xmm3, [rip+sr_exp_xmm+48]
    movdqu xmm4, [rip+sr_exp_xmm+64]
    movdqu xmm5, [rip+sr_exp_xmm+80]
    movdqu xmm6, [rip+sr_exp_xmm+96]
    movdqu xmm7, [rip+sr_exp_xmm+112]
    movdqu xmm8, [rip+sr_exp_xmm+128]
    movdqu xmm9, [rip+sr_exp_xmm+144]
    movdqu xmm10, [rip+sr_exp_xmm+160]
    movdqu xmm11, [rip+sr_exp_xmm+176]
    movdqu xmm12, [rip+sr_exp_xmm+192]
    movdqu xmm13, [rip+sr_exp_xmm+208]
    movdqu xmm14, [rip+sr_exp_xmm+224]
    movdqu xmm15, [rip+sr_exp_xmm+240]
    ldmxcsr [rip+sr_mxcsr_val]
.LB_loop:
    movdqu [rip+sr_tmp], xmm0
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+0]
    jne .LB_bad0
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+8]
    jne .LB_bad0
    movdqu [rip+sr_tmp], xmm1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+16]
    jne .LB_bad1
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+24]
    jne .LB_bad1
    movdqu [rip+sr_tmp], xmm2
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+32]
    jne .LB_bad2
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+40]
    jne .LB_bad2
    movdqu [rip+sr_tmp], xmm3
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+48]
    jne .LB_bad3
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+56]
    jne .LB_bad3
    movdqu [rip+sr_tmp], xmm4
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+64]
    jne .LB_bad4
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+72]
    jne .LB_bad4
    movdqu [rip+sr_tmp], xmm5
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+80]
    jne .LB_bad5
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+88]
    jne .LB_bad5
    movdqu [rip+sr_tmp], xmm6
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+96]
    jne .LB_bad6
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+104]
    jne .LB_bad6
    movdqu [rip+sr_tmp], xmm7
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+112]
    jne .LB_bad7
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+120]
    jne .LB_bad7
    movdqu [rip+sr_tmp], xmm8
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+128]
    jne .LB_bad8
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+136]
    jne .LB_bad8
    movdqu [rip+sr_tmp], xmm9
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+144]
    jne .LB_bad9
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+152]
    jne .LB_bad9
    movdqu [rip+sr_tmp], xmm10
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+160]
    jne .LB_bad10
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+168]
    jne .LB_bad10
    movdqu [rip+sr_tmp], xmm11
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+176]
    jne .LB_bad11
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+184]
    jne .LB_bad11
    movdqu [rip+sr_tmp], xmm12
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+192]
    jne .LB_bad12
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+200]
    jne .LB_bad12
    movdqu [rip+sr_tmp], xmm13
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+208]
    jne .LB_bad13
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+216]
    jne .LB_bad13
    movdqu [rip+sr_tmp], xmm14
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+224]
    jne .LB_bad14
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+232]
    jne .LB_bad14
    movdqu [rip+sr_tmp], xmm15
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_xmm+240]
    jne .LB_bad15
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_xmm+248]
    jne .LB_bad15
    stmxcsr [rip+sr_tmp]
    mov r15d, [rip+sr_tmp]
    cmp r15d, [rip+sr_mxcsr_val]
    jne .LB_badmx
.LB_next:
    dec qword ptr [rip+sr_cnt]
    jnz .LB_loop
    jmp .LB_done
.LB_bad0:
    bts qword ptr [rip+sigregs_bad], 16
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm0, [rip+sr_exp_xmm+0]
    jmp .LB_next
.LB_bad1:
    bts qword ptr [rip+sigregs_bad], 17
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm1, [rip+sr_exp_xmm+16]
    jmp .LB_next
.LB_bad2:
    bts qword ptr [rip+sigregs_bad], 18
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm2, [rip+sr_exp_xmm+32]
    jmp .LB_next
.LB_bad3:
    bts qword ptr [rip+sigregs_bad], 19
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm3, [rip+sr_exp_xmm+48]
    jmp .LB_next
.LB_bad4:
    bts qword ptr [rip+sigregs_bad], 20
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm4, [rip+sr_exp_xmm+64]
    jmp .LB_next
.LB_bad5:
    bts qword ptr [rip+sigregs_bad], 21
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm5, [rip+sr_exp_xmm+80]
    jmp .LB_next
.LB_bad6:
    bts qword ptr [rip+sigregs_bad], 22
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm6, [rip+sr_exp_xmm+96]
    jmp .LB_next
.LB_bad7:
    bts qword ptr [rip+sigregs_bad], 23
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm7, [rip+sr_exp_xmm+112]
    jmp .LB_next
.LB_bad8:
    bts qword ptr [rip+sigregs_bad], 24
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm8, [rip+sr_exp_xmm+128]
    jmp .LB_next
.LB_bad9:
    bts qword ptr [rip+sigregs_bad], 25
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm9, [rip+sr_exp_xmm+144]
    jmp .LB_next
.LB_bad10:
    bts qword ptr [rip+sigregs_bad], 26
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm10, [rip+sr_exp_xmm+160]
    jmp .LB_next
.LB_bad11:
    bts qword ptr [rip+sigregs_bad], 27
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm11, [rip+sr_exp_xmm+176]
    jmp .LB_next
.LB_bad12:
    bts qword ptr [rip+sigregs_bad], 28
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm12, [rip+sr_exp_xmm+192]
    jmp .LB_next
.LB_bad13:
    bts qword ptr [rip+sigregs_bad], 29
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm13, [rip+sr_exp_xmm+208]
    jmp .LB_next
.LB_bad14:
    bts qword ptr [rip+sigregs_bad], 30
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm14, [rip+sr_exp_xmm+224]
    jmp .LB_next
.LB_bad15:
    bts qword ptr [rip+sigregs_bad], 31
    inc qword ptr [rip+sigregs_nbad]
    movdqu xmm15, [rip+sr_exp_xmm+240]
    jmp .LB_next
.LB_badmx:
    bts qword ptr [rip+sigregs_bad], 32
    inc qword ptr [rip+sigregs_nbad]
    ldmxcsr [rip+sr_mxcsr_val]
    jmp .LB_next
.LB_done:
    ldmxcsr [rip+sr_mxcsr_def]
    // phase C (only entered with AVX, rsi != 0): upper halves of ymm0-15
    test rsi, rsi
    jz .LC_done
    mov rax, [rip+sr_n]
    mov [rip+sr_cnt], rax
    vinsertf128 ymm0, ymm0, [rip+sr_exp_ymmhi+0], 1
    vinsertf128 ymm1, ymm1, [rip+sr_exp_ymmhi+16], 1
    vinsertf128 ymm2, ymm2, [rip+sr_exp_ymmhi+32], 1
    vinsertf128 ymm3, ymm3, [rip+sr_exp_ymmhi+48], 1
    vinsertf128 ymm4, ymm4, [rip+sr_exp_ymmhi+64], 1
    vinsertf128 ymm5, ymm5, [rip+sr_exp_ymmhi+80], 1
    vinsertf128 ymm6, ymm6, [rip+sr_exp_ymmhi+96], 1
    vinsertf128 ymm7, ymm7, [rip+sr_exp_ymmhi+112], 1
    vinsertf128 ymm8, ymm8, [rip+sr_exp_ymmhi+128], 1
    vinsertf128 ymm9, ymm9, [rip+sr_exp_ymmhi+144], 1
    vinsertf128 ymm10, ymm10, [rip+sr_exp_ymmhi+160], 1
    vinsertf128 ymm11, ymm11, [rip+sr_exp_ymmhi+176], 1
    vinsertf128 ymm12, ymm12, [rip+sr_exp_ymmhi+192], 1
    vinsertf128 ymm13, ymm13, [rip+sr_exp_ymmhi+208], 1
    vinsertf128 ymm14, ymm14, [rip+sr_exp_ymmhi+224], 1
    vinsertf128 ymm15, ymm15, [rip+sr_exp_ymmhi+240], 1
.LC_loop:
    vextractf128 [rip+sr_tmp], ymm0, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+0]
    jne .LC_bad0
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+8]
    jne .LC_bad0
    vextractf128 [rip+sr_tmp], ymm1, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+16]
    jne .LC_bad1
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+24]
    jne .LC_bad1
    vextractf128 [rip+sr_tmp], ymm2, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+32]
    jne .LC_bad2
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+40]
    jne .LC_bad2
    vextractf128 [rip+sr_tmp], ymm3, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+48]
    jne .LC_bad3
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+56]
    jne .LC_bad3
    vextractf128 [rip+sr_tmp], ymm4, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+64]
    jne .LC_bad4
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+72]
    jne .LC_bad4
    vextractf128 [rip+sr_tmp], ymm5, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+80]
    jne .LC_bad5
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+88]
    jne .LC_bad5
    vextractf128 [rip+sr_tmp], ymm6, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+96]
    jne .LC_bad6
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+104]
    jne .LC_bad6
    vextractf128 [rip+sr_tmp], ymm7, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+112]
    jne .LC_bad7
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+120]
    jne .LC_bad7
    vextractf128 [rip+sr_tmp], ymm8, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+128]
    jne .LC_bad8
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+136]
    jne .LC_bad8
    vextractf128 [rip+sr_tmp], ymm9, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+144]
    jne .LC_bad9
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+152]
    jne .LC_bad9
    vextractf128 [rip+sr_tmp], ymm10, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+160]
    jne .LC_bad10
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+168]
    jne .LC_bad10
    vextractf128 [rip+sr_tmp], ymm11, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+176]
    jne .LC_bad11
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+184]
    jne .LC_bad11
    vextractf128 [rip+sr_tmp], ymm12, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+192]
    jne .LC_bad12
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+200]
    jne .LC_bad12
    vextractf128 [rip+sr_tmp], ymm13, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+208]
    jne .LC_bad13
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+216]
    jne .LC_bad13
    vextractf128 [rip+sr_tmp], ymm14, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+224]
    jne .LC_bad14
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+232]
    jne .LC_bad14
    vextractf128 [rip+sr_tmp], ymm15, 1
    mov r15, [rip+sr_tmp]
    cmp r15, [rip+sr_exp_ymmhi+240]
    jne .LC_bad15
    mov r15, [rip+sr_tmp+8]
    cmp r15, [rip+sr_exp_ymmhi+248]
    jne .LC_bad15
.LC_next:
    dec qword ptr [rip+sr_cnt]
    jnz .LC_loop
    jmp .LC_end
.LC_bad0:
    bts qword ptr [rip+sigregs_bad], 40
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm0, ymm0, [rip+sr_exp_ymmhi+0], 1
    jmp .LC_next
.LC_bad1:
    bts qword ptr [rip+sigregs_bad], 41
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm1, ymm1, [rip+sr_exp_ymmhi+16], 1
    jmp .LC_next
.LC_bad2:
    bts qword ptr [rip+sigregs_bad], 42
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm2, ymm2, [rip+sr_exp_ymmhi+32], 1
    jmp .LC_next
.LC_bad3:
    bts qword ptr [rip+sigregs_bad], 43
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm3, ymm3, [rip+sr_exp_ymmhi+48], 1
    jmp .LC_next
.LC_bad4:
    bts qword ptr [rip+sigregs_bad], 44
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm4, ymm4, [rip+sr_exp_ymmhi+64], 1
    jmp .LC_next
.LC_bad5:
    bts qword ptr [rip+sigregs_bad], 45
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm5, ymm5, [rip+sr_exp_ymmhi+80], 1
    jmp .LC_next
.LC_bad6:
    bts qword ptr [rip+sigregs_bad], 46
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm6, ymm6, [rip+sr_exp_ymmhi+96], 1
    jmp .LC_next
.LC_bad7:
    bts qword ptr [rip+sigregs_bad], 47
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm7, ymm7, [rip+sr_exp_ymmhi+112], 1
    jmp .LC_next
.LC_bad8:
    bts qword ptr [rip+sigregs_bad], 48
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm8, ymm8, [rip+sr_exp_ymmhi+128], 1
    jmp .LC_next
.LC_bad9:
    bts qword ptr [rip+sigregs_bad], 49
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm9, ymm9, [rip+sr_exp_ymmhi+144], 1
    jmp .LC_next
.LC_bad10:
    bts qword ptr [rip+sigregs_bad], 50
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm10, ymm10, [rip+sr_exp_ymmhi+160], 1
    jmp .LC_next
.LC_bad11:
    bts qword ptr [rip+sigregs_bad], 51
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm11, ymm11, [rip+sr_exp_ymmhi+176], 1
    jmp .LC_next
.LC_bad12:
    bts qword ptr [rip+sigregs_bad], 52
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm12, ymm12, [rip+sr_exp_ymmhi+192], 1
    jmp .LC_next
.LC_bad13:
    bts qword ptr [rip+sigregs_bad], 53
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm13, ymm13, [rip+sr_exp_ymmhi+208], 1
    jmp .LC_next
.LC_bad14:
    bts qword ptr [rip+sigregs_bad], 54
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm14, ymm14, [rip+sr_exp_ymmhi+224], 1
    jmp .LC_next
.LC_bad15:
    bts qword ptr [rip+sigregs_bad], 55
    inc qword ptr [rip+sigregs_nbad]
    vinsertf128 ymm15, ymm15, [rip+sr_exp_ymmhi+240], 1
    jmp .LC_next
.LC_end:
    vzeroupper
.LC_done:
    xor eax, eax
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbp
    pop rbx
    ret
"#);

extern "C" {
    fn sigregs_run(n: u64, avx: u64) -> u64;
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
    // Clobber every caller-saved register, all xmm registers and MXCSR.
    let bad_mxcsr: u32 = 0x3f80; // rounding mode: down
    unsafe {
        asm!(
            "mov rax, -1", "mov rcx, -2", "mov rdx, -3", "mov rsi, -4", "mov rdi, -5",
            "mov r8, -6", "mov r9, -7", "mov r10, -8", "mov r11, -9",
            "pcmpeqd xmm0, xmm0", "pcmpeqd xmm1, xmm1", "pcmpeqd xmm2, xmm2", "pcmpeqd xmm3, xmm3",
            "pcmpeqd xmm4, xmm4", "pcmpeqd xmm5, xmm5", "pcmpeqd xmm6, xmm6", "pcmpeqd xmm7, xmm7",
            "pxor xmm8, xmm8", "pxor xmm9, xmm9", "pxor xmm10, xmm10", "pxor xmm11, xmm11",
            "pxor xmm12, xmm12", "pxor xmm13, xmm13", "pxor xmm14, xmm14", "pxor xmm15, xmm15",
            "ldmxcsr [{m}]",
            m = in(reg) &bad_mxcsr,
            out("rax") _, out("rcx") _, out("rdx") _, out("rsi") _, out("rdi") _,
            out("r8") _, out("r9") _, out("r10") _, out("r11") _,
            out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _, out("xmm4") _, out("xmm5") _,
            out("xmm6") _, out("xmm7") _, out("xmm8") _, out("xmm9") _, out("xmm10") _, out("xmm11") _,
            out("xmm12") _, out("xmm13") _, out("xmm14") _, out("xmm15") _,
        );
        // restore sane MXCSR for the rest of the handler's caller path (the trampoline must
        // restore the interrupted code's value, not ours)
        let def: u32 = 0x1f80;
        asm!("ldmxcsr [{m}]", m = in(reg) &def);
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
    // usr1_us: SIGUSR1 interval of the second helper (0 = no SIGUSR1/SIGCHLD helper at all);
    // fork_every: fork a child (SIGCHLD) every N helper iterations (0 = never).
    let usr1_us: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(700);
    let fork_every: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(8);
    let avx = std::arch::is_x86_feature_detected!("avx");
    println!("sigregs-test: {secs} s, SIGALRM (thread) every {alarm_us} us, helper thread SIGUSR1 + SIGCHLD, AVX {avx}");

    install(libc::SIGALRM);
    install(libc::SIGUSR1);
    install(libc::SIGCHLD);

    let main_thread = unsafe { libc::pthread_self() };
    let main_thread = main_thread as usize;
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

    // setitimer is not implemented in relibc on Redox: a second helper thread raises SIGALRM
    // at the main thread instead (still asynchronous, mid-loop, cross-thread).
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
        unsafe { sigregs_run(100_000, avx as u64) };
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
        "sigregs-test: {} rounds, {} signals (ALRM {} USR1 {} CHLD {}), mismatches {} (mask {:#x}: bits 0-14 gpr rax,rbx,rcx,rdx,rsi,rdi,rbp,r8-r15; 16-31 xmm0-15; 32 mxcsr; 40-55 ymm0-15 upper)",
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
