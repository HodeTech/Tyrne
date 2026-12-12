.global __peer_stack_bytes
.equ __peer_stack_bytes, (1 << {stack_shift})
/* ADR-0050. QEMU PSCI CPU_ON64 enters with MMU off, x0 = id.
 * No data access until high, no stack until the unique slot claim.
 * Audit: UNSAFE-2026-0036. */
.section .text.secondary, "ax"
.balign 16
.global tyrne_secondary
tyrne_secondary:
    msr daifset, #0xf
    mov x19, x0
    mrs x1, CurrentEL
    cmp x1, #4
    b.ne tyrne_rejected
    msr spsel, #1
    adr x1, tyrne_park_vectors
    msr vbar_el1, x1
    isb
    .if {invalid_token}
    mov x19, xzr
    .endif
    cbz x19, tyrne_rejected
    cmp x19, #3
    b.hi tyrne_rejected
    mrs x2, mpidr_el1
    ubfx x3, x2, #32, #8
    cbnz x3, tyrne_rejected
    and x2, x2, #0xffffff
    cmp x2, x19
    b.ne tyrne_rejected

    mov x1, #0x300000
    msr cpacr_el1, x1
    isb
    msr fpcr, xzr
    msr fpsr, xzr
    mov x1, #{mair}
    msr mair_el1, x1
    movz x1, #{tcr_low}
    movk x1, #{tcr_mid}, lsl #16
    movk x1, #{tcr_high}, lsl #32
    msr tcr_el1, x1
    adrp x1, __boot_pt_l0
    msr ttbr0_el1, x1
    adrp x1, __boot_pt_l0_hh
    msr ttbr1_el1, x1
    isb
    dsb sy
    tlbi vmalle1
    ic iallu
    dsb sy
    isb
    mrs x1, sctlr_el1
    mov x2, #{enable}
    orr x1, x1, x2
    bic x1, x1, #0x200  // Clear UMA before any EL0 entry.
    msr sctlr_el1, x1
    isb
    adr x1, tyrne_secondary_high
    mov x2, #0xffffffff00000000
    orr x1, x1, x2
    br x1
.global tyrne_secondary_high
tyrne_secondary_high:
    adr x1, tyrne_park_vectors
    msr vbar_el1, x1
    isb
    mrs x1, tcr_el1
    orr x1, x1, #{epd0}
    msr tcr_el1, x1
    msr ttbr0_el1, xzr
    isb
    tlbi vmalle1
    dsb sy
    isb
    adrp x4, TYRNE_BOOT
    add x4, x4, :lo12:TYRNE_BOOT
    ldar w5, [x4]
    cmp w5, #4
    b.hi .Labort
    cmp w19, w5
    b.hs .Labort
    add x6, x4, #8
    add x6, x6, x19, lsl #2
    mov w7, #{entering}
    mov w8, #16
.Lclaim:
    ldaxr w9, [x6]
    cmp w9, #{requested}
    b.ne .Labort
    stlxr w10, w7, [x6]
    cbz w10, .Lclaimed
    subs w8, w8, #1
    b.ne .Lclaim
.Labort:
    clrex
    add x4, x4, #4
    mov w7, #1
    stlr w7, [x4]
    b tyrne_rejected
.Lclaimed:
    adrp x1, __secondary_stacks
    add x1, x1, x19, lsl #{stack_shift}
    mov sp, x1
    mov x0, x19
    bl tyrne_peer_main
.global tyrne_rejected
tyrne_rejected:
    clrex
    msr daifset, #0xf
.global tyrne_reject_wait
tyrne_reject_wait:
    wfe
    b tyrne_reject_wait

/* No Rust epilogue after publication. x0 is the Entering word. */
.global tyrne_publish_ready
tyrne_publish_ready:
    mov w1, #{ready}
    stlr w1, [x0]
.global tyrne_peer_park
tyrne_peer_park:
    wfe
    b tyrne_peer_park

/* Return the live address of the witnessed instruction in x0. */
.global tyrne_record_pc
tyrne_record_pc:
    adr x0, tyrne_record_pc
    ret

.balign 2048
.global tyrne_park_vectors
tyrne_park_vectors:
.rept 16
    b tyrne_rejected
    .balign 128
.endr
