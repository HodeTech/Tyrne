/*
 * aarch64 EL1 exception vector table for tyrne-bsp-qemu-virt.
 *
 * See docs/architecture/exceptions.md and ADR-0011 for the design.
 * UNSAFE-2026-0020 is the audit-log entry covering this file.
 *
 * Layout (per ARM ARM, DDI 0487G.b §D1.10): 16 entries × 0x80 bytes
 * each, 2 KiB total, 2 KiB-aligned. The CPU branches to the entry for
 * the relevant exception class; each entry has at most 32 instructions.
 *
 *   +0x000 sync   curr_el_sp0
 *   +0x080 IRQ    curr_el_sp0
 *   +0x100 FIQ    curr_el_sp0
 *   +0x180 SError curr_el_sp0
 *   +0x200 sync   curr_el_spx
 *   +0x280 IRQ    curr_el_spx   ← only handled IRQ slot in v1
 *   +0x300 FIQ    curr_el_spx
 *   +0x380 SError curr_el_spx
 *   +0x400 sync   lower_el_aarch64
 *   +0x480 IRQ    lower_el_aarch64
 *   +0x500 FIQ    lower_el_aarch64
 *   +0x580 SError lower_el_aarch64
 *   +0x600 sync   lower_el_aarch32
 *   +0x680 IRQ    lower_el_aarch32
 *   +0x700 FIQ    lower_el_aarch32
 *   +0x780 SError lower_el_aarch32
 *
 * Tyrne runs at EL1 with SPSel = 1 (per ADR-0024's EL drop +
 * SPSR_EL2 = 0x3c5 = EL1h). An IRQ taken from kernel code lands at
 * +0x280. The two *sync* entries (+0x200 current-EL and +0x400 lower-EL
 * AArch64) route to the SVC sync trampoline (T-021): on ESR_EL1.EC ==
 * SVC64 they save the full register frame and call the Rust syscall
 * dispatcher; any other sync cause falls through to the panic path.
 * Ordinary v1 smoke exercises +0x400 through the live EL0 task. +0x200
 * still routes SVCs from EL1. Timer delivery through +0x280 is unverified.
 * FIQ/SError on any class, and sync on the unused SP_EL0 / AArch32
 * categories, still trampoline to a panic.
 *
 * Each entry is one `b <label>` instruction; the rest of the 32-slot
 * region pads with .balign back to the next entry boundary so the
 * symbols stay layout-correct against the CPU's expected offsets.
 */

    .section .text.vectors, "ax"
    .balign 2048
    .global tyrne_vectors

tyrne_vectors:
    // ── Current EL with SP_EL0 (unused; SPSel=1 in v1) ────────────────
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x000 sync
    .balign 0x80
    b       tyrne_unhandled_irq_trampoline          // +0x080 IRQ
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x100 FIQ
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x180 SError

    // ── Current EL with SP_ELx (EL1h) ──────────────
    .balign 0x80
    b       tyrne_sync_trampoline                   // +0x200 sync (SVC→dispatch; else→panic) ★
    .balign 0x80
    b       tyrne_irq_curr_el_trampoline            // +0x280 IRQ ★
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x300 FIQ
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x380 SError

    // ── Lower EL using AArch64 (live EL0 syscall path) ───────
    .balign 0x80
    b       tyrne_sync_trampoline                   // +0x400 sync (EL0 SVC path; runtime-verified in B6)
    .balign 0x80
    b       tyrne_unhandled_irq_trampoline          // +0x480 IRQ
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x500 FIQ
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x580 SError

    // ── Lower EL using AArch32 (unsupported in v1) ──────
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x600 sync
    .balign 0x80
    b       tyrne_unhandled_irq_trampoline          // +0x680 IRQ
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x700 FIQ
    .balign 0x80
    b       tyrne_unhandled_exception_trampoline    // +0x780 SError
    .balign 0x80
    // (table ends at +0x800 — 2 KiB total)

/*
 * ── IRQ trampoline (curr_el_spx) ──────────────────────────────────────
 *
 * Save the AAPCS64 caller-saved GPRs (x0..x18) plus x30 (LR) plus
 * ELR_EL1 + SPSR_EL1 to the kernel stack, call irq_entry(&mut frame)
 * in Rust, then restore everything and ERET.
 *
 * Frame layout (192 bytes; 16-byte aligned):
 *   [sp + 0x00]  x0,  x1
 *   [sp + 0x10]  x2,  x3
 *   [sp + 0x20]  x4,  x5
 *   [sp + 0x30]  x6,  x7
 *   [sp + 0x40]  x8,  x9
 *   [sp + 0x50]  x10, x11
 *   [sp + 0x60]  x12, x13
 *   [sp + 0x70]  x14, x15
 *   [sp + 0x80]  x16, x17
 *   [sp + 0x90]  x18, x30 (lr)
 *   [sp + 0xA0]  ELR_EL1, SPSR_EL1
 *   [sp + 0xB0]  reserved (alignment to 192 = 0xC0)
 *
 * Rust function signature:
 *   #[no_mangle] extern "C" fn irq_entry(frame: *mut TrapFrame);
 *
 * AAPCS64 callee-saved registers (x19..x28, x29) survive the bl
 * naturally — Rust preserves them across function-call boundary, so
 * the trampoline doesn't need to save them. (If a future preemption
 * scheme needs the full register set, the trampoline grows.)
 */
// exceptions.rs checks this frame size, every field offset and the
// 16-byte stack alignment against the Rust TrapFrame at compile time.
tyrne_irq_curr_el_trampoline:
    sub     sp, sp, #192
    stp     x0,  x1,  [sp, #0x00]
    stp     x2,  x3,  [sp, #0x10]
    stp     x4,  x5,  [sp, #0x20]
    stp     x6,  x7,  [sp, #0x30]
    stp     x8,  x9,  [sp, #0x40]
    stp     x10, x11, [sp, #0x50]
    stp     x12, x13, [sp, #0x60]
    stp     x14, x15, [sp, #0x70]
    stp     x16, x17, [sp, #0x80]
    stp     x18, x30, [sp, #0x90]
    mrs     x0,  elr_el1
    mrs     x1,  spsr_el1
    stp     x0,  x1,  [sp, #0xA0]

    mov     x0, sp
    bl      irq_entry

    ldp     x0,  x1,  [sp, #0xA0]
    msr     elr_el1, x0
    msr     spsr_el1, x1
    ldp     x18, x30, [sp, #0x90]
    ldp     x16, x17, [sp, #0x80]
    ldp     x14, x15, [sp, #0x70]
    ldp     x12, x13, [sp, #0x60]
    ldp     x10, x11, [sp, #0x50]
    ldp     x8,  x9,  [sp, #0x40]
    ldp     x6,  x7,  [sp, #0x30]
    ldp     x4,  x5,  [sp, #0x20]
    ldp     x2,  x3,  [sp, #0x10]
    ldp     x0,  x1,  [sp, #0x00]
    add     sp, sp, #192
    eret

/*
 * ── SVC sync trampoline (current-EL +0x200 and lower-EL +0x400) ──────
 *
 * Installed at BOTH sync slots (T-021); the save → dispatch → ERET
 * mechanism is privilege-entry-agnostic. Saves all GPRs (x0..x30)
 * plus SP_EL0, ELR_EL1, and SPSR_EL1 to a 272-byte frame,
 * routes on ESR_EL1.EC, and — for SVC64 (EC == 0x15) — calls the Rust
 * dispatcher with a pointer to that frame after saving FP/SIMD state.
 * It then restores both frames and ERETs. Any
 * other sync cause (data/instruction abort, etc.) falls through to the
 * panic path: those are out of scope for T-021's syscall arc.
 *
 * Frame layout (272 bytes; 16-byte aligned) — MUST match the
 * `#[repr(C)] SyscallTrapFrame` in `src/syscall.rs`. Compile-time checks
 * pin the size, every field offset and the required stack alignment:
 *   [sp + 0x00] x0,  x1        [sp + 0x80] x16, x17
 *   [sp + 0x10] x2,  x3        [sp + 0x90] x18, x19
 *   [sp + 0x20] x4,  x5        [sp + 0xA0] x20, x21
 *   [sp + 0x30] x6,  x7        [sp + 0xB0] x22, x23
 *   [sp + 0x40] x8,  x9        [sp + 0xC0] x24, x25
 *   [sp + 0x50] x10, x11       [sp + 0xD0] x26, x27
 *   [sp + 0x60] x12, x13       [sp + 0xE0] x28, x29
 *   [sp + 0x70] x14, x15       [sp + 0xF0] x30 (lr), SP_EL0
 *                              [sp + 0x100] ELR_EL1, SPSR_EL1
 *
 * Rust function signature:
 *   #[no_mangle] extern "C" fn syscall_entry(frame: *mut SyscallTrapFrame);
 *
 * On return the dispatcher has written x0 (status) + x1..x7 (payload)
 * into the frame; the restore below reloads them, and x8..x30 + SP_EL0 +
 * ELR_EL1 + SPSR_EL1 are restored to their trapped values. Audit:
 * UNSAFE-2026-0029.
 */
.equ SVC_FP_SPILL_SIZE, (2 * 8 + 32 * 16)
tyrne_sync_trampoline:
    sub     sp, sp, #272
    stp     x0,  x1,  [sp, #0x00]
    stp     x2,  x3,  [sp, #0x10]
    stp     x4,  x5,  [sp, #0x20]
    stp     x6,  x7,  [sp, #0x30]
    stp     x8,  x9,  [sp, #0x40]
    stp     x10, x11, [sp, #0x50]
    stp     x12, x13, [sp, #0x60]
    stp     x14, x15, [sp, #0x70]
    stp     x16, x17, [sp, #0x80]
    stp     x18, x19, [sp, #0x90]
    stp     x20, x21, [sp, #0xA0]
    stp     x22, x23, [sp, #0xB0]
    stp     x24, x25, [sp, #0xC0]
    stp     x26, x27, [sp, #0xD0]
    stp     x28, x29, [sp, #0xE0]
    mrs     x0,  sp_el0
    stp     x30, x0,  [sp, #0xF0]      // x30 (lr) + SP_EL0
    mrs     x0,  elr_el1
    mrs     x1,  spsr_el1
    stp     x0,  x1,  [sp, #0x100]     // ELR_EL1 + SPSR_EL1

    // Route on ESR_EL1.EC (bits [31:26]). SVC64 == 0x15 → syscall
    // dispatch; any other sync cause → panic path.
    mrs     x0,  esr_el1
    lsr     x0,  x0,  #26
    and     x0,  x0,  #0x3f
    cmp     x0,  #0x15
    b.ne    1f

    // A Rust call can write SIMD registers even on integer-only paths.
    // The 528-byte spill is assembly-owned and stays on this task's stack
    // across a cooperative switch. Rust sees only the 272-byte GPR frame.
    sub     sp,  sp, #SVC_FP_SPILL_SIZE
    mrs     x0,  fpcr
    mrs     x1,  fpsr
    stp     x0,  x1,  [sp, #0x000]
    stp     q0,  q1,  [sp, #0x010]
    stp     q2,  q3,  [sp, #0x030]
    stp     q4,  q5,  [sp, #0x050]
    stp     q6,  q7,  [sp, #0x070]
    stp     q8,  q9,  [sp, #0x090]
    stp     q10, q11, [sp, #0x0B0]
    stp     q12, q13, [sp, #0x0D0]
    stp     q14, q15, [sp, #0x0F0]
    stp     q16, q17, [sp, #0x110]
    stp     q18, q19, [sp, #0x130]
    stp     q20, q21, [sp, #0x150]
    stp     q22, q23, [sp, #0x170]
    stp     q24, q25, [sp, #0x190]
    stp     q26, q27, [sp, #0x1B0]
    stp     q28, q29, [sp, #0x1D0]
    stp     q30, q31, [sp, #0x1F0]
    msr     fpcr, xzr
    msr     fpsr, xzr
    add     x0,  sp, #SVC_FP_SPILL_SIZE
    bl      syscall_entry

    ldp     q0,  q1,  [sp, #0x010]
    ldp     q2,  q3,  [sp, #0x030]
    ldp     q4,  q5,  [sp, #0x050]
    ldp     q6,  q7,  [sp, #0x070]
    ldp     q8,  q9,  [sp, #0x090]
    ldp     q10, q11, [sp, #0x0B0]
    ldp     q12, q13, [sp, #0x0D0]
    ldp     q14, q15, [sp, #0x0F0]
    ldp     q16, q17, [sp, #0x110]
    ldp     q18, q19, [sp, #0x130]
    ldp     q20, q21, [sp, #0x150]
    ldp     q22, q23, [sp, #0x170]
    ldp     q24, q25, [sp, #0x190]
    ldp     q26, q27, [sp, #0x1B0]
    ldp     q28, q29, [sp, #0x1D0]
    ldp     q30, q31, [sp, #0x1F0]
    ldp     x0,  x1,  [sp, #0x000]
    msr     fpcr, x0
    msr     fpsr, x1
    add     sp,  sp, #SVC_FP_SPILL_SIZE

    // Restore the (now result-bearing) frame and ERET. x0/x1 are scratch
    // for the system-register restores, so they are reloaded LAST.
    ldp     x0,  x1,  [sp, #0x100]
    msr     elr_el1,  x0
    msr     spsr_el1, x1
    ldp     x30, x0,  [sp, #0xF0]
    msr     sp_el0,   x0
    ldp     x2,  x3,  [sp, #0x10]
    ldp     x4,  x5,  [sp, #0x20]
    ldp     x6,  x7,  [sp, #0x30]
    ldp     x8,  x9,  [sp, #0x40]
    ldp     x10, x11, [sp, #0x50]
    ldp     x12, x13, [sp, #0x60]
    ldp     x14, x15, [sp, #0x70]
    ldp     x16, x17, [sp, #0x80]
    ldp     x18, x19, [sp, #0x90]
    ldp     x20, x21, [sp, #0xA0]
    ldp     x22, x23, [sp, #0xB0]
    ldp     x24, x25, [sp, #0xC0]
    ldp     x26, x27, [sp, #0xD0]
    ldp     x28, x29, [sp, #0xE0]
    ldp     x0,  x1,  [sp, #0x00]
    add     sp,  sp,  #272
    eret

    // Non-SVC sync exception → panic (class 0 = generic). Does not return.
1:  mov     x0,  #0
    mrs     x1,  esr_el1
    bl      panic_entry
2:  wfe
    b       2b

/*
 * ── Unhandled-exception trampoline (sync/FIQ/SError, any class) ──────
 *
 * Save a minimal frame and call panic_entry. Does not return (panics).
 * Rust signature:
 *   #[no_mangle] extern "C" fn panic_entry(class: u64, esr: u64) -> !;
 *
 * `class` is a fixed integer encoding (0=sync, 1=fiq, 2=serror); the
 * trampolines use a simple constant.
 *
 * `esr` is read from ESR_EL1; helps narrow down "what went wrong" in
 * panic output.
 */
tyrne_unhandled_exception_trampoline:
    // Reserve 16 bytes for SP alignment; we don't return.
    sub     sp, sp, #16
    mov     x0, #0                    // class = 0 (sync/FIQ/SError, generic)
    mrs     x1, esr_el1
    bl      panic_entry
    // panic_entry never returns — defensively halt.
1:  wfe
    b       1b

/*
 * ── Unhandled-IRQ trampoline (lower-EL or curr_el_sp0; should not
 *    fire in v1) ────────────────────────────────────────────────────
 *
 * V1 runs AArch64 EL0 with IRQs masked on entry (ADR-0037). IRQs from
 * lower EL or current EL using SP_EL0 reach this unhandled slot. Phase C
 * must verify lower-EL IRQ delivery before timer preemption.
 */
tyrne_unhandled_irq_trampoline:
    sub     sp, sp, #16
    mov     x0, #1                    // class = 1 (unhandled IRQ outside curr_el_spx)
    mrs     x1, esr_el1
    bl      panic_entry
1:  wfe
    b       1b

/*
 * ── Trampoline-end markers ────────────────────────────────────────────
 *
 * Used by the linker (and by the audit log) to bound the vector
 * region. `tyrne_vectors_end` is one past the last byte of the
 * trampolines; `linker.ld` does not currently use these symbols but
 * having them makes the section bounds easy to verify in objdump.
 */
    .global tyrne_vectors_end
tyrne_vectors_end:
