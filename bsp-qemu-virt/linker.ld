/*
 * Linker script for tyrne-bsp-qemu-virt — link-high / load-low (ADR-0033).
 *
 * See docs/decisions/0012-boot-flow-qemu-virt.md for the original low layout
 * and docs/decisions/0033-kernel-high-half-migration.md + docs/architecture/boot.md
 * for the high-half migration this script enables.
 *
 * The kernel is LINKED at the high-half base KBASE (TTBR1_EL1, VA[55]=1) but
 * LOADED at the physical base 0x40080000 (where QEMU `-kernel` places it). The
 * load address (LMA) of every section is its virtual address (VMA) minus the
 * constant KERNEL_HH_OFFSET — i.e. the whole image is one uniform high-half
 * alias of the physical image. This uniformity is load-bearing:
 *
 *   - `_start` and all early-boot code run at the LOW physical address with
 *     the MMU off. Because the image is high-linked *uniformly*, every
 *     PC-relative `adrp`/`:lo12:` reference resolves to the LOW (load) address
 *     at runtime (the high-link offset cancels between any two in-image
 *     symbols), so early code naturally computes physical addresses without
 *     per-site offset arithmetic.
 *   - The ELF entry point is forced LOW via `_start_phys` (= `_start` minus
 *     KERNEL_HH_OFFSET) so QEMU sets the reset PC to the physical address of
 *     `_start`, not its high VMA (the MMU is off at reset — a high PC would
 *     translation-fault immediately).
 *   - After the boot-time migration (`kernel_entry_low` → `kernel_main_high`)
 *     the kernel runs at its high VMAs; PC-relative references then resolve
 *     HIGH, and stored function pointers (task entries, etc.) — taken AFTER
 *     the migration in `kernel_main_high` — are high too, so they remain
 *     reachable once `TTBR0_EL1` is freed for userspace.
 *
 * T-016 (ADR-0027) reserves the four low-identity bootstrap page-table frames;
 * T-022 (ADR-0033) adds the two high-half root frames (__boot_pt_l0_hh /
 * __boot_pt_l1_hh). These and the empty root live in `.bss` so the `_start` BSS-zero loop
 * pre-zeros them before `mmu_bootstrap` / `build_high_half_tables` run.
 */

/* build.rs supplies the BSP memory values from src/memory_layout.rs.
 * Rust checks the link offset against the HAL's direct-map offset. */
KBASE = KERNEL_HH_OFFSET + KERNEL_IMAGE_PHYS_BASE;

OUTPUT_ARCH(aarch64)

/* ELF entry: the LOW physical address of `_start` (MMU is off at reset). */
ENTRY(_start_phys)

SECTIONS {
    /* Virtual addresses are high-half; load addresses (AT) are VMA minus the
     * high-half offset, i.e. the physical image at 0x40080000+. */
    . = KBASE;

    .text : AT(ADDR(.text) - KERNEL_HH_OFFSET) {
        __text_start = .;
        KEEP(*(.text.boot))
        /* aarch64 EL1 exception vector table — VBAR_EL1 requires 2 KiB
         * (2048-byte) alignment per ARM ARM §D11.2. */
        . = ALIGN(2048);
        KEEP(*(.text.vectors))
        KEEP(*(.text.secondary))
        *(.text .text.*)
        __text_end = .;
    }

    .rodata : AT(ADDR(.rodata) - KERNEL_HH_OFFSET) ALIGN(8) {
        *(.rodata .rodata.*)
    }

    .data : AT(ADDR(.data) - KERNEL_HH_OFFSET) ALIGN(8) {
        *(.data .data.*)
    }

    .got : AT(ADDR(.got) - KERNEL_HH_OFFSET) {
        KEEP(*(.got .got.plt))
    }
    ASSERT(SIZEOF(.got) == 0, "kernel: .got must be empty (kernel image must be non-PIC)")

    .bss : AT(ADDR(.bss) - KERNEL_HH_OFFSET) ALIGN(8) {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        /* Bootstrap page-table frames.
         *
         * Low-identity regime (T-016 / ADR-0027) — TTBR0_EL1 root chain:
         *   __boot_pt_l0      — L0 root; entry [0] → L1
         *   __boot_pt_l1      — L1; entry [0] → L2_low (MMIO), [1] → L2_high (RAM)
         *   __boot_pt_l2_low  — L2 covering 0x0800_0000..0x0920_0000 (GIC + UART)
         *   __boot_pt_l2_high — L2 covering 0x4000_0000..0x4800_0000 (kernel + RAM)
         *
         * High-half regime (T-022 / ADR-0033) — TTBR1_EL1 root chain. The high
         * VAs (KERNEL_HH_OFFSET + pa) land at L0[511] and L1[508]/[509]; the two
         * L2 tables above are SHARED (a block descriptor's output address is the
         * PA, identical whether reached via the low or high VA), so only the L0
         * and L1 roots are new:
         *   __boot_pt_l0_hh   — high L0 root; entry [511] → L1_hh
         *   __boot_pt_l1_hh   — high L1; entry [508] → L2_low, [509] → L2_high
         */
        . = ALIGN(4096);
        __boot_pt_start = .;
        __boot_pt_l0 = .;
        . = . + 4096;
        __boot_pt_l1 = .;
        . = . + 4096;
        __boot_pt_l2_low = .;
        . = . + 4096;
        __boot_pt_l2_high = .;
        . = . + 4096;
        __boot_pt_l0_hh = .;
        . = . + 4096;
        __boot_pt_l1_hh = .;
        . = . + 4096;
        /* Permanent empty ASID-0 root. Never installed during C1. */
        __empty_l0 = .;
        . += 4096;
        __boot_pt_end = .;
        . = ALIGN(8);
        __bss_end = .;
    }

    /* ADR-0050: one permanent 16 KiB stack for each possible peer. */
    . = ALIGN(4096);
    __secondary_stacks = .;
    . = . + 3 * __peer_stack_bytes;
    __stack_bottom = .;
    . = . + 64K;
    __stack_top = .;

    ASSERT(KERNEL_HH_OFFSET == 0xffffffff00000000 && (__empty_l0 & 4095) == 0 &&
           __empty_l0 - KERNEL_HH_OFFSET < 0x100000000,
           "empty L0 must have a low 32-bit physical address")
    ASSERT(__boot_pt_end <= __secondary_stacks && (__secondary_stacks & 4095) == 0 &&
        __stack_bottom - __secondary_stacks == 3 * __peer_stack_bytes && (__stack_top & 4095) == 0,
        "kernel: bootstrap tables and aligned stacks must be disjoint")
    /* Low physical address of `_start`, used as the forced-low ELF entry. */
    ASSERT((tyrne_secondary & 3) == 0 && tyrne_secondary >= __text_start &&
        tyrne_secondary < __text_end && (tyrne_park_vectors & 2047) == 0,
        "kernel: invalid secondary entry or parked vectors")
    ASSERT(!DEFINED(tyrne_run_vectors) || (tyrne_run_vectors & 2047) == 0,
        "kernel: run vectors must be 2 KiB aligned")
    _start_phys = _start - KERNEL_HH_OFFSET;
    ASSERT(_start_phys == KERNEL_IMAGE_PHYS_BASE,
        "kernel: physical entry must match the configured image base")
    ASSERT(LOADADDR(.text) + (_start - ADDR(.text)) == KERNEL_IMAGE_PHYS_BASE,
        "kernel: physical load address of entry must match the configured image base")
    ASSERT(SIZEOF(.rodata) == 0 || LOADADDR(.rodata) == ADDR(.rodata) - KERNEL_HH_OFFSET,
        "kernel: .rodata load address must match the high-half offset")
    ASSERT(SIZEOF(.data) == 0 || LOADADDR(.data) == ADDR(.data) - KERNEL_HH_OFFSET,
        "kernel: .data load address must match the high-half offset")
    ASSERT(LOADADDR(.bss) == ADDR(.bss) - KERNEL_HH_OFFSET,
        "kernel: .bss load address must match the high-half offset")
    ASSERT(KERNEL_IMAGE_PHYS_BASE >= PMM_EXTENT_START,
        "kernel: image starts below the PMM RAM window")
    /* The kernel sections must fit in the physical reservation before the stack. */
    KERNEL_IMAGE_PHYS_LIMIT = __secondary_stacks - KERNEL_HH_OFFSET;
    BOOT_STACK_PHYS_END = __stack_top - KERNEL_HH_OFFSET;
    ASSERT(KERNEL_IMAGE_PHYS_LIMIT >= KERNEL_IMAGE_PHYS_BASE &&
        BOOT_STACK_PHYS_END >= KERNEL_IMAGE_PHYS_LIMIT,
        "kernel: boot stack must follow the reserved image")
    ASSERT(LOADADDR(.text) == KERNEL_IMAGE_PHYS_BASE &&
        LOADADDR(.text) <= KERNEL_IMAGE_PHYS_LIMIT &&
        SIZEOF(.text) <= KERNEL_IMAGE_PHYS_LIMIT - LOADADDR(.text),
        "kernel: .text must fit in the reserved image before the boot stack")
    ASSERT(SIZEOF(.rodata) == 0 ||
        (LOADADDR(.rodata) >= KERNEL_IMAGE_PHYS_BASE &&
         LOADADDR(.rodata) <= KERNEL_IMAGE_PHYS_LIMIT &&
         SIZEOF(.rodata) <= KERNEL_IMAGE_PHYS_LIMIT - LOADADDR(.rodata)),
        "kernel: .rodata must fit in the reserved image before the boot stack")
    ASSERT(SIZEOF(.data) == 0 ||
        (LOADADDR(.data) >= KERNEL_IMAGE_PHYS_BASE &&
         LOADADDR(.data) <= KERNEL_IMAGE_PHYS_LIMIT &&
         SIZEOF(.data) <= KERNEL_IMAGE_PHYS_LIMIT - LOADADDR(.data)),
        "kernel: .data must fit in the reserved image before the boot stack")
    ASSERT(LOADADDR(.bss) >= KERNEL_IMAGE_PHYS_BASE &&
        LOADADDR(.bss) <= KERNEL_IMAGE_PHYS_LIMIT &&
        SIZEOF(.bss) <= KERNEL_IMAGE_PHYS_LIMIT - LOADADDR(.bss),
        "kernel: .bss must fit in the reserved image before the boot stack")
    ASSERT(BOOT_STACK_PHYS_END <= PMM_EXTENT_END &&
        ALIGN(BOOT_STACK_PHYS_END, 4096) <= PMM_EXTENT_END,
        "kernel: image and page-rounded boot stack exceed the PMM RAM window")

    /DISCARD/ : {
        *(.comment)
        *(.note.*)
        *(.eh_frame*)
        *(.gcc_except_table*)
    }
}
