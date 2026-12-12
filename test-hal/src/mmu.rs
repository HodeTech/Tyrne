//! Deterministic fake [`tyrne_hal::Mmu`] for host-side tests.

use std::collections::HashMap;
use std::sync::Mutex;
use tyrne_hal::{
    FrameProvider, MapperFlush, MappingFlags, Mmu, MmuError, PhysAddr, PhysFrame, VirtAddr,
    PAGE_SIZE,
};

/// A LIFO provider used by host translation-walk simulations.
///
/// The default is empty. [`ZeroedFrameBacking::provider`] supplies
/// frames with live backing for simulated allocations.
#[derive(Default)]
pub struct VecFrameProvider {
    available: Vec<PhysFrame>,
}

impl VecFrameProvider {
    /// Return the number of frames remaining.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.available.len()
    }
}

/// A successful allocation moves a distinct backed page out of the provider.
// SAFETY: default supplies nothing. ZeroedFrameBacking::provider supplies
// distinct initialized pages under its exclusivity and lifetime contract.
// Moving frames out with pop prevents their reissuance. Numeric addresses
// alone cannot prove the backing. Audit: UNSAFE-2026-0025.
unsafe impl FrameProvider for VecFrameProvider {
    fn alloc_frame(&mut self) -> Option<PhysFrame> {
        self.available.pop()
    }
}

/// Page-aligned host backing for a finite number of simulated allocations.
#[repr(C, align(4096))]
pub struct ZeroedFrameBacking<const N: usize>([[u8; PAGE_SIZE]; N]);

impl<const N: usize> Default for ZeroedFrameBacking<N> {
    fn default() -> Self {
        Self([[0; PAGE_SIZE]; N])
    }
}

impl<const N: usize> ZeroedFrameBacking<N> {
    /// Transfer the backing pages to a LIFO test provider.
    ///
    /// # Panics
    ///
    /// Panics if a fixture page is not aligned to `PAGE_SIZE`.
    /// The C layout, explicit alignment and array stride establish this
    /// alignment for every page.
    ///
    /// # Safety
    ///
    /// Keep this storage alive and at a stable address while the provider or
    /// any issued allocation is live, including installed fake tables. Do
    /// not access or reborrow the storage through this backing object, or
    /// issue any of these pages again, during that time.
    #[must_use]
    // SAFETY: callers keep the pages exclusive and stable until all issued
    // frames are retired. A borrow of the provider cannot express that
    // lifetime for a copied frame address. Audit: UNSAFE-2026-0025.
    pub unsafe fn provider(&mut self) -> VecFrameProvider {
        const { assert!(PAGE_SIZE == 4096) };
        self.0.fill([0; PAGE_SIZE]);
        let available = self
            .0
            .iter_mut()
            .map(|page| {
                PhysFrame::from_aligned(PhysAddr(page.as_mut_ptr().expose_provenance()))
                    .expect("each fixture page is aligned to PAGE_SIZE")
            })
            .collect();
        VecFrameProvider { available }
    }
}

/// Address-space representation used by [`FakeMmu`].
///
/// Stores mappings as a `HashMap` keyed by virtual address. The fake has
/// no intermediate page tables; its purpose is to validate the behaviour
/// of kernel code against the [`Mmu`] contract, not to model `VMSAv8`.
pub struct FakeAddressSpace {
    /// Test-only allocation tag. Ordinary fake roots start at zero.
    pub isolated_generation: u32,
    /// Allow a fixture to withhold the final detach report.
    pub complete_detach: bool,
    root: PhysFrame,
    mappings: HashMap<VirtAddr, (PhysFrame, MappingFlags)>,
}

impl FakeAddressSpace {
    /// Create an empty simulated address space with an aligned root identity.
    ///
    /// The fake never dereferences this root. Tests may use an opaque frame
    /// number with no physical backing.
    #[must_use]
    fn new(root: PhysFrame) -> Self {
        Self {
            root,
            isolated_generation: 0,
            complete_detach: true,
            mappings: HashMap::new(),
        }
    }

    /// Return the number of live mappings in this address space.
    #[must_use]
    pub fn mapping_count(&self) -> usize {
        self.mappings.len()
    }

    /// Look up the mapping for a virtual address, if any.
    #[must_use]
    pub fn lookup(&self, va: VirtAddr) -> Option<(PhysFrame, MappingFlags)> {
        self.mappings.get(&va).copied()
    }
}

/// A [`Mmu`] that records activations, TLB invalidations, and mapping
/// operations for test assertions.
///
/// # Intrinsic fidelity gap
///
/// `FakeMmu` models mappings as a **flat `HashMap`** keyed by virtual
/// address; it has no multi-level page-table structure. Two `MmuError`
/// variants the real [`QemuVirtMmu`][bsp] can return are therefore
/// **never** produced by `FakeMmu`:
///
/// - [`MmuError::OutOfFrames`] — raised by the real walker when an
///   intermediate-table allocation fails mid-walk. `FakeMmu::map`
///   ignores its `FrameProvider` (no intermediate tables to allocate),
///   so it cannot exhaust it. Use [`OutOfFramesMmu`] to exercise the
///   kernel's mid-walk `OutOfFrames` rollback path (`load_image` /
///   `cap_map` failure-semantics clause (2): `pa` is not consumed).
/// - [`MmuError::BlockMapped`] — raised by the real walker when a walk
///   hits a 2 MiB block descriptor at L1/L2 (e.g. the bootstrap block
///   mappings). `FakeMmu` has no block descriptors. Use
///   [`BlockMappedMmu`] to exercise kernel code that distinguishes
///   `BlockMapped` from `NotMapped`.
///
/// Everything `FakeMmu` *does* model is bit-for-bit faithful to the real
/// impl (VA-alignment rejection, device flag checks, double-map
/// → `AlreadyMapped`, unmap-missing → `NotMapped`, the `MapperFlush`
/// token discipline). The injecting decorators above wrap a `FakeMmu` and
/// add exactly one failure mode each, delegating the success path
/// unchanged.
///
/// [bsp]: https://github.com/HodeTech/Tyrne/blob/main/bsp-qemu-virt/src/mmu.rs
pub struct FakeMmu {
    state: Mutex<FakeMmuState>,
    require_full_invalidation: bool,
}

struct FakeMmuState {
    activated_root: Option<PhysFrame>,
    tlb_address_invalidations: Vec<VirtAddr>,
    tlb_all_count: u64,
}

impl FakeMmu {
    /// Construct a new `FakeMmu` with no address space activated.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(FakeMmuState {
                activated_root: None,
                tlb_address_invalidations: Vec::new(),
                tlb_all_count: 0,
            }),
            require_full_invalidation: false,
        }
    }

    /// Issue full-invalidation tokens after a successful mapping change.
    #[must_use]
    pub const fn with_full_invalidation(mut self) -> Self {
        self.require_full_invalidation = true;
        self
    }

    fn flush_token(&self, va: VirtAddr, root: PhysFrame) -> MapperFlush {
        if self.require_full_invalidation {
            MapperFlush::requiring_full_invalidation(va)
        } else {
            MapperFlush::new(va, root)
        }
    }

    /// Return the root frame of the currently activated address space, if
    /// any.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex has been poisoned.
    #[must_use]
    pub fn activated_root(&self) -> Option<PhysFrame> {
        self.locked().activated_root
    }

    /// Return a copy of the list of per-address TLB invalidations seen so
    /// far, in the order they were issued.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex has been poisoned.
    #[must_use]
    pub fn tlb_address_invalidations(&self) -> Vec<VirtAddr> {
        self.locked().tlb_address_invalidations.clone()
    }

    /// Return the number of full-TLB invalidations issued.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex has been poisoned.
    #[must_use]
    pub fn tlb_all_count(&self) -> u64 {
        self.locked().tlb_all_count
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, FakeMmuState> {
        self.state.lock().expect("FakeMmu mutex poisoned")
    }
}

impl Default for FakeMmu {
    fn default() -> Self {
        Self::new()
    }
}

/// Match the real map path's input checks before any page-table lookup.
fn validate_map_input(va: VirtAddr, flags: MappingFlags) -> Result<(), MmuError> {
    if !va.0.is_multiple_of(PAGE_SIZE) {
        return Err(MmuError::MisalignedAddress);
    }
    if flags.contains(MappingFlags::DEVICE)
        && (flags.contains(MappingFlags::EXECUTE) || flags.contains(MappingFlags::USER))
    {
        return Err(MmuError::InvalidFlags);
    }
    Ok(())
}

/// Reports the mapping stored in its host-side leaf table.
// SAFETY: The fake uses stable roots and stores the exact supplied identities
// and permissions. It returns errors before a leaf change and returns
// the removed entry on unmap. Tokens and local invalidations model the
// hardware effects in memory. Identities may be opaque in simulation.
// Audit: UNSAFE-2026-0025.
unsafe impl Mmu for FakeMmu {
    type AddressSpace = FakeAddressSpace;

    /// # Safety
    ///
    /// The aligned root may be an opaque test identity under the
    /// [`Mmu::create_address_space`] contract. Use a distinct root identity
    /// for each live simulated address space.
    // SAFETY: the fake stores the root and never uses it as backing.
    // It implements the same API as the hardware walker, whose constructor
    // requires live table backing. Audit: UNSAFE-2026-0025.
    unsafe fn create_address_space(&self, root: PhysFrame) -> FakeAddressSpace {
        FakeAddressSpace::new(root)
    }

    fn address_space_root(&self, as_: &Self::AddressSpace) -> PhysFrame {
        as_.root
    }

    fn activate(&self, as_: &Self::AddressSpace) {
        self.locked().activated_root = Some(as_.root);
    }

    fn map(
        &self,
        as_: &mut FakeAddressSpace,
        va: VirtAddr,
        pa: PhysFrame,
        flags: MappingFlags,
        // `frames` is accepted for trait-signature compatibility but not
        // consumed: `FakeMmu` uses a flat `HashMap` and has no
        // intermediate page-table structure to allocate, so it never
        // returns `MmuError::OutOfFrames` regardless of how many frames
        // are available. See the `FakeMmu` struct-doc fidelity gap and
        // `OutOfFramesMmu` for the decorator that exercises that path.
        _frames: &mut dyn FrameProvider,
    ) -> Result<MapperFlush, MmuError> {
        validate_map_input(va, flags)?;
        if as_.mappings.contains_key(&va) {
            return Err(MmuError::AlreadyMapped);
        }
        as_.mappings.insert(va, (pa, flags));
        Ok(self.flush_token(va, as_.root))
    }

    fn unmap(
        &self,
        as_: &mut FakeAddressSpace,
        va: VirtAddr,
    ) -> Result<(MapperFlush, PhysFrame), MmuError> {
        // Mirror the real `Mmu` contract: VA must be `PAGE_SIZE`-aligned.
        // (PR #23 review-round 2026-05-09 Finding 7.)
        if !va.0.is_multiple_of(PAGE_SIZE) {
            return Err(MmuError::MisalignedAddress);
        }
        let token = self.flush_token(va, as_.root);
        as_.mappings
            .remove(&va)
            .map(|(pa, _)| (token, pa))
            .ok_or(MmuError::NotMapped)
    }

    fn translate(
        &self,
        as_: &FakeAddressSpace,
        va: VirtAddr,
    ) -> Result<(PhysFrame, MappingFlags), MmuError> {
        // Read-only lookup keyed by the page base — the trait contract is
        // the frame *containing* `va`, so an interior offset resolves to its
        // page. The flat `HashMap` has no block descriptors, so `FakeMmu`
        // never returns `MmuError::BlockMapped`.
        let page_base = VirtAddr(va.0 & !(PAGE_SIZE - 1));
        as_.lookup(page_base).ok_or(MmuError::NotMapped)
    }

    fn invalidate_tlb_address(&self, va: VirtAddr) {
        self.locked().tlb_address_invalidations.push(va);
    }

    fn invalidate_tlb_all(&self) {
        self.locked().tlb_all_count += 1;
    }
}

// ── Failure-injecting decorator MMUs ──────────────────────────────────────────
//
// `FakeMmu`'s flat-HashMap design cannot distinguish intermediate-table
// allocation failure (`OutOfFrames`) or a block descriptor hit
// (`AlreadyMapped` on map, `BlockMapped` on unmap or translate).
// Kernel rollback logic (`load_image`, `cap_map`, `cap_unmap`) rides those
// clauses, so the two decorators below let host tests drive both failure paths.
// Each wraps a `FakeMmu`, reuses `FakeAddressSpace`, and delegates the success
// path verbatim — adding exactly one injected failure mode.

/// A [`Mmu`] decorator over [`FakeMmu`] that returns
/// [`MmuError::OutOfFrames`] from [`Mmu::map`] once its
/// [`FrameProvider`] is exhausted, modelling the real walker's mid-walk
/// intermediate-table allocation failure.
///
/// Each successful `map` call consumes **one** frame from the provider
/// passed to `map` (standing in for one intermediate page-table frame).
/// When the provider returns `None`, `map` returns `OutOfFrames`
/// **before** touching the address space, honouring the [`Mmu::map`]
/// failure-semantics contract: no mapping at `va`, and `pa` is **not**
/// consumed (the caller may safely return it to its provider). All other
/// methods delegate to the inner [`FakeMmu`] unchanged.
///
/// # Example
///
/// ```
/// use tyrne_test_hal::{OutOfFramesMmu, VecFrameProvider};
/// use tyrne_hal::{MappingFlags, Mmu, MmuError, PhysAddr, PhysFrame, VirtAddr};
///
/// let frame = |a| PhysFrame::from_aligned(PhysAddr(a)).unwrap();
/// let mmu = OutOfFramesMmu::new();
/// // SAFETY: the inner FakeMmu never dereferences `root`.
/// let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
///
/// // A provider with zero frames → the first map fails with OutOfFrames.
/// let mut empty = VecFrameProvider::default();
/// let err = mmu
///     .map(&mut as_, VirtAddr(0x4000), frame(0x8000), MappingFlags::WRITE, &mut empty)
///     .unwrap_err();
/// assert_eq!(err, MmuError::OutOfFrames);
/// // pa was not consumed and no mapping was installed.
/// assert_eq!(as_.mapping_count(), 0);
/// ```
pub struct OutOfFramesMmu {
    inner: FakeMmu,
}

impl OutOfFramesMmu {
    /// Construct an `OutOfFramesMmu` wrapping a fresh [`FakeMmu`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: FakeMmu::new(),
        }
    }

    /// Borrow the inner [`FakeMmu`] for activation / TLB introspection
    /// (e.g. [`FakeMmu::activated_root`],
    /// [`FakeMmu::tlb_address_invalidations`]).
    #[must_use]
    pub fn inner(&self) -> &FakeMmu {
        &self.inner
    }
}

impl Default for OutOfFramesMmu {
    fn default() -> Self {
        Self::new()
    }
}

/// Preserves leaf identity and reports exhaustion before committing a leaf.
// SAFETY: The exhaustion branch returns before delegating a leaf change. All
// successful changes, queries and local invalidations use the faithful
// FakeMmu model. Intermediate-frame accounting transfers only real
// provider allocations.
// Audit: UNSAFE-2026-0025.
unsafe impl Mmu for OutOfFramesMmu {
    type AddressSpace = FakeAddressSpace;

    /// # Safety
    ///
    /// Inherits [`Mmu::create_address_space`]; delegates to the inner
    /// [`FakeMmu`], which never dereferences `root`.
    unsafe fn create_address_space(&self, root: PhysFrame) -> FakeAddressSpace {
        // SAFETY: forwards to FakeMmu::create_address_space, an alloc-free
        // store of an aligned `PhysFrame`. See FakeMmu's `# Safety`.
        unsafe { self.inner.create_address_space(root) }
    }

    fn address_space_root(&self, as_: &Self::AddressSpace) -> PhysFrame {
        self.inner.address_space_root(as_)
    }

    fn activate(&self, as_: &Self::AddressSpace) {
        self.inner.activate(as_);
    }

    fn map(
        &self,
        as_: &mut FakeAddressSpace,
        va: VirtAddr,
        pa: PhysFrame,
        flags: MappingFlags,
        frames: &mut dyn FrameProvider,
    ) -> Result<MapperFlush, MmuError> {
        validate_map_input(va, flags)?;
        if as_.mappings.contains_key(&va) {
            return Err(MmuError::AlreadyMapped);
        }

        // Model the intermediate allocation before committing the leaf, so
        // exhaustion or a provider unwind leaves the mapping unchanged.
        frames.alloc_frame().ok_or(MmuError::OutOfFrames)?;
        self.inner.map(as_, va, pa, flags, frames)
    }

    fn unmap(
        &self,
        as_: &mut FakeAddressSpace,
        va: VirtAddr,
    ) -> Result<(MapperFlush, PhysFrame), MmuError> {
        self.inner.unmap(as_, va)
    }

    fn translate(
        &self,
        as_: &FakeAddressSpace,
        va: VirtAddr,
    ) -> Result<(PhysFrame, MappingFlags), MmuError> {
        // `OutOfFrames` is a map-time allocation failure; a read-only
        // translate is unaffected, so delegate unchanged.
        self.inner.translate(as_, va)
    }

    fn invalidate_tlb_address(&self, va: VirtAddr) {
        self.inner.invalidate_tlb_address(va);
    }

    fn invalidate_tlb_all(&self) {
        self.inner.invalidate_tlb_all();
    }
}

/// A [`Mmu`] decorator over [`FakeMmu`] that models the real walker
/// hitting a block descriptor for a configured set of virtual addresses.
///
/// A VA registered via [`Self::block`] (or [`Self::with_blocked`]) makes
/// [`Mmu::map`] return [`MmuError::AlreadyMapped`] after input validation,
/// and [`Mmu::unmap`] and [`Mmu::translate`] return [`MmuError::BlockMapped`]. The block is
/// checked before any mutation or frame consumption. Map and unmap check
/// the requested VA, while translate checks its aligned page base. If no
/// block matches, the call delegates to the inner [`FakeMmu`] unchanged.
///
/// # Example
///
/// ```
/// use tyrne_test_hal::{BlockMappedMmu, VecFrameProvider};
/// use tyrne_hal::{MappingFlags, Mmu, MmuError, PhysAddr, PhysFrame, VirtAddr};
///
/// let frame = |a| PhysFrame::from_aligned(PhysAddr(a)).unwrap();
/// let mmu = BlockMappedMmu::with_blocked([VirtAddr(0x4000)]);
/// // SAFETY: the inner FakeMmu never dereferences `root`.
/// let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
///
/// let mut frames = VecFrameProvider::default();
/// let err = mmu.map(&mut as_, VirtAddr(0x4000), frame(0x8000), MappingFlags::WRITE, &mut frames).unwrap_err();
/// assert_eq!(err, MmuError::AlreadyMapped);
/// // unmap of a blocked VA surfaces BlockMapped, distinct from NotMapped.
/// let err = mmu.unmap(&mut as_, VirtAddr(0x4000)).unwrap_err();
/// assert_eq!(err, MmuError::BlockMapped);
/// // A non-blocked VA falls through to the inner FakeMmu (NotMapped here).
/// let err = mmu.unmap(&mut as_, VirtAddr(0x5000)).unwrap_err();
/// assert_eq!(err, MmuError::NotMapped);
/// ```
pub struct BlockMappedMmu {
    inner: FakeMmu,
    blocked: std::collections::HashSet<VirtAddr>,
}

impl BlockMappedMmu {
    /// Construct a `BlockMappedMmu` with no blocked addresses (delegates
    /// everything to the inner [`FakeMmu`] until [`Self::block`] is
    /// called).
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: FakeMmu::new(),
            blocked: std::collections::HashSet::new(),
        }
    }

    /// Construct a simulator with a blocked page for each supplied address.
    #[must_use]
    pub fn with_blocked(addrs: impl IntoIterator<Item = VirtAddr>) -> Self {
        let mut mmu = Self::new();
        for va in addrs {
            mmu.block(va);
        }
        mmu
    }

    /// Register the page containing `va` as occupied by a block.
    pub fn block(&mut self, va: VirtAddr) {
        self.blocked.insert(VirtAddr(va.0 & !(PAGE_SIZE - 1)));
    }

    /// Borrow the inner [`FakeMmu`] for activation / TLB introspection.
    #[must_use]
    pub fn inner(&self) -> &FakeMmu {
        &self.inner
    }

    fn is_blocked(&self, va: VirtAddr) -> bool {
        self.blocked.contains(&va)
    }
}

impl Default for BlockMappedMmu {
    fn default() -> Self {
        Self::new()
    }
}

/// Models an occupied block while forwarding page operations.
// SAFETY: A blocked leaf returns the method-specific error without mutating
// the fake leaf table. Non-blocked changes, translation and invalidation
// use the same FakeMmu identities and semantics.
// Audit: UNSAFE-2026-0025.
unsafe impl Mmu for BlockMappedMmu {
    type AddressSpace = FakeAddressSpace;

    /// # Safety
    ///
    /// Inherits [`Mmu::create_address_space`]; delegates to the inner
    /// [`FakeMmu`], which never dereferences `root`.
    unsafe fn create_address_space(&self, root: PhysFrame) -> FakeAddressSpace {
        // SAFETY: forwards to FakeMmu::create_address_space, an alloc-free
        // store of an aligned `PhysFrame`. See FakeMmu's `# Safety`.
        unsafe { self.inner.create_address_space(root) }
    }

    fn address_space_root(&self, as_: &Self::AddressSpace) -> PhysFrame {
        self.inner.address_space_root(as_)
    }

    fn activate(&self, as_: &Self::AddressSpace) {
        self.inner.activate(as_);
    }

    fn map(
        &self,
        as_: &mut FakeAddressSpace,
        va: VirtAddr,
        pa: PhysFrame,
        flags: MappingFlags,
        frames: &mut dyn FrameProvider,
    ) -> Result<MapperFlush, MmuError> {
        // Reject an occupied VA without changing its translation or consuming
        // a frame, as required by the Mmu::map failure contract.
        if self.is_blocked(va) {
            validate_map_input(va, flags)?;
            return Err(MmuError::AlreadyMapped);
        }
        self.inner.map(as_, va, pa, flags, frames)
    }

    fn unmap(
        &self,
        as_: &mut FakeAddressSpace,
        va: VirtAddr,
    ) -> Result<(MapperFlush, PhysFrame), MmuError> {
        if !va.0.is_multiple_of(PAGE_SIZE) {
            return Err(MmuError::MisalignedAddress);
        }
        if self.is_blocked(va) {
            return Err(MmuError::BlockMapped);
        }
        self.inner.unmap(as_, va)
    }

    fn translate(
        &self,
        as_: &FakeAddressSpace,
        va: VirtAddr,
    ) -> Result<(PhysFrame, MappingFlags), MmuError> {
        // A blocked VA models a 2 MiB block descriptor: the walk hits the
        // block and cannot serve a 4 KiB leaf, so translate surfaces
        // `BlockMapped` (checked on the page base so any in-page offset
        // does too). Non-blocked VAs delegate to the inner `FakeMmu`.
        let page_base = VirtAddr(va.0 & !(PAGE_SIZE - 1));
        if self.is_blocked(page_base) {
            return Err(MmuError::BlockMapped);
        }
        self.inner.translate(as_, va)
    }

    fn invalidate_tlb_address(&self, va: VirtAddr) {
        self.inner.invalidate_tlb_address(va);
    }

    fn invalidate_tlb_all(&self) {
        self.inner.invalidate_tlb_all();
    }
}

/// Page-aligned host memory backing fake user pages, mapped at a synthetic user
/// VA in a [`FakeMmu`] address space — the fixture for testing translate-based
/// user-access copies ([`tyrne_hal::Mmu::translate`] + the kernel's
/// `copy_from_user` / `copy_to_user`).
///
/// The translate-based copy resolves a user VA to a [`PhysFrame`], rebases it to
/// a kernel pointer (identity on host, so the frame *is* the host address), and
/// reads / writes the backing bytes. `FakeUserMem` allocates real page-aligned
/// host pages, maps `[base_va, base_va + npages * PAGE_SIZE)` onto them with the
/// given per-page [`MappingFlags`], and exposes provenance via `ptr as usize` so
/// the int-to-pointer rebase recovers it under Miri's permissive-provenance mode
/// (the same pattern the kernel `pmm` / `task_loader` tests use).
pub struct FakeUserMem {
    ptr: *mut u8,
    layout: std::alloc::Layout,
    base_va: usize,
    npages: usize,
    mmu: FakeMmu,
    as_: FakeAddressSpace,
}

impl FakeUserMem {
    /// Allocate `npages` page-aligned, zero-filled host pages and map them at
    /// `base_va` (page-aligned) with `flags` per page in a fresh [`FakeMmu`] AS.
    ///
    /// # Panics
    ///
    /// Panics if `npages == 0`, `base_va` is not page-aligned, or the host
    /// allocation fails.
    #[must_use]
    pub fn new(base_va: usize, npages: usize, flags: MappingFlags) -> Self {
        Self::with_page_flags(base_va, npages, |_| flags)
    }

    /// Build a region like [`Self::new`], choosing the flags by page index.
    ///
    /// # Panics
    ///
    /// Same as [`Self::new`], or if an address overflows or the fake MMU
    /// rejects a flag combination.
    #[must_use]
    pub fn with_page_flags(
        base_va: usize,
        npages: usize,
        mut flags_for_page: impl FnMut(usize) -> MappingFlags,
    ) -> Self {
        assert!(npages >= 1, "npages must be >= 1");
        assert!(
            base_va.is_multiple_of(PAGE_SIZE),
            "base_va must be page-aligned"
        );
        let size = npages
            .checked_mul(PAGE_SIZE)
            .expect("user-memory fixture size overflow");
        let layout = std::alloc::Layout::from_size_align(size, PAGE_SIZE).expect("valid layout");
        let mmu = FakeMmu::new();
        // SAFETY: FakeMmu::create_address_space stores the root, never derefs it.
        let as_ =
            unsafe { mmu.create_address_space(PhysFrame::from_aligned(PhysAddr(0x1000)).unwrap()) };
        // SAFETY: non-zero size, power-of-two alignment; null checked below.
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null(), "alloc_zeroed failed");
        // Own the allocation before any callback or map can unwind.
        let mut mem = Self {
            ptr,
            layout,
            base_va,
            npages,
            mmu,
            as_,
        };
        let mut fp = VecFrameProvider::default();
        for i in 0..npages {
            // `ptr as usize` exposes provenance; the page-aligned host address
            // doubles as the PhysFrame the rebase recovers.
            let offset = i * PAGE_SIZE;
            let host_page = (mem.ptr as usize) + offset;
            let frame = PhysFrame::from_aligned(PhysAddr(host_page)).expect("page-aligned");
            let va = base_va
                .checked_add(offset)
                .expect("user-memory fixture VA overflow");
            mem.mmu
                .map(
                    &mut mem.as_,
                    VirtAddr(va),
                    frame,
                    flags_for_page(i),
                    &mut fp,
                )
                .expect("fake map must succeed")
                .ignore();
        }
        mem.mmu.invalidate_tlb_all();
        mem
    }

    /// Model an existing descriptor independently of map-time validation.
    /// This changes only translation flags, preserving the owned host frame.
    ///
    /// # Panics
    ///
    /// Panics if the page index is outside this fixture.
    pub fn inject_translation_flags(&mut self, index: usize, flags: MappingFlags) {
        assert!(index < self.npages);
        let va = VirtAddr(self.base_va + index * PAGE_SIZE);
        self.as_.mappings.get_mut(&va).expect("mapped fixture").1 = flags;
    }

    /// Write `bytes` into the backing region at byte offset `off`.
    ///
    /// # Panics
    ///
    /// Panics if `off + bytes.len()` exceeds the region.
    pub fn write(&self, off: usize, bytes: &[u8]) {
        assert!(
            off.checked_add(bytes.len())
                .is_some_and(|end| end <= self.region_len()),
            "write out of region"
        );
        // SAFETY: range checked; `ptr` owns `npages * PAGE_SIZE` bytes.
        unsafe {
            core::ptr::copy(bytes.as_ptr(), self.ptr.add(off), bytes.len());
        }
    }

    /// Read `len` bytes from the backing region at byte offset `off`.
    ///
    /// # Panics
    ///
    /// Panics if `off + len` exceeds the region.
    #[must_use]
    pub fn read(&self, off: usize, len: usize) -> Vec<u8> {
        assert!(
            off.checked_add(len)
                .is_some_and(|end| end <= self.region_len()),
            "read out of region"
        );
        let mut out = vec![0u8; len];
        // SAFETY: range checked.
        unsafe {
            core::ptr::copy(self.ptr.add(off), out.as_mut_ptr(), len);
        }
        out
    }

    /// The synthetic user base VA the region is mapped at.
    #[must_use]
    pub fn base_va(&self) -> usize {
        self.base_va
    }

    /// The region length in bytes (`npages * PAGE_SIZE`).
    #[must_use]
    pub fn region_len(&self) -> usize {
        self.npages * PAGE_SIZE
    }

    /// The MMU to pass as the translation source.
    #[must_use]
    pub fn mmu(&self) -> &FakeMmu {
        &self.mmu
    }

    /// The mapped address space to translate user pointers through.
    #[must_use]
    pub fn address_space(&self) -> &FakeAddressSpace {
        &self.as_
    }
}

impl Drop for FakeUserMem {
    fn drop(&mut self) {
        // SAFETY: `ptr` / `layout` are the matched pair returned by `alloc_zeroed`.
        unsafe {
            std::alloc::dealloc(self.ptr, self.layout);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BlockMappedMmu, FakeAddressSpace, FakeMmu, FakeUserMem, OutOfFramesMmu, VecFrameProvider,
        ZeroedFrameBacking,
    };
    use tyrne_hal::{MapperFlush, MappingFlags, Mmu, MmuError, PhysAddr, PhysFrame, VirtAddr};

    fn frame(addr: usize) -> PhysFrame {
        PhysFrame::from_aligned(PhysAddr(addr)).expect("test addr must be page-aligned")
    }

    #[test]
    fn fake_user_memory_discharges_the_batch_with_one_full_invalidation() {
        let mem = FakeUserMem::new(0x8000, 3, MappingFlags::USER | MappingFlags::WRITE);
        assert_eq!(mem.mmu().tlb_all_count(), 1);
        assert!(mem.mmu().tlb_address_invalidations().is_empty());
    }

    #[test]
    fn mapping_flags_union_and_contains() {
        let rw = MappingFlags::WRITE;
        let rwx = rw | MappingFlags::EXECUTE;
        assert!(rwx.contains(MappingFlags::WRITE));
        assert!(rwx.contains(MappingFlags::EXECUTE));
        assert!(!rwx.contains(MappingFlags::USER));
    }

    #[test]
    fn mapping_flags_difference_clears_bits() {
        let rwx = MappingFlags::WRITE | MappingFlags::EXECUTE;
        let rw = rwx.difference(MappingFlags::EXECUTE);
        assert!(rw.contains(MappingFlags::WRITE));
        assert!(!rw.contains(MappingFlags::EXECUTE));
    }

    #[test]
    fn phys_frame_rejects_unaligned() {
        assert!(PhysFrame::from_aligned(PhysAddr(0x1001)).is_none());
        assert!(PhysFrame::from_aligned(PhysAddr(0x1000)).is_some());
    }

    #[test]
    fn create_address_space_stores_root() {
        let mmu = FakeMmu::new();
        let root = frame(0x1000);
        // SAFETY: FakeMmu::create_address_space does not dereference `root`;
        // it only stores the PhysFrame value. Alignment is upheld because
        // `frame()` (and PhysFrame::from_aligned) reject unaligned addresses.
        let as_ = unsafe { mmu.create_address_space(root) };
        assert_eq!(mmu.address_space_root(&as_), root);
        assert_eq!(as_.mapping_count(), 0);
    }

    #[test]
    fn activate_records_root() {
        let mmu = FakeMmu::new();
        let root = frame(0x1000);
        // SAFETY: FakeMmu::create_address_space does not dereference `root`;
        // it only stores the PhysFrame value. Alignment is upheld because
        // `frame()` (and PhysFrame::from_aligned) reject unaligned addresses.
        let as_ = unsafe { mmu.create_address_space(root) };
        assert!(mmu.activated_root().is_none());
        mmu.activate(&as_);
        assert_eq!(mmu.activated_root(), Some(root));
    }

    #[test]
    fn map_unmap_round_trip() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        let mmu = FakeMmu::new();
        // SAFETY: FakeMmu::create_address_space does not dereference its
        // argument; `frame(0x1000)` is page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut fp = unsafe { backing.provider() };

        let flush = mmu
            .map(
                &mut as_,
                VirtAddr(0x4000),
                frame(0x8000),
                MappingFlags::WRITE,
                &mut fp,
            )
            .expect("first map must succeed");
        flush.flush(&mmu, &as_).unwrap();
        assert_eq!(as_.mapping_count(), 1);

        let (pa, flags) = as_
            .lookup(VirtAddr(0x4000))
            .expect("lookup must find mapping");
        assert_eq!(pa, frame(0x8000));
        assert!(flags.contains(MappingFlags::WRITE));

        let (unmap_flush, returned) = mmu
            .unmap(&mut as_, VirtAddr(0x4000))
            .expect("unmap must succeed");
        unmap_flush.flush(&mmu, &as_).unwrap();
        assert_eq!(returned, frame(0x8000));
        assert_eq!(as_.mapping_count(), 0);
    }

    #[test]
    fn double_map_returns_already_mapped() {
        let mmu = FakeMmu::new();
        // SAFETY: FakeMmu::create_address_space does not dereference its
        // argument; `frame(0x1000)` is page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        mmu.map(
            &mut as_,
            VirtAddr(0x4000),
            frame(0x8000),
            MappingFlags::WRITE,
            &mut fp,
        )
        .expect("first map must succeed")
        .flush(&mmu, &as_)
        .unwrap();

        let err = mmu
            .map(
                &mut as_,
                VirtAddr(0x4000),
                frame(0x9000),
                MappingFlags::WRITE,
                &mut fp,
            )
            .expect_err("second map must fail");
        assert_eq!(err, MmuError::AlreadyMapped);
    }

    #[test]
    fn unmap_missing_returns_not_mapped() {
        let mmu = FakeMmu::new();
        // SAFETY: FakeMmu::create_address_space does not dereference its
        // argument; `frame(0x1000)` is page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let err = mmu
            .unmap(&mut as_, VirtAddr(0x4000))
            .expect_err("unmap of unmapped va must fail");
        assert_eq!(err, MmuError::NotMapped);
    }

    #[test]
    fn tlb_invalidations_recorded_in_order() {
        let mmu = FakeMmu::new();
        mmu.invalidate_tlb_address(VirtAddr(0x4000));
        mmu.invalidate_tlb_address(VirtAddr(0x5000));
        mmu.invalidate_tlb_all();
        assert_eq!(
            mmu.tlb_address_invalidations(),
            vec![VirtAddr(0x4000), VirtAddr(0x5000)]
        );
        assert_eq!(mmu.tlb_all_count(), 1);
    }

    // ── MapperFlush token semantics ───────────────────────────────────────────

    #[test]
    fn mapper_flush_carries_virt_addr() {
        let token = MapperFlush::new(VirtAddr(0x4000), frame(0x1000));
        assert_eq!(token.virt_addr(), VirtAddr(0x4000));
    }

    #[test]
    fn mapper_flush_flush_invokes_invalidate_tlb_address() {
        let mmu = FakeMmu::new();
        let as_ = FakeAddressSpace::new(frame(0x1000));
        let token = MapperFlush::new(VirtAddr(0x12_3000), mmu.address_space_root(&as_));
        token.flush(&mmu, &as_).unwrap();
        assert_eq!(
            mmu.tlb_address_invalidations(),
            vec![VirtAddr(0x12_3000)],
            "flush() must invoke invalidate_tlb_address for the held VA"
        );
        assert_eq!(
            mmu.tlb_all_count(),
            0,
            "flush() must not invoke invalidate_tlb_all"
        );
    }

    #[test]
    fn mapper_flush_rejects_a_different_root_and_preserves_token() {
        let mmu = FakeMmu::new();
        let mut target = FakeAddressSpace::new(frame(0x1000));
        let other = FakeAddressSpace::new(frame(0x2000));
        let va = VirtAddr(0x4000);
        let token = mmu
            .map(
                &mut target,
                va,
                frame(0x8000),
                MappingFlags::WRITE,
                &mut VecFrameProvider::default(),
            )
            .unwrap();

        let pending = token.flush(&mmu, &other).expect_err("unrelated root");
        assert_eq!(pending.virt_addr(), va);
        assert!(mmu.tlb_address_invalidations().is_empty());
        assert_eq!(mmu.tlb_all_count(), 0);

        pending.flush(&mmu, &target).unwrap();
        assert_eq!(mmu.tlb_address_invalidations(), vec![va]);
    }

    #[test]
    fn mapper_flush_requiring_full_invalidation_never_matches_a_root() {
        let mmu = FakeMmu::new();
        let zero = FakeAddressSpace::new(frame(0));
        let other = FakeAddressSpace::new(frame(0x1000));
        let va = VirtAddr(0x4000);
        let token = MapperFlush::requiring_full_invalidation(va);

        let token = token
            .flush(&mmu, &zero)
            .expect_err("full invalidation required");
        let token = token
            .flush(&mmu, &other)
            .expect_err("full invalidation required");
        assert_eq!(token.virt_addr(), va);
        assert!(mmu.tlb_address_invalidations().is_empty());
        assert_eq!(mmu.tlb_all_count(), 0);
        token.ignore();
        mmu.invalidate_tlb_all();
        assert_eq!(mmu.tlb_all_count(), 1);
    }

    #[test]
    fn mapper_flush_ignore_is_documented_noop() {
        let mmu = FakeMmu::new();
        let token = MapperFlush::new(VirtAddr(0x4000), frame(0x1000));
        token.ignore();
        assert!(
            mmu.tlb_address_invalidations().is_empty(),
            "ignore() must not invoke invalidate_tlb_address"
        );
        assert_eq!(
            mmu.tlb_all_count(),
            0,
            "ignore() must not invoke invalidate_tlb_all"
        );
    }

    #[test]
    fn map_returns_token_with_mapped_va() {
        let mmu = FakeMmu::new();
        // SAFETY: FakeMmu::create_address_space does not dereference its
        // argument; `frame(0x1000)` is page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        let flush = mmu
            .map(
                &mut as_,
                VirtAddr(0x4_0000),
                frame(0x8000),
                MappingFlags::WRITE,
                &mut fp,
            )
            .expect("map must succeed");
        assert_eq!(
            flush.virt_addr(),
            VirtAddr(0x4_0000),
            "map's MapperFlush must carry the VA passed to map"
        );
        flush.flush(&mmu, &as_).unwrap();
        assert_eq!(mmu.tlb_address_invalidations(), vec![VirtAddr(0x4_0000)]);
    }

    #[test]
    fn unmap_returns_token_with_unmapped_va_and_frame() {
        let mmu = FakeMmu::new();
        // SAFETY: FakeMmu::create_address_space does not dereference its
        // argument; `frame(0x1000)` is page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        mmu.map(
            &mut as_,
            VirtAddr(0x5_0000),
            frame(0x9000),
            MappingFlags::WRITE,
            &mut fp,
        )
        .expect("map must succeed")
        .ignore();

        let (flush, returned) = mmu
            .unmap(&mut as_, VirtAddr(0x5_0000))
            .expect("unmap must succeed");
        assert_eq!(returned, frame(0x9000), "unmap must return the mapped PA");
        assert_eq!(
            flush.virt_addr(),
            VirtAddr(0x5_0000),
            "unmap's MapperFlush must carry the VA passed to unmap"
        );
        flush.flush(&mmu, &as_).unwrap();
        assert_eq!(mmu.tlb_address_invalidations(), vec![VirtAddr(0x5_0000)]);
    }

    #[test]
    fn bulk_map_with_ignore_then_invalidate_tlb_all() {
        let mmu = FakeMmu::new();
        // SAFETY: page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        for (i, &va) in [
            VirtAddr(0x10_0000),
            VirtAddr(0x11_0000),
            VirtAddr(0x12_0000),
        ]
        .iter()
        .enumerate()
        {
            mmu.map(
                &mut as_,
                va,
                frame(0x100_0000 + i * 0x1000),
                MappingFlags::WRITE,
                &mut fp,
            )
            .expect("map must succeed")
            .ignore();
        }
        mmu.invalidate_tlb_all();

        assert!(
            mmu.tlb_address_invalidations().is_empty(),
            "bulk-with-ignore must not issue per-address invalidates"
        );
        assert_eq!(mmu.tlb_all_count(), 1);
    }

    // ── Contract parity with real Mmu (PR #23 review-round 2026-05-09) ────────

    #[test]
    fn map_rejects_unaligned_va() {
        let mmu = FakeMmu::new();
        // SAFETY: page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        let err = mmu
            .map(
                &mut as_,
                VirtAddr(0x4001), // off by one byte
                frame(0x8000),
                MappingFlags::WRITE,
                &mut fp,
            )
            .expect_err("unaligned VA must fail");
        assert_eq!(err, MmuError::MisalignedAddress);
        assert_eq!(
            as_.mapping_count(),
            0,
            "rejected map must not insert a mapping"
        );
    }

    #[test]
    fn unmap_rejects_unaligned_va() {
        let mmu = FakeMmu::new();
        // SAFETY: page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };

        let err = mmu
            .unmap(&mut as_, VirtAddr(0x4_0123))
            .expect_err("unaligned VA must fail");
        assert_eq!(err, MmuError::MisalignedAddress);
    }

    #[test]
    fn map_rejects_executable_or_user_device_pages() {
        let mmu = FakeMmu::new();
        // SAFETY: page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        for forbidden in [MappingFlags::EXECUTE, MappingFlags::USER] {
            let err = mmu
                .map(
                    &mut as_,
                    VirtAddr(0x0900_0000),
                    frame(0x0900_0000),
                    MappingFlags::DEVICE | forbidden,
                    &mut fp,
                )
                .expect_err("device mappings must be privileged and non-executable");
            assert_eq!(err, MmuError::InvalidFlags);
            assert_eq!(as_.mapping_count(), 0);
        }
    }

    // ── Failure-injecting decorators ──────────────────────────────────────────

    #[test]
    fn backed_provider_issues_distinct_zeroed_frames_once() {
        use tyrne_hal::{FrameProvider, PAGE_SIZE};

        let mut backing = ZeroedFrameBacking::<2>::default();
        // SAFETY: the storage remains fixed through every allocation and
        // those allocations are used only by this test.
        let mut provider = unsafe { backing.provider() };
        let first = provider.alloc_frame().unwrap();
        let second = provider.alloc_frame().unwrap();
        assert_ne!(first, second);
        assert!(provider.alloc_frame().is_none());
        for frame in [first, second] {
            let ptr = core::ptr::with_exposed_provenance::<u8>(frame.as_usize());
            // SAFETY: the provider issued this exclusive initialized page
            // to this test, and the backing remains live during the read.
            let bytes = unsafe { core::slice::from_raw_parts(ptr, PAGE_SIZE) };
            assert!(bytes.iter().all(|byte| *byte == 0));
        }
    }

    #[test]
    fn out_of_frames_mmu_maps_while_frames_available() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        let mmu = OutOfFramesMmu::new();
        // SAFETY: the inner FakeMmu never dereferences `root`.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut fp = unsafe { backing.provider() };

        mmu.map(
            &mut as_,
            VirtAddr(0x4000),
            frame(0x8000),
            MappingFlags::WRITE,
            &mut fp,
        )
        .expect("map must succeed while a frame is available")
        .flush(&mmu, &as_)
        .unwrap();
        assert_eq!(as_.mapping_count(), 1);
        assert_eq!(fp.remaining(), 0, "one frame must have been consumed");
    }

    #[test]
    fn out_of_frames_mmu_returns_out_of_frames_when_provider_empty() {
        let mmu = OutOfFramesMmu::new();
        // SAFETY: the inner FakeMmu never dereferences `root`.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        let err = mmu
            .map(
                &mut as_,
                VirtAddr(0x4000),
                frame(0x8000),
                MappingFlags::WRITE,
                &mut fp,
            )
            .expect_err("empty provider must yield OutOfFrames");
        assert_eq!(err, MmuError::OutOfFrames);
        // Failure semantics: no mapping at va, pa not consumed.
        assert_eq!(as_.mapping_count(), 0, "failed map must not mutate the AS");
    }

    #[test]
    fn block_mapped_mmu_reports_distinct_map_and_unmap_errors() {
        let mmu = BlockMappedMmu::with_blocked([VirtAddr(0x4000)]);
        // SAFETY: the inner FakeMmu never dereferences `root`.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        let map_err = mmu
            .map(
                &mut as_,
                VirtAddr(0x4000),
                frame(0x8000),
                MappingFlags::WRITE,
                &mut fp,
            )
            .expect_err("blocked VA must fail map with AlreadyMapped");
        assert_eq!(map_err, MmuError::AlreadyMapped);
        assert_eq!(as_.mapping_count(), 0);

        let unmap_err = mmu
            .unmap(&mut as_, VirtAddr(0x4000))
            .expect_err("blocked VA must fail unmap with BlockMapped");
        assert_eq!(unmap_err, MmuError::BlockMapped);
    }

    #[test]
    fn block_mapped_mmu_validates_inputs_before_reporting_a_collision() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        let mmu = BlockMappedMmu::with_blocked([VirtAddr(0x4000), VirtAddr(0x4001)]);
        // SAFETY: the inner FakeMmu never dereferences `root`.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut fp = unsafe { backing.provider() };
        let invalid_flags = MappingFlags::DEVICE | MappingFlags::EXECUTE;

        for (va, error) in [
            (VirtAddr(0x4001), MmuError::MisalignedAddress),
            (VirtAddr(0x4000), MmuError::InvalidFlags),
        ] {
            assert_eq!(
                mmu.map(&mut as_, va, frame(0x8000), invalid_flags, &mut fp),
                Err(error),
            );
        }
        assert_eq!(as_.mapping_count(), 0);
        assert_eq!(fp.remaining(), 1);
    }

    #[test]
    fn block_mapped_mmu_delegates_unblocked_addresses() {
        let mut mmu = BlockMappedMmu::new();
        mmu.block(VirtAddr(0x4000));
        // SAFETY: the inner FakeMmu never dereferences `root`.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();

        // An unblocked VA falls through to the inner FakeMmu: a successful
        // map, then unmap-missing → NotMapped (distinct from BlockMapped).
        mmu.map(
            &mut as_,
            VirtAddr(0x5000),
            frame(0x9000),
            MappingFlags::WRITE,
            &mut fp,
        )
        .expect("unblocked map must succeed")
        .flush(&mmu, &as_)
        .unwrap();
        let (_flush, returned) = mmu
            .unmap(&mut as_, VirtAddr(0x5000))
            .expect("unblocked unmap must succeed");
        assert_eq!(returned, frame(0x9000));

        let err = mmu
            .unmap(&mut as_, VirtAddr(0x6000))
            .expect_err("missing VA must be NotMapped, not BlockMapped");
        assert_eq!(err, MmuError::NotMapped);
    }

    // ── translate (ADR-0038 / T-025) ──────────────────────────────────────────

    #[test]
    fn fake_translate_returns_mapping_and_aligns_interior_offset() {
        let mmu = FakeMmu::new();
        // SAFETY: page-aligned by construction.
        let mut as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let mut fp = VecFrameProvider::default();
        mmu.map(
            &mut as_,
            VirtAddr(0x4000),
            frame(0x8000),
            MappingFlags::USER | MappingFlags::WRITE,
            &mut fp,
        )
        .expect("map must succeed")
        .ignore();

        // Exact page base resolves to the mapped frame + flags.
        let (pa, flags) = mmu
            .translate(&as_, VirtAddr(0x4000))
            .expect("translate page base");
        assert_eq!(pa, frame(0x8000));
        assert!(flags.contains(MappingFlags::USER));
        assert!(flags.contains(MappingFlags::WRITE));

        // An interior offset resolves to the same page frame.
        let (pa2, _) = mmu
            .translate(&as_, VirtAddr(0x4ABC))
            .expect("translate interior offset");
        assert_eq!(pa2, frame(0x8000));
    }

    #[test]
    fn fake_translate_unmapped_is_not_mapped() {
        let mmu = FakeMmu::new();
        // SAFETY: page-aligned by construction.
        let as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        let err = mmu
            .translate(&as_, VirtAddr(0x4000))
            .expect_err("unmapped VA must fault");
        assert_eq!(err, MmuError::NotMapped);
    }

    #[test]
    fn block_mapped_mmu_translate_injects_block_mapped() {
        let mmu = BlockMappedMmu::with_blocked([VirtAddr(0x20_0000)]);
        // SAFETY: the inner FakeMmu never dereferences `root`.
        let as_ = unsafe { mmu.create_address_space(frame(0x1000)) };
        // A blocked page surfaces BlockMapped, even at an interior offset.
        assert_eq!(
            mmu.translate(&as_, VirtAddr(0x20_0FFF)).unwrap_err(),
            MmuError::BlockMapped
        );
        // A different, unmapped page is NotMapped — distinct from BlockMapped.
        assert_eq!(
            mmu.translate(&as_, VirtAddr(0x21_0000)).unwrap_err(),
            MmuError::NotMapped
        );
    }
}
