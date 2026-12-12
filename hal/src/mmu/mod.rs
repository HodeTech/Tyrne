//! Memory management unit interaction.
//!
//! See [ADR-0009] for the v1 scope and the list of deferred capabilities.
//!
//! Pure descriptor-encoding arithmetic for the aarch64 `VMSAv8` page-table
//! format lives in the [`vmsav8`] submodule — host-testable const fn
//! helpers used by every aarch64 BSP that implements [`Mmu`]. See
//! [ADR-0009 §Revision notes][adr-0009-rev] for the additive-extension
//! record.
//!
//! [ADR-0009]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md
//! [adr-0009-rev]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md#revision-notes

pub mod vmsav8;

use core::ops::{BitAnd, BitOr, BitOrAssign};

/// Page size used by the MMU.
///
/// Fixed at 4 KiB in v1. Huge-page support is deferred to a later ADR.
pub const PAGE_SIZE: usize = 4096;

/// Virtual-address offset of the kernel's high-half direct map of physical
/// memory ([ADR-0033]).
///
/// After the boot-time high-half migration the kernel runs entirely in the
/// `TTBR1_EL1` high half (`VA[55] = 1`, `T1SZ = 16`). Physical memory is
/// reachable through a single linear **direct map** at this offset:
///
/// ```text
/// kernel_VA(pa) = KERNEL_HIGH_HALF_OFFSET + pa
/// ```
///
/// This one offset serves **both** roles [ADR-0033 §Dependency chain step
/// 2][adr-0033-dep] names — the kernel-image *link* offset (the image is
/// linked at `KERNEL_HIGH_HALF_OFFSET + KERNEL_IMAGE_PHYS_BASE`) and the
/// *physmap*/direct-map offset (any frame's kernel VA). They coincide for
/// every in-image address because the image PA range is a subset of the
/// direct-mapped PA range, so "using the wrong offset at a site" is
/// impossible by construction (the value is identical). Device-MMIO PAs
/// (below the RAM base) are covered by the same linear map.
///
/// `0xFFFF_FFFF_0000_0000` places PA `0` at the base of the top 4 GiB of
/// the 64-bit VA space; the QEMU virt PA range (`0x0000_0000 ..
/// 0x4800_0000`, well under 4 GiB) maps without overflow and every result
/// has `VA[55] = 1`, so the `TTBR1_EL1` walker serves it. The boot-time
/// migration ([`bsp-qemu-virt/linker.ld`] + `kernel_entry`) uses the same
/// value; the BSP carries a compile-time `assert!` pinning the two in sync.
///
/// **Forward limit (Pi 4 / large images).** This offset bounds the direct map
/// to the **low 4 GiB** of PA — `phys_to_kernel_va(pa)` for `pa ≥ 4 GiB` wraps
/// — and the `kernel_entry` migration mask (`OFFSET | (addr & 0xFFFF_FFFF)`)
/// assumes the kernel image PA is below 4 GiB. A future BSP with > 4 GiB RAM
/// or peripherals above 4 GiB (e.g. the Raspberry Pi 4) needs a different
/// offset **and** a revisited mask before this pattern is carried over.
///
/// **Host builds (`cfg(not(all(target_arch = "aarch64", target_os = "none")))`)
/// define the offset as `0`** — there is no MMU or high-half on the test harness, so
/// [`phys_to_kernel_va`] / [`kernel_va_to_phys`] are the identity there and
/// the kernel-crate host tests (PMM frame zero-fill, `phys_frame_kernel_ptr`)
/// deref their real host-backed "frames" unchanged. Only the aarch64 kernel
/// build carries the real high-half offset.
///
/// The discriminator is `all(target_arch = "aarch64", target_os = "none")` —
/// the **kernel build**, matching the established idiom at
/// [`crate::cpu`]'s `cntfrq` reader — **not** bare `target_arch = "aarch64"`,
/// which would also be true on an aarch64 *host* (e.g. Apple Silicon) and
/// would make `cargo test` / Miri deref `phys_to_kernel_va(real_host_ptr)`
/// into wild memory in the PMM / `phys_frame_kernel_ptr` host tests.
///
/// [ADR-0033]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0033-kernel-high-half-migration.md
/// [adr-0033-dep]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0033-kernel-high-half-migration.md#dependency-chain
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
pub const KERNEL_HIGH_HALF_OFFSET: usize = 0xFFFF_FFFF_0000_0000;

/// Host-build identity offset — see the kernel-build [`KERNEL_HIGH_HALF_OFFSET`]
/// for the rationale (no MMU/high-half on the test harness; identity keeps the
/// host tests' real-backed frames reachable, including on an aarch64 host).
#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
pub const KERNEL_HIGH_HALF_OFFSET: usize = 0;

/// Translate a physical address to its kernel high-half direct-map virtual
/// address (`KERNEL_HIGH_HALF_OFFSET + pa`).
///
/// The single helper every kernel/BSP site routes a physical-frame, page-
/// table, or MMIO-register dereference through once the kernel runs high
/// ([ADR-0033]). `wrapping_add` matches the kernel's
/// `arithmetic_side_effects` discipline; the QEMU virt PA range cannot
/// overflow the offset (see [`KERNEL_HIGH_HALF_OFFSET`]).
///
/// # Panics
///
/// On the kernel build (`KERNEL_HIGH_HALF_OFFSET != 0`), panics if `pa` falls
/// outside the low-4 GiB direct-map window — a wrapped result would be a wild
/// pointer, so the helper fail-stops in release too (CLAUDE.md #1). The
/// condition cannot occur in v1 (the QEMU virt PA range is well under 4 GiB);
/// the `assert!` guards a future BSP that wires a larger PA without first
/// revisiting the offset. On host builds (offset `0`, identity) it
/// short-circuits — any host address is valid.
///
/// [ADR-0033]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0033-kernel-high-half-migration.md
#[must_use]
#[inline]
pub const fn phys_to_kernel_va(pa: usize) -> usize {
    // On the kernel build (OFFSET != 0) the direct map covers only the low
    // 4 GiB of PA; catch an out-of-window PA early. On host builds (OFFSET == 0,
    // identity) the check short-circuits — any host address is valid. Hard
    // `assert!` (not `debug_assert!`): a wrapped out-of-window PA would be a
    // wild pointer, so we fail-stop in release too (CLAUDE.md #1 — conservative;
    // the check is a single predictable branch on a value that cannot occur in
    // v1, and also rejects an out-of-window arg at const-eval time).
    assert!(
        KERNEL_HIGH_HALF_OFFSET == 0 || pa < 0x1_0000_0000,
        "phys_to_kernel_va: PA outside the low-4 GiB high-half direct map",
    );
    KERNEL_HIGH_HALF_OFFSET.wrapping_add(pa)
}

/// Translate a kernel high-half direct-map virtual address back to its
/// physical address (`va - KERNEL_HIGH_HALF_OFFSET`) — the inverse of
/// [`phys_to_kernel_va`].
///
/// Used by the small number of post-migration sites that take a linker
/// symbol's address (`addr_of!(...)`, resolved HIGH while the kernel runs
/// high) but need the physical address — e.g. programming a `TTBR`, naming a
/// page-table root frame, or computing the kernel-image reserved range for
/// the PMM ([ADR-0033] §Negative — "the `addr_of!`-as-PA conflation must be
/// broken project-wide"). Only valid for direct-mapped high-half addresses;
/// `wrapping_sub` matches the kernel's `arithmetic_side_effects` discipline.
///
/// # Panics
///
/// On the kernel build, panics if `va` is not a high-half direct-map VA whose
/// recovered PA lands in the low 4 GiB — a wrapped result would be a wild
/// pointer, so the helper fail-stops in release too (CLAUDE.md #1; mirrors
/// [`phys_to_kernel_va`]). Cannot occur in v1. On host builds (offset `0`) it
/// short-circuits.
///
/// [ADR-0033]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0033-kernel-high-half-migration.md
#[must_use]
#[inline]
pub const fn kernel_va_to_phys(va: usize) -> usize {
    // On the kernel build (OFFSET != 0) `va` must be a high-half direct-map VA
    // whose recovered PA lands in the low 4 GiB; the `wrapping_sub` catches both
    // a below-window VA (wraps high) and an above-window VA. On host builds
    // (OFFSET == 0) the check short-circuits. (`wrapping_sub` rather than a
    // `va >= OFFSET` compare avoids `clippy::absurd_extreme_comparisons` when
    // OFFSET is 0 on host.) Hard `assert!` (fires in release too) so a wrapped
    // out-of-window VA fail-stops rather than becoming a wild pointer (CLAUDE.md
    // #1; mirrors `phys_to_kernel_va`).
    assert!(
        KERNEL_HIGH_HALF_OFFSET == 0 || va.wrapping_sub(KERNEL_HIGH_HALF_OFFSET) < 0x1_0000_0000,
        "kernel_va_to_phys: VA outside the high-half direct-map window",
    );
    va.wrapping_sub(KERNEL_HIGH_HALF_OFFSET)
}

/// A virtual address.
///
/// The underlying integer is exposed as a `pub` field so call sites can
/// perform the arithmetic they need; the newtype provides type-distinct
/// signatures at the [`Mmu`] surface.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct VirtAddr(pub usize);

/// A physical address.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct PhysAddr(pub usize);

/// A [`PAGE_SIZE`]-aligned physical address.
///
/// `PhysFrame` is the unit of physical memory the MMU works with: root
/// translation tables, intermediate tables, and user pages are all
/// `PhysFrame`s. The type cannot be constructed from an unaligned address
/// without going through [`PhysFrame::from_aligned`], which enforces the
/// alignment invariant.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct PhysFrame(PhysAddr);

impl PhysFrame {
    /// Construct a `PhysFrame` from a page-aligned physical address.
    ///
    /// Returns `None` if `addr` is not aligned to [`PAGE_SIZE`].
    #[must_use]
    pub const fn from_aligned(addr: PhysAddr) -> Option<Self> {
        if addr.0.is_multiple_of(PAGE_SIZE) {
            Some(Self(addr))
        } else {
            None
        }
    }

    /// Return the physical address at the base of this frame.
    #[must_use]
    pub const fn addr(self) -> PhysAddr {
        self.0
    }

    /// Return the frame's base address as a raw `usize`.
    #[must_use]
    pub const fn as_usize(self) -> usize {
        self.0 .0
    }
}

/// Access and attribute flags for a mapping installed via [`Mmu::map`].
///
/// v1 exposes five flags: [`Self::WRITE`], [`Self::EXECUTE`], [`Self::USER`],
/// [`Self::DEVICE`], [`Self::GLOBAL`]. Read permission is implicit (an
/// unreadable mapping is useless). Richer attributes (cache modes,
/// shareability domains, software-available bits) are deferred to a later
/// ADR.
///
/// `MappingFlags` is a hand-rolled bitfield rather than a `bitflags!` macro
/// to avoid taking an external dependency at this stage; that tradeoff is
/// revisited in ADR-0009's open questions.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub struct MappingFlags(u32);

impl MappingFlags {
    /// No flags set: kernel-only, read-only, normal-cached, non-global.
    pub const EMPTY: Self = Self(0);
    /// The mapping is writable.
    pub const WRITE: Self = Self(1 << 0);
    /// The mapping is executable.
    pub const EXECUTE: Self = Self(1 << 1);
    /// The mapping is accessible from unprivileged (user) mode.
    pub const USER: Self = Self(1 << 2);
    /// The mapping targets device memory rather than normal RAM.
    pub const DEVICE: Self = Self(1 << 3);
    /// The mapping is global (not scoped to the current ASID).
    pub const GLOBAL: Self = Self(1 << 4);

    /// Construct an empty flag set.
    #[must_use]
    pub const fn empty() -> Self {
        Self::EMPTY
    }

    /// Construct a flag set from raw bits.
    ///
    /// Callers should prefer combining the named constants; `from_raw`
    /// exists so BSP implementations can pass bits across ABI boundaries.
    ///
    /// **Unknown bits are accepted but ignored by design.** Only bits 0–4
    /// (the five named flags) carry meaning; any bit ≥ 5 is preserved in
    /// the raw value (and round-trips through [`Self::raw`]) but is
    /// silently dropped by every consumer that interprets flags — notably
    /// [`vmsav8::flags_to_descriptor_bits`], which consults the five named
    /// flags via [`Self::contains`] and never inspects higher bits. There
    /// is intentionally no validation here: `from_raw` is the ABI escape
    /// hatch, and the descriptor encoder is "locked-shut by default" so an
    /// unknown bit cannot grant permission. Callers that need to reject
    /// stray bits should mask against the five named constants first.
    #[must_use]
    pub const fn from_raw(bits: u32) -> Self {
        Self(bits)
    }

    /// Return the raw bit pattern.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Return `true` if every flag in `other` is set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Return the bitwise union of two flag sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Return the bitwise intersection of two flag sets.
    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// Return `self` with every flag in `other` cleared.
    #[must_use]
    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Return `true` if no flags are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for MappingFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl BitAnd for MappingFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        self.intersection(rhs)
    }
}

impl BitOrAssign for MappingFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = *self | rhs;
    }
}

/// Error returned by [`Mmu`] operations.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MmuError {
    /// The target virtual address is already mapped in this address space.
    AlreadyMapped,
    /// The target virtual address is not mapped in this address space.
    NotMapped,
    /// The provided address is not aligned as the operation requires.
    MisalignedAddress,
    /// A frame could not be obtained from the supplied [`FrameProvider`].
    OutOfFrames,
    /// The requested [`MappingFlags`] are invalid for this operation.
    InvalidFlags,
    /// The virtual address falls inside a large-block descriptor (e.g. a
    /// 2 MiB block at L1/L2 on `AArch64`). Page-granularity `map`/`unmap`
    /// inside a block requires block-splitting, which is deferred to B3+.
    /// Callers must not conflate this with [`AlreadyMapped`]: a
    /// [`BlockMapped`] region is large and may be only partially
    /// "mapped" at the requested 4 KiB granularity.
    ///
    /// [`AlreadyMapped`]: MmuError::AlreadyMapped
    /// [`BlockMapped`]: MmuError::BlockMapped
    BlockMapped,
}

/// Callback by which [`Mmu::map`] obtains frames for intermediate translation
/// tables when a mapping crosses an empty higher-level slot.
///
/// The kernel owns physical-frame allocation. The MMU never calls out to a
/// global allocator; it only pulls frames from the provider the caller
/// hands it.
pub trait FrameProvider {
    /// Allocate a zero-initialized [`PhysFrame`].
    ///
    /// Returns `None` if no frame is available. The MMU will propagate this
    /// as [`MmuError::OutOfFrames`].
    fn alloc_frame(&mut self) -> Option<PhysFrame>;
}

/// Typed flush token returned by [`Mmu::map`] and [`Mmu::unmap`].
///
/// `MapperFlush` carries the just-mutated [`VirtAddr`] and is decorated
/// `#[must_use]` so a caller that drops it without explicitly handling it
/// triggers a `unused_must_use` lint failure (denied workspace-wide). Two
/// methods discharge the token:
///
/// - [`MapperFlush::flush`] executes [`Mmu::invalidate_tlb_address`] for
///   the held address. Use this at single-mutation call sites.
/// - [`MapperFlush::ignore`] is a documented no-op; use it after a bulk
///   sequence of mutations that will be followed by a single
///   [`Mmu::invalidate_tlb_all`].
///
/// Forgetting both is a compile-time error. Mirrors the
/// `x86_64::structures::paging::MapperFlush` Rust ecosystem precedent;
/// see [ADR-0027 §Decision outcome (c)][adr-0027] and
/// [`docs/architecture/memory-management.md` §"The MapperFlush flush-token
/// discipline"][mm-doc] for the full rationale.
///
/// The token does not bind the minting [`Mmu`] instance **or the address
/// space it was minted for** — `flush` accepts any `Mmu` impl and the
/// token carries only a [`VirtAddr`]. v1 has a single `Mmu` instance and a
/// single address space, so the absence of an instance/AS-identity check
/// is harmless. This is a future-soundness cliff, not just a style note:
/// once more than one address space exists, flushing a token minted for
/// AS-A against AS-B would invalidate the wrong TLB entry, and nothing in
/// the type system prevents it. The multi-AS step (flagged in ADR-0027)
/// must add an AS/ASID discriminant to `MapperFlush` (e.g. a
/// `PhantomData` AS-id or a stored ASID) and make `flush` reject a
/// mismatch.
///
/// [adr-0027]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0027-kernel-virtual-memory-layout.md
/// [mm-doc]: https://github.com/HodeTech/Tyrne/blob/main/docs/architecture/memory-management.md
#[must_use = "MapperFlush carries a TLB-invalidation responsibility — \
              call .flush(mmu) to invalidate the per-address TLB entry, \
              or .ignore() if a bulk invalidate_tlb_all() will follow"]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct MapperFlush(VirtAddr);

impl MapperFlush {
    /// Mint a flush token for `va`.
    ///
    /// **Visibility note.** This constructor is `pub` (not `pub(crate)`)
    /// because BSP `Mmu` implementations (e.g.,
    /// `bsp-qemu-virt::QemuVirtMmu`) live in separate crates and must
    /// be able to mint tokens at every `Mmu::map` / `Mmu::unmap`
    /// return. The discipline that "kernel code never constructs
    /// tokens directly" is enforced **by convention**, not by
    /// visibility: kernel code receives tokens from `Mmu` calls and
    /// discharges them via [`Self::flush`] / [`Self::ignore`];
    /// constructing a `MapperFlush` directly outside an `Mmu`
    /// implementation is a code-smell that reviewers should reject.
    ///
    /// Soundness analysis: a misbehaving caller could mint extra
    /// tokens or never mint them, but cannot cause memory unsoundness
    /// — the token's only "power" is to call
    /// [`Mmu::invalidate_tlb_address`], which is a TLB hint, not a
    /// memory-safety operation. The 2026-05-09 PR #23 review-round
    /// Finding 5 + ADR-0027 §Decision outcome (c)'s "escape hatches
    /// are deliberate, documented, and rare" paragraph record this
    /// trade-off.
    pub const fn new(va: VirtAddr) -> Self {
        Self(va)
    }

    /// Return the virtual address this token covers.
    #[must_use]
    pub const fn virt_addr(self) -> VirtAddr {
        self.0
    }

    /// Discharge the token by invalidating the per-address TLB entry on
    /// `mmu`.
    ///
    /// Equivalent to `mmu.invalidate_tlb_address(self.virt_addr())`.
    pub fn flush<M: Mmu + ?Sized>(self, mmu: &M) {
        mmu.invalidate_tlb_address(self.0);
    }

    /// Discharge the token without issuing a per-address invalidate.
    ///
    /// Documented no-op for callers performing a bulk sequence of
    /// mutations followed by a single [`Mmu::invalidate_tlb_all`].
    /// The asymmetry between [`Self::flush`] and `ignore` is the
    /// discipline: forgetting both is a compile error; choosing `ignore`
    /// records the intent that a sweeping invalidate covers the work.
    #[inline(always)]
    #[allow(
        clippy::unused_self,
        reason = "consuming `self` is the entire point — it discharges the \
                  #[must_use] flush-token contract; converting to an \
                  associated function would defeat the lint discipline"
    )]
    pub fn ignore(self) {}
}

/// Memory management unit operations.
///
/// See [`docs/architecture/hal.md`] and [ADR-0009] for the v1 scope. In
/// particular: single page size (4 KiB), single-core TLB invalidation,
/// basic map / unmap / activate. Huge pages, per-page flag updates,
/// multi-core shootdown, translation-walk queries, and richer memory
/// typing are all future work.
///
/// `Mmu` uses an associated `AddressSpace` type because BSPs have genuinely
/// different in-memory representations (`VMSAv8` vs. future `Sv39`). Kernel
/// code that needs mapping operations is generic over `<M: Mmu>`; the
/// `activate` and `invalidate_tlb_*` methods can still be invoked through
/// `&dyn Mmu` via casting a concrete reference, but `map` / `unmap` require
/// the concrete type.
///
/// `map` and `unmap` return a typed [`MapperFlush`] token that the caller
/// must discharge via `.flush(mmu)` or `.ignore()` — see
/// [ADR-0027 §Decision outcome (c)][adr-0027] for the rationale and
/// [ADR-0009 §Revision notes][adr-0009-rev] for the additive-extension
/// record.
///
/// [ADR-0009]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md
/// [adr-0027]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0027-kernel-virtual-memory-layout.md
/// [adr-0009-rev]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md#revision-notes
pub trait Mmu: Send + Sync {
    /// Per-BSP address-space structure.
    type AddressSpace: Send;

    /// Construct a new address space rooted at the given physical frame.
    ///
    /// # Safety
    ///
    /// `root` must be a [`PAGE_SIZE`]-sized physical frame that is
    /// exclusively owned by the caller for the lifetime of the resulting
    /// address space, and zero-initialized.
    unsafe fn create_address_space(&self, root: PhysFrame) -> Self::AddressSpace;

    /// Return the root translation-table frame of the given address space.
    fn address_space_root(&self, as_: &Self::AddressSpace) -> PhysFrame;

    /// Activate the given address space on the current CPU core.
    fn activate(&self, as_: &Self::AddressSpace);

    /// Install a single-page mapping from `va` to `pa` with `flags`.
    ///
    /// If intermediate translation tables are needed, they are obtained
    /// from `frames`.
    ///
    /// On success, returns a [`MapperFlush`] token that the caller must
    /// discharge via `.flush(self)` (executes [`Self::invalidate_tlb_address`]
    /// for `va`) or `.ignore()` (documented no-op for bulk operations
    /// followed by a single [`Self::invalidate_tlb_all`]).
    ///
    /// # Failure semantics (load-bearing contract for `unsafe`-free callers)
    ///
    /// On every `Err` return, the implementation **must** guarantee:
    ///
    /// 1. **No mapping change at `va`.** The translation walk for `va`
    ///    returns the same result as before the call. This includes an
    ///    unmapped VA, an existing page mapping or a block descriptor.
    ///    If the walk finds an occupied VA, `map` returns
    ///    [`MmuError::AlreadyMapped`].
    /// 2. **`pa` is not consumed.** The caller retains ownership of
    ///    `pa` and may safely return it to its [`FrameProvider`] or
    ///    install it at a different `va` without risk of double-use.
    ///    BSP implementations achieve this by performing the leaf
    ///    descriptor write *after* every fallible step (intermediate
    ///    table allocation, descriptor decoding, alignment checks)
    ///    has succeeded.
    /// 3. **Intermediate frames pulled from `frames` are NOT promised
    ///    back to the caller on Err.** Intermediate L1/L2/L3 page-table
    ///    frames allocated mid-walk *may* be retained inside `as_`'s
    ///    translation tree and freed only when `as_` itself is
    ///    destroyed. This asymmetry is deliberate: leaf-frame
    ///    ownership is caller-tracked (so the safe-API rollback path
    ///    can return `pa` to PMM); intermediate-frame ownership is
    ///    AS-internal (the BSP walker may legitimately keep partial
    ///    state for retry).
    ///
    /// Safe kernel callers (e.g.
    /// [`crate::Mmu::map`][Self::map]-routing wrappers in
    /// `tyrne-kernel`'s `task_loader::load_image` rollback path) rely
    /// on **(2)** to free the failing iteration's leaf frame without
    /// aliasing risk. A BSP impl that violates (2) — for example by
    /// writing the leaf descriptor before checking flag validity —
    /// would create undefined behaviour through safe code (the
    /// rollback path `pmm.free_frame(pa)` would alias a still-mapped
    /// frame). Per the [`Mmu`] trait's `unsafe`-free safety
    /// contract, satisfying (2) is the impl's responsibility, not the
    /// caller's.
    ///
    /// # Errors
    ///
    /// - [`MmuError::AlreadyMapped`] if `va` already has a mapping. Note
    ///   that a `va` falling inside an existing large block (e.g. a 2 MiB
    ///   block at L1/L2 from the bootstrap mapping) also returns
    ///   `AlreadyMapped` on `map` — **not** [`MmuError::BlockMapped`]:
    ///   the requested 4 KiB slot is structurally occupied, and
    ///   block-split is deferred to B3+. (`unmap` *does* distinguish the
    ///   block case as `BlockMapped`; the asymmetry is deliberate.)
    /// - [`MmuError::MisalignedAddress`] if `va` is not
    ///   [`PAGE_SIZE`]-aligned.
    /// - [`MmuError::OutOfFrames`] if an intermediate table needed a frame
    ///   and `frames` returned `None`. Per (3) above, intermediate
    ///   frames already pulled from `frames` may have been installed
    ///   into `as_` and are not returned to the caller; `pa` itself
    ///   (the leaf frame) is unchanged per (2).
    /// - [`MmuError::InvalidFlags`] if `flags` requests an unrepresentable
    ///   combination. In v1 the only such case is any mapping with **both
    ///   [`MappingFlags::DEVICE`] and [`MappingFlags::EXECUTE`]** set,
    ///   because MMIO is never executable (ADR-0027 §Decision outcome (b);
    ///   `flags_to_descriptor_bits` forces `PXN = UXN = 1` for DEVICE).
    ///   Both shipped implementors reject exactly this combination.
    fn map(
        &self,
        as_: &mut Self::AddressSpace,
        va: VirtAddr,
        pa: PhysFrame,
        flags: MappingFlags,
        frames: &mut dyn FrameProvider,
    ) -> Result<MapperFlush, MmuError>;

    /// Remove the mapping at `va` and return the physical frame it covered
    /// paired with a [`MapperFlush`] token covering the just-removed
    /// virtual address.
    ///
    /// The caller must discharge the token via `.flush(self)` or
    /// `.ignore()` per the same discipline as [`Self::map`].
    ///
    /// # Errors
    ///
    /// - [`MmuError::NotMapped`] if `va` has no mapping.
    /// - [`MmuError::MisalignedAddress`] if `va` is not
    ///   [`PAGE_SIZE`]-aligned.
    /// - [`MmuError::BlockMapped`] if `va` falls inside a large-block
    ///   descriptor (e.g. a 2 MiB block at L1/L2 on `AArch64`).
    ///   Block-splitting is deferred to B3+; until then `unmap` cannot
    ///   express sub-block page-granularity removal.
    fn unmap(
        &self,
        as_: &mut Self::AddressSpace,
        va: VirtAddr,
    ) -> Result<(MapperFlush, PhysFrame), MmuError>;

    /// Resolve `va` through this address space's translation tables by a
    /// **read-only** walk, returning the page frame that backs it and the
    /// leaf mapping's [`MappingFlags`].
    ///
    /// This is the "translation walk query" deferred in
    /// [ADR-0009][adr-0009] §Open questions, added by [ADR-0038][adr-0038]
    /// now that B6 gate #1 (user-access translation) is its first caller:
    /// the syscall copy-user path resolves a user VA through the running
    /// task's own translation regime and confirms the leaf is
    /// [`MappingFlags::USER`]-accessible before dereferencing it (the
    /// confused-deputy defence). Unlike [`Self::map`] / [`Self::unmap`] it
    /// neither mutates the tables nor allocates frames, so it takes
    /// `&Self::AddressSpace` and no [`FrameProvider`].
    ///
    /// Returns the [`PAGE_SIZE`]-aligned [`PhysFrame`] *containing* `va`;
    /// the caller re-adds the in-page offset (`va.0 & (PAGE_SIZE - 1)`) to
    /// obtain the exact physical address.
    ///
    /// # Errors
    ///
    /// - [`MmuError::NotMapped`] if no valid leaf descriptor covers `va`.
    /// - [`MmuError::BlockMapped`] if `va` resolves through a large-block
    ///   descriptor: v1 `translate` serves only 4 KiB page leaves
    ///   (block-mapped regions — e.g. the bootstrap kernel map — are never
    ///   user-reachable, so a user buffer never legitimately resolves
    ///   through one).
    ///
    /// [adr-0009]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md
    /// [adr-0038]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0038-mmu-translate-and-user-access.md
    fn translate(
        &self,
        as_: &Self::AddressSpace,
        va: VirtAddr,
    ) -> Result<(PhysFrame, MappingFlags), MmuError>;

    /// Invalidate any TLB entry covering `va` on the current core.
    fn invalidate_tlb_address(&self, va: VirtAddr);

    /// Invalidate every TLB entry on the current core.
    fn invalidate_tlb_all(&self);
}
