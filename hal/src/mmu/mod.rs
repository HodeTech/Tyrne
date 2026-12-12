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
/// to the **low 4 GiB** of PA. `phys_to_kernel_va(pa)` rejects addresses
/// outside that window, and the `kernel_entry` migration mask
/// (`OFFSET | (addr & 0xFFFF_FFFF)`) assumes the kernel image PA is below 4 GiB. A future BSP with > 4 GiB RAM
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
pub const fn phys_to_kernel_va(pa: PhysAddr) -> VirtAddr {
    // On the kernel build (OFFSET != 0) the direct map covers only the low
    // 4 GiB of PA; catch an out-of-window PA early. On host builds (OFFSET == 0,
    // identity) the check short-circuits — any host address is valid. Hard
    // `assert!` (not `debug_assert!`): a wrapped out-of-window PA would be a
    // wild pointer, so we fail-stop in release too (CLAUDE.md #1 — conservative;
    // the check is a single predictable branch on a value that cannot occur in
    // v1, and also rejects an out-of-window arg at const-eval time).
    assert!(
        KERNEL_HIGH_HALF_OFFSET == 0 || pa.0 < 0x1_0000_0000,
        "phys_to_kernel_va: PA outside the low-4 GiB high-half direct map",
    );
    VirtAddr(KERNEL_HIGH_HALF_OFFSET.wrapping_add(pa.0))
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
pub const fn kernel_va_to_phys(va: VirtAddr) -> PhysAddr {
    // On the kernel build (OFFSET != 0) `va` must be a high-half direct-map VA
    // whose recovered PA lands in the low 4 GiB; the `wrapping_sub` catches both
    // a below-window VA (wraps high) and an above-window VA. On host builds
    // (OFFSET == 0) the check short-circuits. (`wrapping_sub` rather than a
    // `va >= OFFSET` compare avoids `clippy::absurd_extreme_comparisons` when
    // OFFSET is 0 on host.) Hard `assert!` (fires in release too) so a wrapped
    // out-of-window VA fail-stops rather than becoming a wild pointer (CLAUDE.md
    // #1; mirrors `phys_to_kernel_va`).
    let pa = va.0.wrapping_sub(KERNEL_HIGH_HALF_OFFSET);
    assert!(
        KERNEL_HIGH_HALF_OFFSET == 0 || pa < 0x1_0000_0000,
        "kernel_va_to_phys: VA outside the high-half direct-map window",
    );
    PhysAddr(pa)
}

/// A virtual address.
///
/// The underlying integer is exposed as a `pub` field so call sites can
/// perform the arithmetic they need; the newtype provides type-distinct
/// signatures at the [`Mmu`] surface.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct VirtAddr(pub usize);

impl VirtAddr {
    /// Add a byte offset, returning `None` on address overflow.
    #[must_use]
    #[inline]
    pub const fn checked_add(self, bytes: usize) -> Option<Self> {
        match self.0.checked_add(bytes) {
            Some(addr) => Some(Self(addr)),
            None => None,
        }
    }

    /// Add a byte offset modulo the address width.
    #[must_use]
    #[inline]
    pub const fn wrapping_add(self, bytes: usize) -> Self {
        Self(self.0.wrapping_add(bytes))
    }

    /// Round up to the next aligned address, keeping an aligned address intact.
    ///
    /// # Panics
    ///
    /// Panics if `alignment` is zero or not a power of two, or if the
    /// rounded address exceeds `usize::MAX`.
    #[must_use]
    #[inline]
    pub const fn align_up(self, alignment: usize) -> Self {
        Self(align_address_up(self.0, alignment))
    }

    /// Check alignment. Zero and non-power-of-two alignments return false.
    #[must_use]
    #[inline]
    pub const fn is_aligned_to(self, alignment: usize) -> bool {
        alignment.is_power_of_two() && self.0.is_multiple_of(alignment)
    }
}

/// A physical address.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct PhysAddr(pub usize);

impl PhysAddr {
    /// Add a byte offset, returning `None` on address overflow.
    #[must_use]
    #[inline]
    pub const fn checked_add(self, bytes: usize) -> Option<Self> {
        match self.0.checked_add(bytes) {
            Some(addr) => Some(Self(addr)),
            None => None,
        }
    }

    /// Add a byte offset modulo the address width.
    #[must_use]
    #[inline]
    pub const fn wrapping_add(self, bytes: usize) -> Self {
        Self(self.0.wrapping_add(bytes))
    }

    /// Round up to the next aligned address, keeping an aligned address intact.
    ///
    /// # Panics
    ///
    /// Panics if `alignment` is zero or not a power of two, or if the
    /// rounded address exceeds `usize::MAX`.
    #[must_use]
    #[inline]
    pub const fn align_up(self, alignment: usize) -> Self {
        Self(align_address_up(self.0, alignment))
    }

    /// Check alignment. Zero and non-power-of-two alignments return false.
    #[must_use]
    #[inline]
    pub const fn is_aligned_to(self, alignment: usize) -> bool {
        alignment.is_power_of_two() && self.0.is_multiple_of(alignment)
    }
}

const fn align_address_up(addr: usize, alignment: usize) -> usize {
    assert!(
        alignment.is_power_of_two(),
        "alignment must be a nonzero power of two"
    );
    let mask = alignment.wrapping_sub(1);
    let upper = addr.wrapping_add(mask);
    assert!(upper >= addr, "aligned address exceeds usize::MAX");
    upper & !mask
}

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
/// Its bitwise operations are shared with the kernel rights type through
/// a local macro. See [ADR-0009 revision notes][mmu-flags-decision].
///
/// [mmu-flags-decision]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md#revision-notes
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
}

crate::u32_flag_operations!(MappingFlags);

/// Error returned by [`Mmu`] operations.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MmuError {
    /// The requested access falls outside the driver's table or backing authority.
    ///
    /// Examples include edits to a frozen tree, walking an isolated root
    /// without a current lease, aliasing reserved tables and changing a
    /// shared leaf or path outside the permitted inventory.
    ProtectedTable,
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
    /// The virtual or physical address exceeds the implementation's configured range.
    AddressOutOfRange,
}

/// Callback by which [`Mmu::map`] obtains frames for intermediate translation
/// tables when a mapping crosses an empty higher-level slot.
///
/// The kernel owns physical-frame allocation. The MMU never calls out to a
/// global allocator; it only pulls frames from the provider the caller
/// hands it.
///
/// # Safety
///
/// Each successful allocation transfers exclusive ownership of one
/// page-aligned, fully zero-initialized frame. It must have valid backing
/// accessible to the consuming MMU for as long as the allocation is live.
///
/// A frame installed as an intermediate table belongs to the receiving
/// address space until destruction. The provider must neither access
/// transferred frames nor issue an outstanding allocation a second time.
/// `None` transfers no ownership. See [ADR-0047][adr-0047].
///
/// [adr-0047]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0047-frame-provider-ownership-contract.md
// SAFETY: the implementation guarantees ownership and initialization for
// every returned frame. Arithmetic checks or inspecting a numeric frame
// cannot prove the validity of its backing. Audit: UNSAFE-2026-0025.
pub unsafe trait FrameProvider {
    /// Allocate a zero-initialized [`PhysFrame`].
    ///
    /// Returns `None` if no frame is available. The MMU will propagate this
    /// as [`MmuError::OutOfFrames`].
    fn alloc_frame(&mut self) -> Option<PhysFrame>;
}

/// Pending TLB invalidation with at least local scope returned by [`Mmu::map`] and [`Mmu::unmap`].
///
/// The token carries the changed VA and the root frame of the live target
/// address space, or requires full invalidation by the issuing driver. Use [`Self::flush`]
/// with the minting MMU and that target before releasing or reusing its
/// root. Root equality identifies a live
/// translation context within one MMU instance. The check relies on the caller
/// keeping that instance and context alive.
///
/// The kernel uses ASID 0 for all roots in v1. The root check guards the
/// software association, and the hardware invalidation operates on the
/// current core in the shared ASID at minimum. A shared mapping requires
/// the minting driver to cover every potential user, including for a
/// full sweep after ignored tokens. See [ADR-0009][adr-0009].
///
/// `#[must_use]` catches accidental unused results. Explicit deferral via
/// [`Self::ignore`] requires a subsequent full invalidation.
///
/// [adr-0009]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md
#[must_use = "flush with the live target or include this mutation in a full invalidation"]
#[derive(Debug, Eq, PartialEq)]
pub struct MapperFlush {
    va: VirtAddr,
    root: PhysAddr,
}

impl MapperFlush {
    // An aligned PhysFrame, including physical zero, cannot match this.
    const UNBOUND_ROOT: PhysAddr = PhysAddr(1);

    /// Mint a token after a successful mapping change at `va` in `root`.
    ///
    /// Public so BSP implementations in other crates can mint tokens.
    pub const fn new(va: VirtAddr, root: PhysFrame) -> Self {
        Self {
            va,
            root: root.addr(),
        }
    }

    /// Mint a token that must be discharged by a full invalidation with the minting driver.
    pub const fn requiring_full_invalidation(va: VirtAddr) -> Self {
        Self {
            va,
            root: Self::UNBOUND_ROOT,
        }
    }

    /// Return the virtual address this token covers.
    #[must_use]
    pub const fn virt_addr(&self) -> VirtAddr {
        self.va
    }

    /// Invalidate the recorded VA in the issuing driver’s scope if the target matches.
    ///
    /// # Errors
    ///
    /// If the root differs or the token requires full invalidation, return
    /// it without issuing an invalidation. A root-bound token can be retried
    /// with the original target.
    pub fn flush<M: Mmu + ?Sized>(self, mmu: &M, target: &M::AddressSpace) -> Result<(), Self> {
        if self.root != mmu.address_space_root(target).addr() {
            return Err(self);
        }
        mmu.invalidate_tlb_address(self.va);
        Ok(())
    }

    /// Discharge the token without issuing a per-address invalidation.
    ///
    /// The caller must cover the recorded mutation with
    /// [`Mmu::invalidate_tlb_all`] before relying on updated translations.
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
/// See [`docs/architecture/hal.md`] and [ADR-0009] for the 4 KiB
/// mapping and local completion contract. A driver may strengthen
/// completion for a bounded shared domain, as in ADR-0054.
/// Implementations specify validation order where more than one error
/// can apply. Protected operations fail before any unauthorized walk.
///
/// `Mmu` uses an associated `AddressSpace` type because BSPs have genuinely
/// different in-memory representations (`VMSAv8` vs. future `Sv39`). Kernel
/// code that needs mapping operations is generic over `<M: Mmu>`; the
/// `activate` and `invalidate_tlb_*` methods can still be invoked through
/// `&dyn Mmu` via casting a concrete reference, but `map` / `unmap` require
/// the concrete type.
///
/// `map` and `unmap` return a typed [`MapperFlush`] token that the caller
/// must discharge via `.flush(mmu, target)` or `.ignore()` — see
/// [ADR-0027 §Decision outcome (c)][adr-0027] for the rationale and
/// [ADR-0009 §Revision notes][adr-0009-rev] for the additive-extension
/// record.
///
/// # Safety
///
/// Implementations must preserve the identity of each live root and faithfully
/// report a leaf's frame and supported flags. A successful map installs the given leaf
/// and a failed map leaves the old leaf and caller's ownership intact.
/// Unmap success removes the matching leaf and returns its actual frame.
/// Each returned token identifies the changed VA and the live target root,
/// or requires a full invalidation. Invalidation must complete for the
/// documented scope before return. A domain which permits shared
/// live edits must additionally exclude conflicting software accesses
/// through the last dereference, drain translations on all participants
/// and synchronize completion before reopening or reclaiming storage.
/// Root identity and a local flush alone cannot establish this.
///
/// `Send + Sync` permits sharing the driver. It does not grant edit
/// authority. Copies of a root identity can refer to the same storage.
/// Serialize changes to each tree, including through every such alias.
/// Exclude software readers during edits and retain the tree across
/// activation and the full walk. An implementation must enforce these
/// requirements internally or through its construction invariants.
///
/// Numeric frame values describe mappings. Callers that dereference a frame
/// separately prove the backing and access are valid. Host fakes may model
/// identities, leaf changes and invalidation without accessing backing memory
/// or hardware. See [ADR-0047][adr-0047].
///
/// [adr-0047]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0047-frame-provider-ownership-contract.md
/// [ADR-0009]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md
/// [adr-0027]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0027-kernel-virtual-memory-layout.md
/// [adr-0009-rev]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md#revision-notes
// SAFETY: generic consumers rely on the implementer's leaf and invalidation
// guarantees when reclaiming physical pages. Neither root comparison nor
// alignment checks can establish those effects. Audit: UNSAFE-2026-0025.
pub unsafe trait Mmu: Send + Sync {
    /// Per-BSP address-space structure.
    type AddressSpace: Send;

    /// Construct a new address space rooted at the given physical frame.
    ///
    /// # Safety
    ///
    /// `root` must be a [`PAGE_SIZE`]-sized physical frame that is
    /// exclusively owned by the caller for the lifetime of the resulting
    /// address space, and zero-initialized. Retirement must end all access,
    /// including activation, walks and stale copies, before backing reuse.
    /// For a software implementation
    /// that explicitly supports opaque roots and never accesses them as
    /// memory, the caller may use a distinct synthetic root identity.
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
    /// discharge via [`MapperFlush::flush`] against this address space or
    /// [`MapperFlush::ignore`] followed by [`Self::invalidate_tlb_all`].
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
    ///    `pa` and may return it to its allocator under that allocator's
    ///    reclamation contract, or install it at a different `va`.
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
    /// Kernel callers (e.g.
    /// [`crate::Mmu::map`][Self::map]-routing wrappers in
    /// `tyrne-kernel`'s `task_loader::load_image` rollback path) rely
    /// on **(2)** to free the failing iteration's leaf frame without
    /// aliasing risk. A BSP impl that violates (2) — for example by
    /// writing the leaf descriptor before checking flag validity —
    /// would create undefined behaviour through safe code (the
    /// rollback path `pmm.free_frame(pa)` would alias a still-mapped
    /// frame). The implementation must satisfy (2).
    ///
    /// # Errors
    ///
    /// - [`MmuError::ProtectedTable`] if the driver cannot edit the tree, the
    ///   request aliases a reserved table or the edit would extend a fixed
    ///   table inventory.
    /// - [`MmuError::AlreadyMapped`] if `va` already has a mapping. Note
    ///   that a `va` falling inside an existing large block (e.g. a 2 MiB
    ///   block at L1/L2 from the bootstrap mapping) also returns
    ///   `AlreadyMapped` on `map` — **not** [`MmuError::BlockMapped`]:
    ///   the requested 4 KiB slot is structurally occupied, and
    ///   block-split is deferred to B3+. (`unmap` *does* distinguish the
    ///   block case as `BlockMapped`; the asymmetry is deliberate.)
    /// - [`MmuError::MisalignedAddress`] if `va` is not
    ///   [`PAGE_SIZE`]-aligned.
    /// - [`MmuError::AddressOutOfRange`] if `va` or `pa` exceeds a limit
    ///   configured by the implementation for the requested mapping.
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
    /// virtual address and root.
    ///
    /// The caller must discharge the token per the same discipline as
    /// [`Self::map`] before reusing the returned frame.
    ///
    /// # Errors
    ///
    /// - [`MmuError::ProtectedTable`] if the driver cannot edit the tree or
    ///   the current backing differs from the permitted frame.
    /// - [`MmuError::NotMapped`] if `va` has no mapping.
    /// - [`MmuError::MisalignedAddress`] if `va` is not
    ///   [`PAGE_SIZE`]-aligned.
    /// - [`MmuError::AddressOutOfRange`] if `va` exceeds the
    ///   virtual address range of the implementation.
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
    /// - [`MmuError::ProtectedTable`] if an isolated tree requires read
    ///   authority that the driver does not hold.
    /// - [`MmuError::NotMapped`] if no valid leaf descriptor covers `va`.
    /// - [`MmuError::AddressOutOfRange`] if `va` exceeds the
    ///   virtual address range of the implementation.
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

    /// Invalidate any TLB entry covering `va` on at least the current core.
    fn invalidate_tlb_address(&self, va: VirtAddr);

    /// Invalidate every TLB entry in scope, including the current core.
    fn invalidate_tlb_all(&self);
}

#[cfg(test)]
mod address_tests {
    extern crate std;

    use super::{kernel_va_to_phys, phys_to_kernel_va, PhysAddr, VirtAddr, PAGE_SIZE};

    #[test]
    fn address_addition_checks_or_wraps_at_width_boundary() {
        assert_eq!(
            PhysAddr(0).checked_add(PAGE_SIZE - 1),
            Some(PhysAddr(PAGE_SIZE - 1))
        );
        assert_eq!(
            VirtAddr(0).checked_add(PAGE_SIZE - 1),
            Some(VirtAddr(PAGE_SIZE - 1))
        );
        assert_eq!(
            PhysAddr(usize::MAX).checked_add(0),
            Some(PhysAddr(usize::MAX))
        );
        assert_eq!(
            VirtAddr(usize::MAX).checked_add(0),
            Some(VirtAddr(usize::MAX))
        );
        assert_eq!(PhysAddr(usize::MAX).checked_add(1), None);
        assert_eq!(VirtAddr(usize::MAX).checked_add(1), None);
        assert_eq!(PhysAddr(usize::MAX).wrapping_add(1), PhysAddr(0));
        assert_eq!(VirtAddr(usize::MAX).wrapping_add(1), VirtAddr(0));
    }

    #[test]
    fn alignment_handles_zero_last_bytes_and_unit_alignment() {
        for (value, alignment, expected) in [
            (0, PAGE_SIZE, 0),
            (PAGE_SIZE - 1, PAGE_SIZE, PAGE_SIZE),
            (PAGE_SIZE, PAGE_SIZE, PAGE_SIZE),
            (usize::MAX, 1, usize::MAX),
            (
                usize::MAX & !(PAGE_SIZE - 1),
                PAGE_SIZE,
                usize::MAX & !(PAGE_SIZE - 1),
            ),
        ] {
            assert_eq!(PhysAddr(value).align_up(alignment), PhysAddr(expected));
            assert_eq!(VirtAddr(value).align_up(alignment), VirtAddr(expected));
            assert_eq!(PhysAddr(value).is_aligned_to(alignment), value == expected);
            assert_eq!(VirtAddr(value).is_aligned_to(alignment), value == expected);
        }
        for invalid in [0, 3] {
            assert!(!PhysAddr(0).is_aligned_to(invalid));
            assert!(!VirtAddr(0).is_aligned_to(invalid));
            assert!(std::panic::catch_unwind(|| PhysAddr(0).align_up(invalid)).is_err());
            assert!(std::panic::catch_unwind(|| VirtAddr(0).align_up(invalid)).is_err());
        }
        assert!(std::panic::catch_unwind(|| PhysAddr(usize::MAX).align_up(PAGE_SIZE)).is_err());
        assert!(std::panic::catch_unwind(|| VirtAddr(usize::MAX).align_up(PAGE_SIZE)).is_err());
    }

    #[test]
    fn typed_direct_map_round_trips_host_addresses() {
        for value in [0, PAGE_SIZE - 1, usize::MAX] {
            let va: VirtAddr = phys_to_kernel_va(PhysAddr(value));
            assert_eq!(va, VirtAddr(value));
            assert_eq!(kernel_va_to_phys(va), PhysAddr(value));
        }
    }
}

#[cfg(test)]
mod mapping_flags_tests {
    use super::MappingFlags;

    #[test]
    fn mapping_flags_operations_preserve_known_and_unknown_bits() {
        let unknown = MappingFlags::from_raw(1 << 31);
        let user = MappingFlags::USER;
        let write = MappingFlags::WRITE;
        let all = user.union(write).union(unknown);

        assert_eq!(all, user | write | unknown);
        assert_eq!(all.intersection(user), user);
        assert_eq!(all & unknown, unknown);
        assert_eq!(all.difference(user), write | unknown);
        assert!(all.contains(user | write | unknown));
        assert!(!user.contains(write));
        assert!(user.contains(MappingFlags::empty()));
        assert!(!unknown.is_empty());
        assert!(MappingFlags::default().is_empty());
        assert!(MappingFlags::EMPTY.is_empty());

        let mut combined = user;
        combined |= unknown;
        assert_eq!(combined.raw(), user.raw() | (1 << 31));
        assert_eq!(MappingFlags::from_raw(combined.raw()), combined);
    }
}
