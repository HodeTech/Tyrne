//! BSP-side [`Mmu`] implementation for the QEMU `virt` aarch64 machine.
//!
//! Implements the [`tyrne_hal::Mmu`] trait surface against the `VMSAv8`
//! 4 KiB-granule, 48-bit virtual-address, 4-level translation regime per
//! [ADR-0027][adr-0027]. The pure descriptor-encoding helpers
//! ([`tyrne_hal::mmu::vmsav8`]) live in HAL — host-tested there;
//! the asm- and stateful-side of the impl lives here.
//!
//! ## Audit-log coordinates
//!
//! - [UNSAFE-2026-0023] — `activate`'s `MSR TTBR0_EL1 + ISB + TLBI VMALLE1`
//!   sequence (system-register writes).
//! - [UNSAFE-2026-0024] — `invalidate_tlb_address` / `invalidate_tlb_all`
//!   (TLB asm + barriers).
//! - UNSAFE-2026-0025 — per-call `Mmu::map` / `Mmu::unmap` page-table entry
//!   writes; lands with the body of those methods (Stage 4).
//! - UNSAFE-2026-0028 — `QemuVirtAddressSpace::from_existing_root` wraps the
//!   retained bootstrap L0 root and preserves its populated descriptors.
//!
//! [adr-0027]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0027-kernel-virtual-memory-layout.md
//! [UNSAFE-2026-0023]: https://github.com/HodeTech/Tyrne/blob/main/docs/audits/unsafe-log.md
//! [UNSAFE-2026-0024]: https://github.com/HodeTech/Tyrne/blob/main/docs/audits/unsafe-log.md

// The loader uses this post-bootstrap mapper for task address spaces.
// Production boot uses only a subset of the supported HAL operations.
#![allow(
    dead_code,
    reason = "the BSP exposes HAL operations beyond the ordinary boot workload"
)]

use core::arch::asm;
use core::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "memory-check")]
pub(crate) mod shared;

use tyrne_hal::mmu::vmsav8::{
    descriptor_bits_to_flags, flags_to_descriptor_bits, output_address_fits, page_descriptor,
    table_descriptor, tlbi_vae1_operand, ttbr0_contains, PAGE_OA_MASK_L3, TABLE_NLA_MASK,
    TCR_EL1_EPD0_BIT,
};
use tyrne_hal::{
    phys_to_kernel_va, FrameProvider, MapperFlush, MappingFlags, Mmu, MmuError, PhysAddr,
    PhysFrame, VirtAddr, PAGE_SIZE,
};

/// Translation-table layout constants for the `VMSAv8` 4 KiB-granule,
/// 48-bit-VA, 4-level scheme used in v1.
///
/// The VA is split as: `L0 idx (47:39) | L1 idx (38:30) | L2 idx (29:21) | L3 idx (20:12) | offset (11:0)`.
const VA_L0_SHIFT: u32 = 39;
const VA_L1_SHIFT: u32 = 30;
const VA_L2_SHIFT: u32 = 21;
const VA_L3_SHIFT: u32 = 12;
const VA_INDEX_MASK: u64 = 0x1FF;

/// Number of `u64` entries per 4 KiB translation table.
const ENTRIES_PER_TABLE: usize = PAGE_SIZE / 8;

const DESC_VALID_BIT: u64 = 1 << 0;
const DESC_TABLE_OR_PAGE_BIT: u64 = 1 << 1;
const DESC_AF_BIT: u64 = 1 << 10;

// Both roots reference the same L2 frames. Identity follows the backing
// even when an address-space handle is copied. Fresh trees have only
// zeroed, exclusive PMM children outside this reserved extent.
fn bootstrap_table(frame: PhysFrame) -> bool {
    let start = tyrne_hal::kernel_va_to_phys(VirtAddr(
        core::ptr::addr_of!(crate::__boot_pt_start) as usize
    ));
    let end =
        tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(crate::__boot_pt_end) as usize));
    (start..end).contains(&frame.addr())
}

pub(crate) fn bootstrap_roots() -> [PhysAddr; 2] {
    // SAFETY: linker.ld reserves this aligned TTBR1 L0 frame for the boot
    // lifetime. Only the symbol's address is used to identify the frame.
    // Rust storage cannot name a linker-reserved frame. Audit: UNSAFE-2026-0028
    // and UNSAFE-2026-0034.
    unsafe extern "C" {
        static __boot_pt_l0_hh: [u64; ENTRIES_PER_TABLE];
    }
    [
        core::ptr::addr_of!(crate::__boot_pt_l0),
        core::ptr::addr_of!(__boot_pt_l0_hh),
    ]
    .map(|root| tyrne_hal::kernel_va_to_phys(VirtAddr(root as usize)))
}

// All instances, including copies and fresh constructors, use this one
// irreversible boot boundary. Only CPU 0 can edit, synchronously, before
// sealing. Thus there is no racing editor between the check and the write.
static SEALED: AtomicBool = AtomicBool::new(false);

pub(crate) fn seal() {
    crate::primary::require_primary();
    SEALED.store(true, Ordering::Release);
}

fn boot_editable(root: PhysFrame) -> bool {
    crate::cpu::affinity() == 0 && !SEALED.load(Ordering::Acquire) && !bootstrap_table(root)
}

fn empty_root() -> usize {
    tyrne_hal::kernel_va_to_phys(VirtAddr(core::ptr::addr_of!(crate::__empty_l0) as usize)).0
}

/// Compare all TTBR bits (including `CnP` and ASID) and the complete TCR.
/// No caller can infer that a copied handle is still installed.
#[inline]
pub(crate) fn installed(root: usize) -> bool {
    let (actual, tcr): (usize, u64);
    // SAFETY: EL1 reads its own live translation registers after ISB.
    // No safe accessor exists. Audit: UNSAFE-2026-0023.
    unsafe {
        asm!("mrs {actual}, ttbr0_el1", "mrs {tcr}, tcr_el1",
            actual=out(reg) actual, tcr=out(reg) tcr, options(nostack));
    }
    actual == root && tcr == tyrne_hal::mmu::vmsav8::TCR_EL1_VALUE_HIGH_HALF
}

pub(crate) fn activate_empty() {
    crate::primary::require_primary();
    if !installed(empty_root()) {
        switch_low(None);
    }
}

/// Only a validated frozen registration can provide a run-mode root.
#[cfg(feature = "preempt")]
pub(crate) fn activate_run(here: &crate::primary::Local, target: Option<&crate::run::RunRoot>) {
    if !SEALED.load(Ordering::Acquire) {
        crate::run::fail();
    }
    let space = target.map(|root| root.for_owner(here));
    #[cfg(feature = "memory-check")]
    if space.is_some_and(|s| s.generation != 0) {
        crate::run::fail();
    }
    let expected = space.map_or_else(empty_root, |s| s.root.as_usize());
    if !installed(expected) {
        switch_low(space);
    }
    if !installed(expected) {
        crate::run::fail();
    }
}

#[cfg(feature = "preempt")]
pub(crate) fn idle_installed() -> bool {
    installed(empty_root())
}

fn switch_failure() -> ! {
    // The common park path publishes failure after run release in
    // every run image. Before release it parks without touching peers.
    crate::cpu::park()
}

// Keep a single auditable instruction sequence for every driver instance.
#[inline(never)]
fn switch_low(space: Option<&QemuVirtAddressSpace>) {
    let mask: usize;
    // SAFETY: Only EL1 executes the transition. Verify every DAIF class
    // before changing translation state. No safe DAIF read exists.
    // Audit: UNSAFE-2026-0023.
    unsafe { asm!("mrs {}, daif", out(reg) mask, options(nostack)) };
    if mask & 0x3c0 != 0x3c0 || space.is_some_and(|s| bootstrap_table(s.root)) {
        switch_failure();
    }
    let empty = empty_root();
    let next = space.map_or(empty, |s| s.root.as_usize());
    // SAFETY: ADR-0051. All code, vectors, stack and data stay high.
    // Complete outstanding accesses, exclude outgoing speculative refill
    // via the permanent zero L0, then drain local same-ASID translations
    // before admitting incoming walks. Backing is retained. No memory
    // clobber suppression. Safe Rust cannot perform TLBI or update TTBR.
    // Audit: UNSAFE-2026-0023.
    unsafe {
        asm!(
            // linker.ld pins the high alias directly above the low
            // 32-bit physical address. Make provenance visible in the ELF.
            "adrp {empty}, __empty_l0", "and {empty}, {empty}, #0xffffffff",
            "dsb ish", "msr ttbr0_el1, {empty}", "isb",
            "tlbi vmalle1", "dsb ish", "isb",
            "msr ttbr0_el1, {next}", "mrs {tmp}, tcr_el1",
            "bic {tmp}, {tmp}, {epd0}", "msr tcr_el1, {tmp}", "isb",
            empty=out(reg) _, next=in(reg) next, epd0=const TCR_EL1_EPD0_BIT,
            tmp=out(reg) _, options(nostack));
    }
    if !installed(next) {
        switch_failure();
    }
}

/// Try two driver instances against the actual retained user root.
#[cfg(feature = "mmu-range-test")]
pub(crate) fn check_seal(space: QemuVirtAddressSpace, va: VirtAddr) {
    let driver = QemuVirtMmu::new();
    let mut copy = space;
    let before = driver.translate(&space, va);
    let Ok((frame, flags)) = before else {
        crate::cpu::park()
    };
    assert_eq!(
        driver.unmap(&mut copy, va).err(),
        Some(MmuError::ProtectedTable)
    );
    assert_eq!(
        QemuVirtMmu::new()
            .map(&mut copy, va, frame, flags, &mut NullFrameProvider)
            .err(),
        Some(MmuError::ProtectedTable)
    );
    assert_eq!(driver.translate(&space, va), before);
}

/// Restore the pre-admission disabled regime after the isolated EL1 check.
#[cfg(feature = "mmu-range-test")]
pub(crate) fn finish_switch_test() {
    activate_empty();
    // SAFETY: CPU 0 is masked, on TTBR1 with only the empty L0 installed.
    // Disable walks before removing it and drain all local translations.
    // The C1 measurement requires zero and EPD0. No safe register API.
    // Audit: UNSAFE-2026-0039.
    unsafe {
        asm!("mrs {t}, tcr_el1", "orr {t}, {t}, {bit}", "msr tcr_el1, {t}", "isb",
             "msr ttbr0_el1, xzr", "isb", "tlbi vmalle1", "dsb ish", "isb",
             t=out(reg) _, bit=const TCR_EL1_EPD0_BIT, options(nostack));
    }
}

/// Address-space representation for [`QemuVirtMmu`].
///
/// Carries the L0 frame used by [`Mmu::activate`] for `TTBR0_EL1`.
/// Task address spaces use fresh roots from the loader. The high-half
/// kernel mappings live separately in the shared `TTBR1_EL1` regime.
#[derive(Copy, Clone, Debug)]
pub struct QemuVirtAddressSpace {
    root: PhysFrame,
    // A copied isolated identity never authorizes a walk after retirement.
    #[cfg(feature = "memory-check")]
    generation: u32,
}

impl QemuVirtAddressSpace {
    /// Return the root translation-table frame.
    ///
    /// Mirrors [`Mmu::address_space_root`] but as an inherent method —
    /// useful for callers that hold a `&QemuVirtAddressSpace` directly
    /// (e.g., the bootstrap routine) without needing the `Mmu` instance.
    #[must_use]
    pub fn root(self) -> PhysFrame {
        self.root
    }

    /// Construct a `QemuVirtAddressSpace` naming a populated root with
    /// live backing.
    ///
    /// Companion to [`Mmu::create_address_space`] for the bootstrap
    /// case (per [ADR-0028 §Simulation row 0][adr-0028]). `mmu_bootstrap`
    /// activates the L0/L1/L2 frames via `MSR TTBR0_EL1` before any
    /// `AddressSpace<QemuVirtMmu>` value exists at the kernel layer.
    /// After retiring that regime, `kernel_main_high` uses this
    /// constructor to preserve the populated bootstrap descriptors.
    ///
    /// # Panics
    ///
    /// Panics if `root` is neither of the two linker-reserved L0 tables.
    ///
    /// # Safety
    ///
    /// The caller must guarantee that `root` is a valid, **populated**
    /// `VMSAv8` L0 translation table — i.e., a 4 KiB frame whose
    /// 512 × 8-byte entries are correctly-encoded `VMSAv8` table /
    /// block / page descriptors. The retained bootstrap root still holds
    /// its boot-created low identity mappings. The wrapper stores its
    /// `PhysFrame` for later address-space operations and can wrap it
    /// while it is uninstalled.
    /// The caller must supply one of the two linker-reserved bootstrap
    /// roots. The populated descriptor chain and shared L2s remain live,
    /// immutable and direct-mapped for the boot lifetime. A translation
    /// reads descriptors through raw pointers, so arbitrary frames cannot
    /// be wrapped safely. Map and unmap reject both physical trees.
    ///
    /// This contract is **distinct** from [`Mmu::create_address_space`]'s:
    /// `create_address_space` requires a zero-filled root from the
    /// caller. The loader adds task mappings after creating that root.
    /// `from_existing_root` requires populated, live backing. Both
    /// contracts rely on the caller to establish the memory invariants.
    ///
    /// The boot path in `kernel_main_high` derives
    /// `root` from the `__boot_pt_l0` linker symbol — the L0
    /// frame `mmu_bootstrap` populated as the low-identity root. **Post-T-022
    /// (ADR-0033) the wrap runs *after* `kernel_main_high` frees `TTBR0_EL1`
    /// (null + `EPD0 = 1`)**, so the root is a populated-but-uninstalled
    /// table retained as arena slot 0 — not a live TTBR value. The wrap is
    /// sound because soundness rests on the table being *valid + populated*,
    /// not *installed*.
    ///
    /// Audit: UNSAFE-2026-0028.
    ///
    /// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
    #[must_use]
    pub unsafe fn from_existing_root(root: PhysFrame) -> Self {
        assert!(bootstrap_roots().contains(&root.addr()));
        Self {
            root,
            #[cfg(feature = "memory-check")]
            generation: 0,
        }
    }
}

/// QEMU virt 4 KiB `VMSAv8` mapper with four levels and 48-bit virtual addresses.
///
/// `kernel_main_high` constructs an ordinary driver without edit authority after sealing. Its operations
/// use caller-supplied table backing and core-local MMU state.
/// Task roots use TTBR0, while TTBR1 supplies the shared kernel half.
///
/// `map` and `unmap` check VA alignment and address bounds first. `map`
/// then checks flags. Both check edit authority before walking tables, so
/// a protected tree takes precedence over descriptor and allocation errors.
/// `translate` checks the lease for an isolated tree before VA bounds or
/// descriptor state. An ordinary read may still inspect a frozen tree.
#[derive(Copy, Clone, Debug, Default)]
pub struct QemuVirtMmu {
    #[cfg(feature = "memory-check")]
    permit: Option<shared::Permit>,
}

impl QemuVirtMmu {
    /// Construct a `QemuVirtMmu`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            #[cfg(feature = "memory-check")]
            permit: None,
        }
    }

    fn map_path(
        self,
        space: QemuVirtAddressSpace,
        va: VirtAddr,
        page: PhysFrame,
        flags: MappingFlags,
    ) -> Option<Walk> {
        #[cfg(feature = "memory-check")]
        if space.generation != 0 || self.permit.is_some() {
            return self.permit?.map_path(&space, va, page, flags);
        }
        let _ = (self, va, page, flags);
        boot_editable(space.root).then_some(Walk::MapAllocating)
    }

    fn unmap_path(self, space: QemuVirtAddressSpace, va: VirtAddr) -> Option<Walk> {
        #[cfg(feature = "memory-check")]
        if space.generation != 0 || self.permit.is_some() {
            let expected = self.permit?.expected_leaf(&space, va)?;
            return Some(Walk::Unmap(Some(expected)));
        }
        let _ = (self, va);
        boot_editable(space.root).then_some(Walk::Unmap(None))
    }
}

/// Uses the live root and its hardware-format leaves to identify mappings.
// SAFETY: map commits the leaf last, unmap returns the frame read from the
// removed leaf, and translate decodes only the actual present leaf. Tokens
// retain the live root and VA. Ordinary local TLBI completes with DSB
// and ISB. Isolated roots require an exact owner lease or closed edit
// permit. The latter completes maintenance with all member reports. An
// alignment check cannot verify any of those effects.
// Audit: UNSAFE-2026-0025, UNSAFE-2026-0024 and UNSAFE-2026-0047.
unsafe impl Mmu for QemuVirtMmu {
    type AddressSpace = QemuVirtAddressSpace;

    /// # Safety
    ///
    /// Inherits the [`Mmu::create_address_space`] trait-declaration
    /// contract: `root` must be a [`PAGE_SIZE`]-sized physical frame that
    /// is exclusively owned by the caller for the lifetime of the
    /// resulting address space, zero-initialised and backed by directly
    /// mapped QEMU RAM. [`QemuVirtAddressSpace::from_existing_root`]
    /// preserves the populated bootstrap root and has its own contract.
    unsafe fn create_address_space(&self, root: PhysFrame) -> QemuVirtAddressSpace {
        // SAFETY: this body performs NO unsafe operation — it stores the
        // `PhysFrame` value (an aligned address) without dereferencing it.
        // The unsafety is entirely the trait-level caller contract above
        // (root exclusively-owned + zero-initialised); the resulting AS's
        // soundness when later walked by `Mmu::map`/`unmap` rides those
        // preconditions and the UNSAFE-2026-0025 walker invariants. No
        // separate audit-log entry: per unsafe-policy §4, a trait-impl
        // `unsafe fn` whose body is alloc-free inherits the trait
        // declaration's contract; the zero-fill responsibility is the
        // caller's (kernel `cap_create_address_space`, covered by
        // UNSAFE-2026-0026's PMM zero-fill).
        QemuVirtAddressSpace {
            root,
            #[cfg(feature = "memory-check")]
            generation: 0,
        }
    }

    fn address_space_root(&self, as_: &Self::AddressSpace) -> PhysFrame {
        as_.root
    }

    fn activate(&self, as_: &Self::AddressSpace) {
        #[cfg(feature = "memory-check")]
        if as_.generation != 0 || self.permit.is_some() {
            switch_failure();
        }
        crate::primary::require_primary();
        switch_low(Some(as_));
    }

    fn map(
        &self,
        as_: &mut Self::AddressSpace,
        va: VirtAddr,
        pa: PhysFrame,
        flags: MappingFlags,
        frames: &mut dyn FrameProvider,
    ) -> Result<MapperFlush, MmuError> {
        // VA must be 4 KiB-aligned (the trait method's contract).
        if !va.0.is_multiple_of(PAGE_SIZE) {
            return Err(MmuError::MisalignedAddress);
        }
        if !ttbr0_contains(va)
            || !output_address_fits(pa.addr())
            || (flags.contains(MappingFlags::USER)
                && tyrne_hal::mmu::KERNEL_HIGH_HALF_OFFSET
                    .checked_add(pa.as_usize())
                    .is_none())
        {
            return Err(MmuError::AddressOutOfRange);
        }

        // Reject unrepresentable flag combinations up-front instead of
        // letting `flags_to_descriptor_bits` silently coerce them.
        // DEVICE mappings are unconditionally non-executable (PXN=1,
        // UXN=1) per ADR-0027 §Decision outcome (b) — the v1 MMIO
        // attack surface gains nothing from execute permissions, and
        // userspace MMIO is out of scope. A caller passing
        // DEVICE | EXECUTE has either a bug or a misunderstanding;
        // either way, the trait surface should reject the request
        // rather than silently drop EXECUTE. (2026-05-09 review-round
        // Finding 3.)
        if flags.contains(MappingFlags::DEVICE)
            && (flags.contains(MappingFlags::EXECUTE) || flags.contains(MappingFlags::USER))
        {
            return Err(MmuError::InvalidFlags);
        }

        if bootstrap_table(pa) {
            return Err(MmuError::ProtectedTable);
        }
        let path = self
            .map_path(*as_, va, pa, flags)
            .ok_or(MmuError::ProtectedTable)?;

        // Walk L0 → L1 → L2, allocating intermediate tables when needed,
        // then write the L3 page descriptor for the (va, pa, flags)
        // tuple.
        // SAFETY: page-table-walk + descriptor write through the
        // address-space root. The root is a valid VMSAv8 root frame
        // by the ordinary constructor contract or the isolated Tree's
        // zeroed PMM allocation under UNSAFE-2026-0049. The inventory
        // retains its backing until verified detach. `frames` supplies fresh page-aligned, exclusively-owned frames per
        // the `FrameProvider` contract; `pa` is page-aligned by the
        // `PhysFrame` invariant. Writes are scoped to descriptor
        // slots indexed by the VA's L0/L1/L2/L3 bits — the index
        // bounds (`(va >> shift) & 0x1FF`) cannot exceed
        // `ENTRIES_PER_TABLE - 1` (= 511), so every `add(idx)` stays
        // within the 4 KiB frame. Ordering: the leaf descriptor is
        // written last after intermediate table descriptors are
        // installed on detached trees. On a shared live tree, only an
        // existing path is used after the lease drain. Invalidation is the caller's
        // responsibility, enforced via the `MapperFlush` token this
        // method returns. options(nostack, nomem) is *not* applicable
        // here; the asm is `core::ptr::write_volatile` on raw
        // pointers, not inline asm. Audit: UNSAFE-2026-0025.
        unsafe { walk_and_install_leaf(as_.root, va, pa, flags, frames, path) }
            .map(|_| MapperFlush::new(va, as_.root))
    }

    fn unmap(
        &self,
        as_: &mut Self::AddressSpace,
        va: VirtAddr,
    ) -> Result<(MapperFlush, PhysFrame), MmuError> {
        if !va.0.is_multiple_of(PAGE_SIZE) {
            return Err(MmuError::MisalignedAddress);
        }
        if !ttbr0_contains(va) {
            return Err(MmuError::AddressOutOfRange);
        }
        let path = self.unmap_path(*as_, va).ok_or(MmuError::ProtectedTable)?;
        // SAFETY: As in map, the retained root and checked indices provide
        // live in-bounds descriptor backing. Shared edits additionally require
        // the closed permit and the leaf frame in the owner's inventory.
        // Clear the descriptor only after checking that frame (zero invalidates it per ARM ARM
        // §D5.3 — bit 0 = 0 = invalid). No intermediate-table
        // allocation; `frames` is unused on the unmap path. Per-VA
        // TLB invalidate via `MapperFlush`. For removal the
        // walker never reads its `pa` argument: reuse the already-valid
        // root frame instead of constructing and unwrapping a dummy zero
        // frame. Allowing unwrap here would weaken this non-init path for
        // no benefit. A software mapping record cannot clear a hardware
        // descriptor. Audit: UNSAFE-2026-0025 and UNSAFE-2026-0049.
        let pa = unsafe {
            walk_and_install_leaf(
                as_.root,
                va,
                /* pa: ignored on unmap */ as_.root,
                MappingFlags::empty(),
                &mut NullFrameProvider,
                path,
            )
        }?;
        Ok((MapperFlush::new(va, as_.root), pa))
    }

    fn translate(
        &self,
        as_: &Self::AddressSpace,
        va: VirtAddr,
    ) -> Result<(PhysFrame, MappingFlags), MmuError> {
        #[cfg(feature = "memory-check")]
        if (as_.generation != 0 || self.permit.is_some())
            && !self.permit.is_some_and(|p| p.read(as_))
        {
            return Err(MmuError::ProtectedTable);
        }
        if !ttbr0_contains(va) {
            return Err(MmuError::AddressOutOfRange);
        }
        let l0_idx = va_index(va, VA_L0_SHIFT);
        let l1_idx = va_index(va, VA_L1_SHIFT);
        let l2_idx = va_index(va, VA_L2_SHIFT);
        let l3_idx = va_index(va, VA_L3_SHIFT);

        // Read-only L0 → L2 walk. `Walk::Translate` is
        // the no-allocate, read-only level step: it returns `NotMapped` for
        // an empty slot and `BlockMapped` for a block descriptor, and never
        // touches its `FrameProvider` (hence `NullFrameProvider`). `translate`
        // neither maps nor unmaps — it reuses the audited walker purely to
        // read, writing no descriptor.
        // SAFETY: Root validity follows from the ordinary or bootstrap
        // constructor, or the fresh zeroed isolated Tree inventory
        // retained through the entire lease (UNSAFE-2026-0049).
        // Each returned frame is a valid
        // table frame discovered at the prior level; every index is
        // `(va >> shift) & 0x1FF < ENTRIES_PER_TABLE`; all accesses are reads
        // through the high-half direct map and no descriptor is written.
        // The lease check above pins isolated backing. Other accessible
        // roots remain live and immutable once published.
        // Audit: UNSAFE-2026-0025 (read-only walk).
        let l3_table = unsafe {
            let l1 =
                walk_or_alloc_table(as_.root, l0_idx, &mut NullFrameProvider, Walk::Translate)?;
            let l2 = walk_or_alloc_table(l1, l1_idx, &mut NullFrameProvider, Walk::Translate)?;
            walk_or_alloc_table(l2, l2_idx, &mut NullFrameProvider, Walk::Translate)?
        };

        // Read the L3 leaf descriptor through the high-half direct map.
        let l3_ptr = phys_to_kernel_va(l3_table.addr()).0 as *const u64;
        // SAFETY: `l3_table` is a 4 KiB frame; `l3_idx < ENTRIES_PER_TABLE`;
        // read-only, in-bounds, through the high-half direct map. Audit:
        // UNSAFE-2026-0025.
        let leaf = unsafe { core::ptr::read_volatile(l3_ptr.add(l3_idx)) };

        if (leaf & DESC_VALID_BIT) == 0 {
            return Err(MmuError::NotMapped);
        }
        // A valid L3 entry with the page bit (bit 1) clear is *reserved*
        // (translation fault) per ARM ARM §D5.3 — treat as not mapped.
        if (leaf & DESC_TABLE_OR_PAGE_BIT) == 0 {
            return Err(MmuError::NotMapped);
        }
        // Access Flag clear (AF = 0): the page would take an Access-Flag fault
        // on a real access (ARM ARM §D5.4.10), so a `translate` query that
        // mirrors usability treats it as not mapped. v1's `vmsav8` encoders set
        // `AF = 1` on every leaf, so this never falsely rejects a loader-mapped
        // page; it hardens `translate` against a future descriptor source (HW-
        // managed AF, demand paging) that could present an unaccessed leaf.
        if (leaf & DESC_AF_BIT) == 0 {
            return Err(MmuError::NotMapped);
        }

        let leaf_pa = leaf & PAGE_OA_MASK_L3;
        let frame = PhysFrame::from_aligned(PhysAddr(leaf_pa as usize))
            .ok_or(MmuError::MisalignedAddress)?;
        #[cfg(feature = "memory-check")]
        if let Some(permit) = self.permit {
            permit.translated(frame);
        }
        Ok((frame, descriptor_bits_to_flags(leaf)))
    }

    fn invalidate_tlb_address(&self, va: VirtAddr) {
        #[cfg(feature = "memory-check")]
        if let Some(permit) = self.permit {
            permit.complete();
            return;
        }
        // The existing VAE1 operand encodes the page number and ASID 0.
        // Tokens verify the live root before calling this local primitive.
        let arg = tlbi_vae1_operand(va);

        // SAFETY: TLBI VAE1 invalidates a per-VA TLB entry. The
        // operand encoding is per ARM ARM §D11.2.4. Sequence (per
        // ARM ARM canonical pattern + Linux `arch/arm64/include/asm/
        // tlbflush.h`):
        //   - DSB ISHST  makes preceding descriptor stores visible before
        //                the local invalidation.
        //   - TLBI VAE1  per-VA invalidate.
        //   - DSB ISH    waits for the local invalidation to complete.
        //   - ISB        drains the pipeline so a subsequent
        //                instruction-fetch sees the post-invalidate
        //                state.
        // `options(nostack)` only — `nomem` omitted so the compiler
        // treats this asm as a memory clobber against any prior
        // descriptor store.
        // Audit: UNSAFE-2026-0024.
        unsafe {
            asm!(
                "dsb ishst",
                "tlbi vae1, {0}",
                "dsb ish",
                "isb",
                in(reg) arg,
                options(nostack),
            );
        }
    }

    fn invalidate_tlb_all(&self) {
        #[cfg(feature = "memory-check")]
        if let Some(permit) = self.permit {
            permit.complete();
            return;
        }
        // SAFETY: TLBI VMALLE1 invalidates stage-1 EL1 translations on
        // the current core. DSB ISHST orders preceding descriptor stores
        // before it. DSB ISH and ISB complete and synchronize the sequence.
        // Audit: UNSAFE-2026-0024.
        unsafe {
            asm!(
                "dsb ishst",
                "tlbi vmalle1",
                "dsb ish",
                "isb",
                options(nostack),
            );
        }
    }
}

// ── Page-table walk implementation ─────────────────────────────────────────────

/// `FrameProvider` that always returns `None`. Used by `unmap`, which
/// walks an existing path and never allocates intermediate frames.
struct NullFrameProvider;

/// This provider transfers no frames.
// SAFETY: alloc_frame always returns None. Non-allocating walks cannot
// accidentally consume an intermediate frame. Audit: UNSAFE-2026-0025.
unsafe impl FrameProvider for NullFrameProvider {
    fn alloc_frame(&mut self) -> Option<PhysFrame> {
        None
    }
}

/// Compute the per-level index for `va` at the level whose VA-bit
/// shift is `shift` (39 for L0, 30 for L1, 21 for L2, 12 for L3).
const fn va_index(va: VirtAddr, shift: u32) -> usize {
    (((va.0 as u64) >> shift) & VA_INDEX_MASK) as usize
}

#[derive(Clone, Copy)]
enum Walk {
    MapAllocating,
    MapExisting,
    Unmap(Option<PhysFrame>),
    Translate,
}

/// Walk the L0 → L1 → L2 → L3 path for `va`, then either install a
/// page descriptor or clear the existing one.
/// Returns the leaf physical frame on the
/// unmap path; returns `pa` on the map path (carried for symmetry but
/// the caller already has it).
///
/// # Safety
///
/// - `root` must be a valid `VMSAv8` root translation-table frame, in
///   the sense pinned by [`Mmu::create_address_space`]'s safety
///   contract (zero-initialised, exclusively-owned, with valid table
///   descriptors at every populated slot reached by this walk).
/// - The frames at every level reachable from `root` must be exclusively
///   owned by this address space for the duration of the call.
///   Exclude competing edits and software readers through unpublished
///   boot ownership or the closed ADR-0054 grant. Never allocate a
///   new path under an installed shared root.
/// - `frames` must supply page-aligned frames the caller has the right
///   to plumb into `root`'s table chain.
///
/// Audit: UNSAFE-2026-0025.
unsafe fn walk_and_install_leaf(
    root: PhysFrame,
    va: VirtAddr,
    pa: PhysFrame,
    flags: MappingFlags,
    frames: &mut dyn FrameProvider,
    walk: Walk,
) -> Result<PhysFrame, MmuError> {
    let l0_idx = va_index(va, VA_L0_SHIFT);
    let l1_idx = va_index(va, VA_L1_SHIFT);
    let l2_idx = va_index(va, VA_L2_SHIFT);
    let l3_idx = va_index(va, VA_L3_SHIFT);

    // SAFETY: `root` is a valid root table frame per the function's
    // safety contract; `l0_idx < ENTRIES_PER_TABLE` by `& 0x1FF`
    // construction. Audit: UNSAFE-2026-0025.
    let l1_table = unsafe { walk_or_alloc_table(root, l0_idx, frames, walk)? };

    // SAFETY: `l1_table` is a valid table frame just installed (or
    // discovered) at L0[l0_idx]. Audit: UNSAFE-2026-0025.
    let l2_table = unsafe { walk_or_alloc_table(l1_table, l1_idx, frames, walk)? };

    // SAFETY: `l2_table` is a valid table frame at L1[l1_idx].
    // Audit: UNSAFE-2026-0025.
    let l3_table = unsafe { walk_or_alloc_table(l2_table, l2_idx, frames, walk)? };

    // L3 leaf write or clear. The page-table frame is reached through the
    // high-half direct map (ADR-0033 / T-022) — `phys_to_kernel_va(pa)` — not
    // identity, since the kernel runs high post-migration.
    let l3_ptr = phys_to_kernel_va(l3_table.addr()).0 as *mut u64;

    // SAFETY: `l3_table` is a 4 KiB frame; `l3_idx < 512`; the offset
    // stays within the frame. Volatile access prevents the compiler
    // from reordering against the surrounding TLB invalidate (which
    // the `MapperFlush` token enforces at the call site). Audit:
    // UNSAFE-2026-0025.
    let leaf_slot = unsafe { l3_ptr.add(l3_idx) };

    if let Walk::Unmap(expected) = walk {
        // SAFETY: `leaf_slot` is in-bounds; the read returns the
        // current descriptor. Audit: UNSAFE-2026-0025.
        let existing = unsafe { core::ptr::read_volatile(leaf_slot) };
        if (existing & (DESC_VALID_BIT | DESC_TABLE_OR_PAGE_BIT))
            != (DESC_VALID_BIT | DESC_TABLE_OR_PAGE_BIT)
        {
            return Err(MmuError::NotMapped);
        }
        let leaf_pa = existing & PAGE_OA_MASK_L3;
        let leaf_frame = PhysFrame::from_aligned(PhysAddr(leaf_pa as usize))
            .ok_or(MmuError::MisalignedAddress)?;
        if expected.is_some_and(|frame| frame != leaf_frame) {
            return Err(MmuError::ProtectedTable);
        }
        // SAFETY: clearing the descriptor invalidates it (bit 0 = 0);
        // a subsequent translation walk through this VA will fault.
        // The caller is responsible for the per-VA TLB invalidate
        // via the returned `MapperFlush`. Audit: UNSAFE-2026-0025.
        unsafe { core::ptr::write_volatile(leaf_slot, 0) };
        Ok(leaf_frame)
    } else {
        // SAFETY: `leaf_slot` is in-bounds; the read returns the
        // current descriptor. Audit: UNSAFE-2026-0025.
        let existing = unsafe { core::ptr::read_volatile(leaf_slot) };
        if (existing & DESC_VALID_BIT) != 0 {
            return Err(MmuError::AlreadyMapped);
        }
        let bits = flags_to_descriptor_bits(flags);
        let descriptor = page_descriptor(pa.as_usize() as u64, bits);
        // SAFETY: descriptor is the encoded L3 page entry per
        // `tyrne_hal::mmu::vmsav8::page_descriptor` (host-tested).
        // Audit: UNSAFE-2026-0025.
        unsafe { core::ptr::write_volatile(leaf_slot, descriptor) };
        Ok(pa)
    }
}

/// Walk one level of the page-table tree: read the descriptor at
/// `parent_table[idx]`. If it points at a next-level table, return
/// that frame. Otherwise:
///   - For a read or removal, return `MmuError::NotMapped`.
///   - For an edit limited to existing tables, return `MmuError::ProtectedTable`.
///   - For an allocating map, install a fresh zeroed frame from `frames`.
///
/// # Safety
///
/// `parent_table` must be a valid table frame and `idx` must be less
/// than [`ENTRIES_PER_TABLE`]. Any frame returned by `frames` must
/// satisfy the [`FrameProvider`] contract and be accessible via the
/// kernel direct map. Keep an immutable tree or a read lease on
/// non-allocating reads. The allocating path requires sole unpublished
/// ownership. Audit: UNSAFE-2026-0025.
unsafe fn walk_or_alloc_table(
    parent_table: PhysFrame,
    idx: usize,
    frames: &mut dyn FrameProvider,
    walk: Walk,
) -> Result<PhysFrame, MmuError> {
    debug_assert!(idx < ENTRIES_PER_TABLE);

    // Reached through the high-half direct map (ADR-0033 / T-022), not
    // identity — the kernel runs high post-migration.
    let parent_ptr = phys_to_kernel_va(parent_table.addr()).0 as *mut u64;
    // SAFETY: `parent_table` is a 4 KiB frame; `idx < 512`. Audit:
    // UNSAFE-2026-0025.
    let slot_ptr = unsafe { parent_ptr.add(idx) };
    // SAFETY: in-bounds read. Audit: UNSAFE-2026-0025.
    let existing = unsafe { core::ptr::read_volatile(slot_ptr) };

    if (existing & DESC_VALID_BIT) != 0 {
        // Existing entry at L0/L1/L2. Two shapes are possible:
        //   - Table descriptor (valid + table bit set) — walk into it.
        //   - Block descriptor (valid + table bit clear) — the v1
        //     bootstrap pre-mapped this region as a 2 MiB block (or
        //     larger at L0/L1). Splitting the block into 4 KiB pages
        //     is deferred to B3+ per T-016 §Out of scope.
        //     `map` into a block returns `AlreadyMapped` (the
        //     4 KiB region is structurally occupied).
        //     `unmap` returns `BlockMapped` — it is semantically asking
        //     to remove a sub-block page, which needs block-splitting;
        //     using `AlreadyMapped` for unmap would be misleading.
        let is_table = (existing & DESC_TABLE_OR_PAGE_BIT) != 0;
        if !is_table {
            return Err(if matches!(walk, Walk::Unmap(_) | Walk::Translate) {
                MmuError::BlockMapped
            } else {
                MmuError::AlreadyMapped
            });
        }
        let next_pa = existing & TABLE_NLA_MASK;
        return PhysFrame::from_aligned(PhysAddr(next_pa as usize))
            .ok_or(MmuError::MisalignedAddress);
    }

    // No existing entry.
    match walk {
        Walk::MapAllocating => {}
        Walk::MapExisting => return Err(MmuError::ProtectedTable),
        Walk::Unmap(_) | Walk::Translate => return Err(MmuError::NotMapped),
    }

    // Allocate a fresh table.
    let new_table = frames.alloc_frame().ok_or(MmuError::OutOfFrames)?;

    if bootstrap_table(new_table) {
        return Err(MmuError::ProtectedTable);
    }
    let descriptor = table_descriptor(new_table.as_usize() as u64);
    // SAFETY: slot_ptr is an in-bounds parent descriptor slot. The
    // unsafe FrameProvider implementation transfers this initialized,
    // aligned, exclusive page to the address space. Scanning it for
    // zeros first would already require these guarantees.
    // Audit: UNSAFE-2026-0025.
    unsafe { core::ptr::write_volatile(slot_ptr, descriptor) };

    Ok(new_table)
}
