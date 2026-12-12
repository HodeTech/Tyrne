/* ADR-0052. Dedicated post-admission VBAR. Each supported entry
 * masks all classes architecturally. Failure never uses the active stack.
 * Audit: UNSAFE-2026-0041, UNSAFE-2026-0042 and UNSAFE-2026-0044.
 */
.section .text.vectors, "ax"
.balign 2048
.global tyrne_run_vectors
tyrne_run_vectors:
    b tyrne_run_fault   // +0x000
    .balign 128
    b tyrne_run_fault   // +0x080
    .balign 128
    b tyrne_run_fault   // +0x100
    .balign 128
    b tyrne_run_fault   // +0x180
    .balign 128
    b tyrne_run_fault   // +0x200
    .balign 128
    b tyrne_irq_save   // +0x280
    .balign 128
    b tyrne_run_fault   // +0x300
    .balign 128
    b tyrne_run_fault   // +0x380
    .balign 128
    .if {preempt}
    b tyrne_svc_save    // +0x400
    .else
    b tyrne_run_fault   // +0x400
    .endif
    .balign 128
    b tyrne_irq_save   // +0x480
    .balign 128
    b tyrne_run_fault   // +0x500
    .balign 128
    b tyrne_run_fault   // +0x580
    .balign 128
    b tyrne_run_fault   // +0x600
    .balign 128
    b tyrne_run_fault   // +0x680
    .balign 128
    b tyrne_run_fault   // +0x700
    .balign 128
    b tyrne_run_fault   // +0x780
    .balign 128

.global tyrne_run_fault
tyrne_run_fault:
    mov w4, #2
.global tyrne_run_failure
tyrne_run_failure:
    msr daifset, #0xf
    // C1 verified this physical affinity before installing run vectors.
    // Only this CPU publishes its own terminal diagnostic.
    mrs x2, mpidr_el1
    ubfx x3, x2, #32, #8
    cbnz x3, tyrne_rejected
    and x2, x2, #0xffffff
    cmp x2, #3
    b.hi tyrne_rejected
    adrp x3, TYRNE_CAUSE
    add x3, x3, :lo12:TYRNE_CAUSE
    add x3, x3, x2, lsl #2
    stlr w4, [x3]
    .if {memory}
    // Serialize every failure against application admission, even
    // while the controller is trying to publish release. No retry
    // or stack on the abort side. Audit: UNSAFE-2026-0047.
    adrp x0, TYRNE_HANDOFF
    add x0, x0, :lo12:TYRNE_HANDOFF
    mov w1, #1
    stlr w1, [x0]
    .endif
    adrp x0, TYRNE_FAILED
    add x0, x0, :lo12:TYRNE_FAILED
    mov w1, #1
    stlr w1, [x0]
    // The write may precede masked setup. Wake every post-Ready waiter.
    dsb sy
    sev
    .if {remote}
    // A zero count means setup was never released. Once released, C1
    // has verified all one-hot targets and the high Device mapping.
    // One write targets every other admitted interface. No stack,
    // locks or retry. Audit: UNSAFE-2026-0045.
.global tyrne_notify_stop
tyrne_notify_stop:
    msr daifset, #0xf
    adrp x0, TYRNE_SETUP
    add x0, x0, :lo12:TYRNE_SETUP
    ldar w0, [x0]
    cmp w0, #2
    b.lo tyrne_run_stop
    cmp w0, #4
    b.hi tyrne_run_stop
    mrs x2, mpidr_el1
    ubfx x3, x2, #32, #8
    cbnz x3, tyrne_rejected
    and w2, w2, #0xffffff
    cmp w2, w0
    b.hs tyrne_run_stop
    mov w1, #1
    lsl w3, w1, w0
    sub w3, w3, #1
    lsl w1, w1, w2
    bic w1, w3, w1
    lsl w1, w1, #16
    orr w1, w1, #2
    mov x3, #0xffffffff00000000
    movk x3, #0x800, lsl #16
    dsb sy
    str w1, [x3, #0xf00]
    dsb sy
    .endif
.global tyrne_run_stop
tyrne_run_stop:
    msr daifset, #0xf
    mov x1, #2
    msr cntv_ctl_el0, x1
    isb
    .if {preempt}
    // Only a verified, non-migrating C1 slot owner writes this word. Stop
    // remains possible even if a fault interrupted a Rust borrow.
    mrs x2, mpidr_el1
    ubfx x3, x2, #32, #8
    cbnz x3, tyrne_rejected
    and x2, x2, #0xffffff
    cmp x2, #3
    b.hi tyrne_rejected
    adrp x3, TYRNE_STOPPED
    add x3, x3, :lo12:TYRNE_STOPPED
    add x3, x3, x2, lsl #2
    mov w1, #1
    stlr w1, [x3]
    .endif
    b tyrne_rejected

.global tyrne_irq_spin
tyrne_irq_spin:
    add x0, x0, #1
    b tyrne_irq_spin

/* 832 initialized bytes, 16-byte alignment. Offsets mirror Frame.
 * GPR pairs 0..239, LR/SP_EL0 240, ELR/SPSR 256, Q0..Q31
 * 272..783, FPCR/FPSR 784, thread pair 800, privileged ID/zero 816.
 */
.macro save_run handler
    sub sp, sp, #832
    stp x0, x1, [sp, #0]
    stp x2, x3, [sp, #16]
    stp x4, x5, [sp, #32]
    stp x6, x7, [sp, #48]
    stp x8, x9, [sp, #64]
    stp x10, x11, [sp, #80]
    stp x12, x13, [sp, #96]
    stp x14, x15, [sp, #112]
    stp x16, x17, [sp, #128]
    stp x18, x19, [sp, #144]
    stp x20, x21, [sp, #160]
    stp x22, x23, [sp, #176]
    stp x24, x25, [sp, #192]
    stp x26, x27, [sp, #208]
    stp x28, x29, [sp, #224]
    mrs x0, sp_el0
    stp x30, x0, [sp, #240]
    mrs x0, elr_el1
    mrs x1, spsr_el1
    stp x0, x1, [sp, #256]
    stp q0, q1, [sp, #272]
    stp q2, q3, [sp, #304]
    stp q4, q5, [sp, #336]
    stp q6, q7, [sp, #368]
    stp q8, q9, [sp, #400]
    stp q10, q11, [sp, #432]
    stp q12, q13, [sp, #464]
    stp q14, q15, [sp, #496]
    stp q16, q17, [sp, #528]
    stp q18, q19, [sp, #560]
    stp q20, q21, [sp, #592]
    stp q22, q23, [sp, #624]
    stp q24, q25, [sp, #656]
    stp q26, q27, [sp, #688]
    stp q28, q29, [sp, #720]
    stp q30, q31, [sp, #752]
    add x2, sp, #784
    mrs x0, fpcr
    mrs x1, fpsr
    stp x0, x1, [x2]
    mrs x0, tpidr_el0
    mrs x1, tpidrro_el0
    stp x0, x1, [x2, #16]
    mrs x0, tpidr_el1
    stp x0, xzr, [x2, #32]
    msr fpcr, xzr
    msr fpsr, xzr
    clrex
    mov x0, sp
    bl \handler
.endm

.if {preempt}
.global tyrne_svc_save
tyrne_svc_save:
    save_run tyrne_svc_entry
    b tyrne_run_restore

// SP is the private top. Poll only while masked. A pending enabled
// interrupt wakes WFI before delivery at the stackless boundary.
.global tyrne_run_idle
tyrne_run_idle:
    sub sp, sp, #832
    bl tyrne_idle_check
    cbnz x0, tyrne_run_restore
    add sp, sp, #832
    dsb sy
    wfi
    msr daifclr, #2
.global tyrne_idle_delivery
tyrne_idle_delivery:
    isb
    msr daifset, #2
    isb
    b tyrne_run_idle
.endif

.global tyrne_irq_save
tyrne_irq_save:
    save_run tyrne_timer_entry

.global tyrne_run_restore
tyrne_run_restore:
    add x2, sp, #784
    ldp x0, x1, [x2, #16]
    msr tpidr_el0, x0
    msr tpidrro_el0, x1
    ldp x0, x1, [x2]
    msr fpcr, x0
    msr fpsr, x1
    ldp q0, q1, [sp, #272]
    ldp q2, q3, [sp, #304]
    ldp q4, q5, [sp, #336]
    ldp q6, q7, [sp, #368]
    ldp q8, q9, [sp, #400]
    ldp q10, q11, [sp, #432]
    ldp q12, q13, [sp, #464]
    ldp q14, q15, [sp, #496]
    ldp q16, q17, [sp, #528]
    ldp q18, q19, [sp, #560]
    ldp q20, q21, [sp, #592]
    ldp q22, q23, [sp, #624]
    ldp q24, q25, [sp, #656]
    ldp q26, q27, [sp, #688]
    ldp q28, q29, [sp, #720]
    ldp q30, q31, [sp, #752]
    ldp x0, x1, [sp, #256]
    msr elr_el1, x0
    msr spsr_el1, x1
    ldp x30, x0, [sp, #240]
    msr sp_el0, x0
    ldp x0, x1, [sp, #0]
    ldp x2, x3, [sp, #16]
    ldp x4, x5, [sp, #32]
    ldp x6, x7, [sp, #48]
    ldp x8, x9, [sp, #64]
    ldp x10, x11, [sp, #80]
    ldp x12, x13, [sp, #96]
    ldp x14, x15, [sp, #112]
    ldp x16, x17, [sp, #128]
    ldp x18, x19, [sp, #144]
    ldp x20, x21, [sp, #160]
    ldp x22, x23, [sp, #176]
    ldp x24, x25, [sp, #192]
    ldp x26, x27, [sp, #208]
    ldp x28, x29, [sp, #224]
    add sp, sp, #832
    eret
