//! `AddressSpace<M>` kernel object — per-task translation context.
//!
//! Per [ADR-0028][adr-0028], the kernel wraps the BSP-specific
//! [`Mmu::AddressSpace`] associated type into a typed kernel object
//! that lives in an [`Arena`][crate::obj::arena::Arena], is reachable
//! through a `CapKind::AddressSpace` capability (lands in T-018
//! commit 2), and is activated on context switch when the outgoing
//! and incoming tasks have different [`AddressSpaceHandle`]s (lands
//! in T-018 commit 4).
//!
//! ## v1 scope (this commit)
//!
//! Pure data-structure landing — no cap integration, no scheduler
//! hook, no BSP wiring. Lands the [`AddressSpace<M>`] struct, the
//! [`AddressSpaceHandle`] newtype, the [`AddressSpaceArena<M>`] type
//! alias, the [`AddressSpaceError`] enum, and the
//! `create_address_space` / `destroy_address_space` /
//! `get_address_space` / `get_address_space_mut` free functions that
//! mirror the [`crate::obj::endpoint`] / [`crate::obj::notification`] /
//! [`crate::obj::task`] surface.
//!
//! The capability-gated wrappers (`cap_create_address_space` /
//! `cap_map` / `cap_unmap`) and the variant additions to
//! [`AddressSpaceError`] (`OutOfFrames`, `CapError(CapError)`,
//! `MmuMapError(MmuError)`, `MmuUnmapError(MmuError)`) land in T-018
//! commit 3. The activation-on-context-switch hook lands in T-018
//! commit 4. The bootstrap-AS wrap + arena publication
//! land in T-018 commit 5.
//!
//! [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md

pub mod isolated;

use crate::cap::{
    CapError, CapHandle, CapKind, CapObject, CapRights, CapabilityTable, MAX_DERIVATION_DEPTH,
};
use crate::obj::arena::{Arena, SlotId};
use tyrne_hal::{FrameProvider, MapperFlush, MappingFlags, Mmu, MmuError, PhysFrame, VirtAddr};

/// Compile-time bound on the number of live `AddressSpace` kernel
/// objects. v1's QEMU virt BSP has the bootstrap AS + headroom for
/// T-018's two-AS isolation tests; later BSPs may grow this.
pub const ADDRESS_SPACE_ARENA_CAPACITY: usize = 8;

/// The expected [`AddressSpaceHandle`] for the initial bootstrap allocation.
///
/// The bootstrap AS lives in arena slot 0 (kernel-init allocates it
/// first per [ADR-0028 §Simulation row 0][adr-0028]). The QEMU BSP
/// checks the allocation order in debug builds and passes the returned
/// handle to task creation and scheduler registration in every build.
/// This constant also identifies the first allocation in controlled test
/// arenas. It does not replace a handle returned by a live arena.
///
/// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
pub const BOOTSTRAP_ADDRESS_SPACE_HANDLE: AddressSpaceHandle =
    AddressSpaceHandle::from_slot(SlotId::first_slot());

/// Kernel-side `AddressSpace` kernel object — wraps the BSP-specific
/// `<M as Mmu>::AddressSpace` value with kernel-side bookkeeping.
///
/// ## Structure
///
/// For v1, the struct holds only the BSP-specific [`Mmu::AddressSpace`]
/// value (`inner`). The per-AS generation tag lives in the arena slot
/// per [ADR-0016][adr-0016] (mirrors [`crate::obj::endpoint::Endpoint`] /
/// [`crate::obj::notification::Notification`] / [`crate::obj::task::Task`]).
/// [ADR-0028 §Decision outcome][adr-0028] reserves space in the design
/// for future per-address-space metadata such as ASIDs and reverse mappings.
///
/// [adr-0016]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0016-kernel-object-storage.md
/// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
pub struct AddressSpace<M: Mmu> {
    inner: M::AddressSpace,
}

impl<M: Mmu> AddressSpace<M> {
    /// Wrap the BSP's populated bootstrap address space as a kernel object.
    ///
    /// In the QEMU BSP, `QemuVirtAddressSpace::from_existing_root` first
    /// names the populated reserved root after TTBR0 retirement. This
    /// wrapper stores the BSP value as a kernel object and leaves those
    /// descriptors intact, as required by [ADR-0028 §Simulation row 0][adr-0028].
    ///
    /// Used exactly once at boot, in BSP wiring (T-018 commit 5), for
    /// the bootstrap AS. All subsequent address spaces are constructed
    /// via `cap_create_address_space` → `PMM.alloc_frame()` →
    /// `Mmu::create_address_space(root)` (T-018 commit 3).
    ///
    /// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
    #[must_use]
    pub const fn wrap_bootstrap(inner: M::AddressSpace) -> Self {
        Self { inner }
    }

    /// Wrap a freshly-constructed [`Mmu::AddressSpace`] value (returned
    /// by [`Mmu::create_address_space`] from a zero-filled root frame)
    /// as a kernel-object.
    ///
    /// Used by [`cap_create_address_space`] after the root-frame
    /// allocation + BSP `create_address_space` call. Structurally
    /// identical to [`AddressSpace::wrap_bootstrap`] — both wrap an
    /// `M::AddressSpace` with kernel-side metadata — but the name
    /// documents the caller's intent: `wrap_bootstrap` for the
    /// retained bootstrap topology (BSP boot path);
    /// `from_mmu_address_space` for the post-`Mmu::create_address_space`
    /// path (commit 3 cap-gated wrapper).
    #[must_use]
    pub const fn from_mmu_address_space(inner: M::AddressSpace) -> Self {
        Self { inner }
    }

    /// Return the root translation-table physical frame.
    ///
    /// Diagnostic accessor for the bootstrap-banner
    /// (`tyrne: address-space-arena ready (... ; bootstrap AS root = 0x<pa>)`)
    /// and host-test cross-checks. Delegates to [`Mmu::address_space_root`].
    #[must_use]
    pub fn root_frame(&self, mmu: &M) -> PhysFrame {
        mmu.address_space_root(&self.inner)
    }

    /// Return a **shared** reference to the BSP-specific inner value.
    ///
    /// `pub` for read-only consumers that need the concrete `&M::AddressSpace`
    /// the [`Mmu`] trait's by-shared-ref methods take — notably the BSP
    /// `syscall_entry` passing the running task's address space to the gate-#1
    /// `Mmu::translate` copy-user path (gate #3 / T-026), and the activation
    /// hook passing it to [`Mmu::activate`]. It is `&self` (shared), so it
    /// grants **no mutation**: all `map` / `unmap` still flow only through the
    /// cap-gated wrappers via the crate-internal [`inner_mut`][Self::inner_mut].
    /// Exposing the immutable view therefore bypasses no capability check.
    #[must_use]
    pub const fn inner(&self) -> &M::AddressSpace {
        &self.inner
    }

    /// Return a mutable reference to the BSP-specific inner value.
    ///
    /// Crate-internal: used by the cap-gated wrappers (T-018 commit 3)
    /// for [`Mmu::map`] / [`Mmu::unmap`] calls that need `&mut`.
    pub(crate) fn inner_mut(&mut self) -> &mut M::AddressSpace {
        &mut self.inner
    }
}

/// Typed handle referring to an [`AddressSpace`] in an
/// [`AddressSpaceArena`].
///
/// Generation-tagged via the underlying [`SlotId`]; stale handles
/// fail lookup with [`AddressSpaceError::StaleHandle`].
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct AddressSpaceHandle(SlotId);

impl AddressSpaceHandle {
    pub(crate) const fn from_slot(slot: SlotId) -> Self {
        Self(slot)
    }

    pub(crate) const fn slot(self) -> SlotId {
        self.0
    }

    /// Construct a handle from raw parts for unit-test scaffolding in
    /// callers that need distinct address-space references without
    /// allocating.
    #[cfg(test)]
    #[allow(
        dead_code,
        reason = "symmetric with EndpointHandle::test_handle / TaskHandle::test_handle"
    )]
    #[must_use]
    pub(crate) const fn test_handle(index: u16, generation: u32) -> Self {
        Self(SlotId::from_parts(index, generation))
    }
}

/// The concrete arena type for address spaces.
///
/// Mirrors [`crate::obj::EndpointArena`] / [`crate::obj::TaskArena`] /
/// [`crate::obj::NotificationArena`] in shape — same generic
/// [`Arena<T, N>`][Arena] backing, same generation-tagged
/// [`SlotId`]-based handle resolution, same fixed-capacity
/// no-allocation discipline. The added axis is the `M: Mmu`
/// parameter that propagates the BSP-specific [`Mmu::AddressSpace`]
/// type into the arena slots; per [ADR-0028 §Decision outcome][adr-0028]
/// the kernel inherits this generic from the scheduler surface
/// (ADR-0019 / ADR-0020) rather than introducing a parallel axis.
///
/// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
pub type AddressSpaceArena<M> = Arena<AddressSpace<M>, ADDRESS_SPACE_ARENA_CAPACITY>;

/// Errors returned by address-space operations.
///
/// `#[non_exhaustive]` so future variant additions remain
/// non-breaking. v1 surface (commits 1–3 of T-018):
///
/// - [`ArenaFull`] — arena exhausted (commit 1).
/// - [`StaleHandle`] — generation-tag mismatch (commit 1).
/// - [`OutOfFrames`] — PMM exhausted during root-frame alloc
///   (commit 3).
/// - [`CapError(CapError)`] — pass-through from cap-resolution
///   (commit 3).
/// - [`MmuMapError(MmuError)`] — pass-through from [`Mmu::map`]
///   (commit 3).
/// - [`MmuUnmapError(MmuError)`] — pass-through from [`Mmu::unmap`]
///   (commit 3).
///
/// The wrap variants preserve the underlying [`CapError`] /
/// [`MmuError`] taxonomy without flattening, so capability-side
/// observers see exactly the cap-side or HAL-side failure. The
/// cap-gated wrappers (`cap_create_address_space` / `cap_map` /
/// `cap_unmap`) expose a single unified return type — every
/// cap-resolution failure surfaces as `Err(CapError(_))`, every
/// map failure as `Err(MmuMapError(_))`, etc.
///
/// [`ArenaFull`]: AddressSpaceError::ArenaFull
/// [`StaleHandle`]: AddressSpaceError::StaleHandle
/// [`OutOfFrames`]: AddressSpaceError::OutOfFrames
/// [`CapError(CapError)`]: AddressSpaceError::CapError
/// [`MmuMapError(MmuError)`]: AddressSpaceError::MmuMapError
/// [`MmuUnmapError(MmuError)`]: AddressSpaceError::MmuUnmapError
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum AddressSpaceError {
    /// The arena is full; no free slot for a new address space.
    /// Returned by [`create_address_space`] when every slot in the
    /// underlying [`AddressSpaceArena`] is in use.
    ArenaFull,
    /// The handle does not name a live slot — either never allocated,
    /// already freed, or stale after reuse. Returned by the crate-internal
    /// `destroy_address_space` and by the cap-gated `cap_map` /
    /// `cap_unmap` wrappers when the cap's handle has gone stale.
    StaleHandle,
    /// An isolated management domain already has a live AS for this root.
    DuplicateRoot,
    /// An isolated address space was constructed with a different root.
    RootMismatch,
    /// The permanent per-boot manager has already been claimed.
    IsolatedDomainClaimed,
    /// The bounded exclusive-store budget expired.
    IsolatedClaimExhausted,
    /// An isolated root must carry a fresh, strictly increasing tag.
    InvalidGeneration,
    /// A candidate already has leaves or the next installation would overflow.
    InvalidLeafCount,
    /// A live leaf or rejected detach still prevents retirement.
    IncompleteRetirement,
    /// PMM exhausted: the underlying [`FrameProvider::alloc_frame`]
    /// returned `None`. Returned by [`cap_create_address_space`]
    /// when no physical frame is available for the new root
    /// translation table.
    OutOfFrames,
    /// Capability-resolution failure. Wraps the underlying
    /// [`CapError`] so the caller sees the exact cap-side variant
    /// (`InvalidHandle`, `WrongKind`, `CapsExhausted`, etc.) rather
    /// than a flattened "cap error" discriminator.
    CapError(CapError),
    /// [`Mmu::map`] failure. Wraps the underlying [`MmuError`]
    /// (`OutOfFrames` for intermediate-table allocation,
    /// `AlreadyMapped`, `MisalignedAddress`, `InvalidFlags`, etc.)
    /// without flattening.
    MmuMapError(MmuError),
    /// [`Mmu::unmap`] failure. Wraps the underlying [`MmuError`]
    /// (`NotMapped`, `MisalignedAddress`, etc.) without flattening.
    MmuUnmapError(MmuError),
}

/// Allocate an address space in `arena`.
///
/// The caller constructs the [`AddressSpace<M>`] value first (via
/// [`AddressSpace::wrap_bootstrap`] for the bootstrap AS, or — in
/// T-018 commit 3 — via the `cap_create_address_space` wrapper
/// which calls [`Mmu::create_address_space`] under a cap-gated
/// authority check); this function inserts the value into the arena
/// and returns the typed handle.
///
/// # Errors
///
/// [`AddressSpaceError::ArenaFull`] when every slot is in use.
pub fn create_address_space<M: Mmu>(
    arena: &mut AddressSpaceArena<M>,
    address_space: AddressSpace<M>,
) -> Result<AddressSpaceHandle, AddressSpaceError> {
    arena
        .allocate(address_space)
        .map(AddressSpaceHandle::from_slot)
        .ok_or(AddressSpaceError::ArenaFull)
}

/// Free the address space at `handle`, returning the stored value.
///
/// Reserved for B4+ `cap_revoke(AddressSpaceCap)` — the full destroy
/// path walks the page-table tree, frees every L3 mapping via
/// [`Mmu::unmap`], then frees the L3/L2/L1/L0 frames back to PMM
/// before reaching this function. T-018 commit 3 uses this function
/// for one v1 caller — the rollback path in [`cap_create_address_space`]
/// when cap-table minting fails after a successful arena allocation.
///
/// `pub(crate)`: its only v1 caller is the in-module rollback path, so
/// it is not part of the kernel-facing free-function surface that
/// `mm/mod.rs` re-exports (C2-004 API-coherence fix). Promote to `pub`
/// — and add it to the `mm/mod.rs` `pub use` — when the B4+ per-AS
/// destroy path gives it an out-of-module caller.
///
/// # Errors
///
/// [`AddressSpaceError::StaleHandle`] when `handle` is stale or
/// already freed.
pub(crate) fn destroy_address_space<M: Mmu>(
    arena: &mut AddressSpaceArena<M>,
    handle: AddressSpaceHandle,
) -> Result<AddressSpace<M>, AddressSpaceError> {
    arena
        .free(handle.slot())
        .ok_or(AddressSpaceError::StaleHandle)
}

/// Return a reference to the address space at `handle`, or `None` if
/// stale / freed.
#[must_use]
pub fn get_address_space<M: Mmu>(
    arena: &AddressSpaceArena<M>,
    handle: AddressSpaceHandle,
) -> Option<&AddressSpace<M>> {
    arena.get(handle.slot())
}

/// Reject stale handles and physical aliases before publishing a pinned
/// user context. Boot retains this arena and freezes it before dispatch.
#[must_use]
pub fn unique_root<M: Mmu>(
    arena: &AddressSpaceArena<M>,
    mmu: &M,
    handle: AddressSpaceHandle,
) -> bool {
    let Some(space) = get_address_space(arena, handle) else {
        return false;
    };
    let root = space.root_frame(mmu);
    arena
        .values()
        .filter(|other| other.root_frame(mmu) == root)
        .count()
        == 1
}

/// Return a mutable reference to the address space at `handle`, or
/// `None` if stale / freed.
///
/// `pub(crate)`: used in-module by [`cap_map`] / [`cap_unmap`] and not
/// re-exported from `mm/mod.rs`. Narrowed from `pub` for API coherence
/// (C2-004) — its sibling [`get_address_space`] stays `pub` because it
/// *is* re-exported; the mutable form has no out-of-module caller, and
/// keeping it crate-internal shrinks the cap-bypass-able surface.
pub(crate) fn get_address_space_mut<M: Mmu>(
    arena: &mut AddressSpaceArena<M>,
    handle: AddressSpaceHandle,
) -> Option<&mut AddressSpace<M>> {
    arena.get_mut(handle.slot())
}

// ── Capability-gated wrappers (T-018 commit 3) ────────────────────────────────
//
// Per [ADR-0028 §Decision outcome][adr-0028]: every `Mmu::map` /
// `Mmu::unmap` / `Mmu::create_address_space` call site in the kernel
// goes through a `cap_*` wrapper that resolves a capability first.
// No ambient authority. The wrappers expose a unified
// [`AddressSpaceError`] return type that wraps the underlying
// [`CapError`] / [`MmuError`] taxonomies without flattening.
//
// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md

/// Resolve a capability handle to an [`AddressSpaceHandle`].
///
/// Looks up the cap by handle, validates that its kind is
/// [`CapKind::AddressSpace`], and extracts the typed handle from
/// the [`CapObject::AddressSpace`] variant. Used internally by
/// [`cap_create_address_space`] (to validate parent-cap authority),
/// [`cap_map`], and [`cap_unmap`] (to resolve the target AS).
///
/// **v1 rights model:** this helper checks the cap *kind* only — not
/// the specific rights bits. The v1 design accepts that any
/// `CapKind::AddressSpace` cap grants full mapping authority (map,
/// unmap, activate). Per-operation rights (`MAP`, `UNMAP`,
/// `ACTIVATE`) are deferred to B5+ and will require an ADR. Until
/// that ADR lands, callers must not assume that `CapRights::empty()`
/// restricts what the holder can do with an AS cap.
///
/// # Errors
///
/// - [`AddressSpaceError::CapError(CapError::InvalidHandle)`] when
///   the cap-table lookup fails (stale handle, freed slot).
/// - [`AddressSpaceError::CapError(CapError::WrongKind)`] when the
///   cap exists but its kind is not [`CapKind::AddressSpace`].
fn resolve_address_space_cap(
    table: &CapabilityTable,
    cap_handle: CapHandle,
) -> Result<AddressSpaceHandle, AddressSpaceError> {
    table
        .resolve_typed(
            cap_handle,
            |object| match object {
                CapObject::AddressSpace(handle) => Some(handle),
                _ => None,
            },
            CapRights::empty(),
        )
        .map_err(AddressSpaceError::CapError)
}

/// Capability-gated address-space creation.
///
/// Per [ADR-0028 §Simulation row 1][adr-0028]. The wrapper:
///
/// 1. Looks up `parent_cap_handle` in the capability table and checks its
///    kind. The kernel-init's bootstrap address-space capability is
///    the initial parent. An address-space parent with DERIVE authorizes
///    creation within its rights and derivation-depth limits.
/// 2. Rights + depth checks (preflight, no state change):
///    (2a) parent must hold [`CapRights::DERIVE`] to mint any child
///    cap (mirrors [`CapabilityTable::cap_derive`]'s discipline;
///    returns [`InsufficientRights`] on miss);
///    (2b) `new_rights ⊆ parent_cap.rights` per the no-widening rule
///    of [ADR-0014][adr-0014] (returns [`WidenedRights`] on miss);
///    (2c) `parent_depth + 1 ≤ MAX_DERIVATION_DEPTH` — without this,
///    step 7's `cap_derive` could surface `DerivationTooDeep` **after**
///    the PMM frame has been allocated, leaking it ([`FrameProvider`]
///    has no `free_frame` in v1).
/// 3. **Preflight** the arena + cap-table for capacity. If either
///    is full, return the matching error **before** PMM is
///    touched. This keeps the leak paths (steps 6 / 7) structurally
///    unreachable in **all** BSPs (not just v1's sized arenas) —
///    [`FrameProvider`] has no `free_frame` method, so a downstream
///    capacity failure could otherwise leak the just-allocated
///    root frame. Single-core cooperative semantics make
///    preflight+commit atomic.
/// 4. Allocates a root frame via [`FrameProvider::alloc_frame`].
///    Returns [`OutOfFrames`] on PMM exhaustion; no other state
///    has been mutated at this point.
/// 5. Calls `unsafe { mmu.create_address_space(root) }` to
///    materialise the BSP-specific inner value. The trait method
///    is declared `unsafe fn` at the HAL trait surface (ADR-0009);
///    `root` is page-aligned (statically by [`PhysFrame`]) and
///    zero-filled ([UNSAFE-2026-0026], the PMM contract), satisfying
///    `create_address_space`'s precondition. For the
///    [`bsp-qemu-virt::mmu::QemuVirtMmu`] impl the body is a trivial
///    struct wrap — no MMIO, no system-register write, no memory
///    write — so the call site does not extend any specific
///    audit-log entry's operation field; the SAFETY comment at
///    the call site documents the invariants the HAL trait
///    contract requires.
/// 6. Allocates an arena slot via [`create_address_space`]. The
///    preflight at step 3 guarantees this succeeds in v1.
/// 7. Mints the cap via [`CapabilityTable::cap_derive`], making it a
///    **child** of `parent_cap_handle` in the derivation tree per
///    [ADR-0014][adr-0014]. This is the property that makes
///    revocation cascade: revoking the parent destroys this child.
///    Preflights at steps 2c and 3 guarantee `cap_derive` cannot
///    fail with `DerivationTooDeep` or `CapsExhausted` here; the
///    remaining matchable arm is `InvalidHandle`, which would
///    require the parent slot to be freed between steps 1 and 7 —
///    impossible under v1's single-core cooperative model. The
///    rollback arm (which frees the arena slot but leaks the PMM
///    frame, since [`FrameProvider`] has no `free_frame` in v1)
///    therefore is structurally unreachable in v1; it is retained
///    for type honesty and to keep the call-site behaviour defined
///    if a future change ever moves a check after step 4. A proper
///    `free_frame` on the PMM lands in B4+ per ADR-0035.
///
/// # Errors
///
/// - [`OutOfFrames`] — PMM exhausted at step 4.
/// - [`ArenaFull`] — preflight detected arena full at step 3.
/// - [`CapError(InsufficientRights)`][`CapError(CapError)`] —
///   parent cap lacks `DERIVE`.
/// - [`CapError(WrongKind)`][`CapError(CapError)`] —
///   parent cap is not `CapKind::AddressSpace`.
/// - [`CapError(WidenedRights)`][`CapError(CapError)`] —
///   `new_rights` exceeds parent's rights.
/// - [`CapError(DerivationTooDeep)`][`CapError(CapError)`] —
///   preflight detected `parent_depth + 1 > MAX_DERIVATION_DEPTH`
///   at step 2c. Unreachable in v1 (bootstrap is depth 0; no v1 caller
///   chains AS caps anywhere near the cap).
/// - [`CapError(CapsExhausted)`][`CapError(CapError)`] —
///   preflight detected cap-table full at step 3.
/// - [`CapError(InvalidHandle)`][`CapError(CapError)`] —
///   `parent_cap_handle` lookup failed at step 1.
///
/// [adr-0014]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0014-capability-representation.md
/// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
/// [UNSAFE-2026-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/audits/unsafe-log.md
/// [`OutOfFrames`]: AddressSpaceError::OutOfFrames
/// [`ArenaFull`]: AddressSpaceError::ArenaFull
/// [`CapError(CapError)`]: AddressSpaceError::CapError
/// [`InsufficientRights`]: crate::cap::CapError::InsufficientRights
/// [`WidenedRights`]: crate::cap::CapError::WidenedRights
#[allow(
    clippy::too_many_arguments,
    reason = "cap-gated wrappers thread the full kernel-state surface \
              (table + parent_cap + rights + mmu + pmm + arena) through \
              by reference per the no-ambient-authority discipline; \
              bundling into a struct would obscure the data-flow without \
              reducing argument count at the call site"
)]
pub fn cap_create_address_space<M: Mmu>(
    table: &mut CapabilityTable,
    parent_cap_handle: CapHandle,
    new_rights: CapRights,
    mmu: &M,
    pmm: &mut dyn FrameProvider,
    arena: &mut AddressSpaceArena<M>,
) -> Result<CapHandle, AddressSpaceError> {
    // Step 1: resolve parent-cap, validate kind. No state change.
    let parent_cap = table
        .lookup(parent_cap_handle)
        .map_err(AddressSpaceError::CapError)?;
    if parent_cap.kind() != CapKind::AddressSpace {
        return Err(AddressSpaceError::CapError(CapError::WrongKind));
    }

    // Step 2: rights checks.
    //
    // 2a — DERIVE authority: mirrors [`CapabilityTable::cap_derive`]'s
    //      discipline. A parent cap that does not carry DERIVE cannot
    //      mint a child of any kind, including an AddressSpace cap.
    //      Forward-defensive: in v1 the kernel-init holds the
    //      bootstrap AS cap with all four rights so this branch is
    //      structurally unreachable, but future narrowed AS caps
    //      (Phase-C `Untyped` discipline) will hit it correctly.
    if !parent_cap.rights().contains(CapRights::DERIVE) {
        return Err(AddressSpaceError::CapError(CapError::InsufficientRights));
    }
    // 2b — no-widening check on `new_rights`.
    if !parent_cap.rights().contains(new_rights) {
        return Err(AddressSpaceError::CapError(CapError::WidenedRights));
    }
    // 2c — depth preflight. Without this, step 7's `cap_derive` could
    //      surface `DerivationTooDeep` *after* the PMM frame and arena
    //      slot are committed at steps 4–6, leaking the PMM frame
    //      (FrameProvider has no `free_frame` in v1). Unreachable in
    //      v1 (bootstrap is depth 0) but cheap to verify and keeps the
    //      leak path structurally closed for any future deeply-chained
    //      AS-cap caller. `depth_of` cannot fail here: parent_cap_handle
    //      was just validated by `lookup` at step 1.
    let parent_depth = table
        .depth_of(parent_cap_handle)
        .map_err(AddressSpaceError::CapError)?;
    if (parent_depth as usize).saturating_add(1) > MAX_DERIVATION_DEPTH {
        return Err(AddressSpaceError::CapError(CapError::DerivationTooDeep));
    }

    // Step 3: preflight capacity checks for the arena and cap table.
    //
    // The PMM `alloc_frame` call below (step 4) cannot be rolled
    // back — [`FrameProvider`] has no `free_frame` method in v1;
    // direct `Pmm<N, R>` access would lose BSP-agnosticism at the
    // wrapper surface. To keep the leak paths structurally
    // unreachable in **all** BSPs (not just v1's sized arenas), we
    // verify capacity here, **before** PMM is touched. Under v1's
    // single-core cooperative model there is no race between
    // preflight and the subsequent allocations (the function runs
    // atomically; no peer can mutate `arena` or `table` between the
    // checks below and the alloc/insert calls).
    if arena.is_full() {
        return Err(AddressSpaceError::ArenaFull);
    }
    if table.is_full() {
        return Err(AddressSpaceError::CapError(CapError::CapsExhausted));
    }

    // Step 4: PMM frame for the new root. After the preflight above
    // succeeds, the arena and cap-table allocations downstream
    // (steps 6, 7) cannot fail with capacity errors — so the PMM
    // frame is no longer at risk of leaking.
    let root = pmm.alloc_frame().ok_or(AddressSpaceError::OutOfFrames)?;

    // Step 5: materialise the BSP's address-space value.
    // SAFETY: FrameProvider transferred an initialized, page-aligned root
    // with exclusive backing for this address space's lifetime. No reference
    // to its memory was made before ownership passed to the arena. Numeric
    // alignment alone would not justify constructing a live hardware root.
    // Audit: UNSAFE-2026-0025 + UNSAFE-2026-0026.
    let inner = unsafe { mmu.create_address_space(root) };

    // Step 6: arena slot. Preflight at step 3 guarantees `arena`
    // had a free slot at the start of this function; under the
    // single-core cooperative model nothing has mutated the arena
    // between then and now, so `create_address_space` returns
    // `Ok(handle)` deterministically. The `?` propagation is
    // retained for type honesty and to handle any future change in
    // the arena's contract; it should not fire in v1.
    let handle = create_address_space(arena, AddressSpace::from_mmu_address_space(inner))?;

    // Step 7: mint cap as a *child* of parent_cap_handle. Using
    // cap_derive (not insert_root) wires the new cap into the
    // derivation tree so revoking the parent cascades to it per
    // ADR-0014. cap_derive re-checks DERIVE / no-widening / depth
    // (steps 2a/2b/2c already verified them; the double-check is
    // harmless under single-core cooperative semantics) and pops a
    // free slot (preflight at step 3 guarantees this succeeds). The
    // only remaining matchable arm is `InvalidHandle`, which would
    // require the parent slot to have been freed between steps 1
    // and 7 — impossible in v1's single-thread cooperative model.
    // The rollback arm frees the arena slot; the PMM frame still
    // leaks (FrameProvider has no `free_frame` in v1; a proper
    // free path lands in B4+ per ADR-0035). The arm is retained for
    // type honesty; structurally unreachable in v1.
    match table.cap_derive(
        parent_cap_handle,
        new_rights,
        CapObject::AddressSpace(handle),
    ) {
        Ok(cap_handle) => Ok(cap_handle),
        Err(e) => {
            let _ = destroy_address_space(arena, handle);
            Err(AddressSpaceError::CapError(e))
        }
    }
}

fn flush_after_mutation<M: Mmu>(mmu: &M, target: &M::AddressSpace, token: MapperFlush) {
    if let Err(pending) = token.flush(mmu, target) {
        // The mapping change already committed. Reporting a mutation error
        // here could let the caller free a frame still mapped by the MMU.
        // Use the committing driver for the full sweep. An ADR-0054
        // shared writer synchronizes its entire domain before returning.
        pending.ignore();
        mmu.invalidate_tlb_all();
    }
}

/// Capability-gated mapping installation.
///
/// Per [ADR-0028 §Simulation row 2][adr-0028]. The wrapper resolves
/// the cap and calls [`Mmu::map`] on the live target from the arena.
/// It then discharges the returned [`MapperFlush`] against that target.
/// If the HAL returns a mismatched token after committing the change,
/// the wrapper fully invalidates the driver’s scope before returning success.
///
/// The task loader uses this path to install per-task EL0 mappings.
///
/// # Errors
///
/// - [`CapError(_)`] — cap lookup / kind validation.
/// - [`StaleHandle`] — the cap's [`AddressSpaceHandle`] no longer
///   names a live arena slot (generation mismatch after slot reuse).
/// - [`MmuMapError(MmuError)`] — pass-through from `Mmu::map`
///   (`OutOfFrames` for intermediate-table allocs, `AlreadyMapped`,
///   `MisalignedAddress`, `InvalidFlags`, ...).
///
/// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
/// [`CapError(_)`]: AddressSpaceError::CapError
/// [`StaleHandle`]: AddressSpaceError::StaleHandle
/// [`MmuMapError(MmuError)`]: AddressSpaceError::MmuMapError
#[allow(
    clippy::too_many_arguments,
    reason = "cap-gated wrappers thread the full kernel-state surface \
              (table + cap + mmu + pmm + arena + va + pa + flags) through \
              by reference per the no-ambient-authority discipline; \
              bundling into a struct would obscure the data-flow without \
              reducing argument count at the call site"
)]
pub fn cap_map<M: Mmu>(
    table: &CapabilityTable,
    cap_handle: CapHandle,
    mmu: &M,
    pmm: &mut dyn FrameProvider,
    arena: &mut AddressSpaceArena<M>,
    va: VirtAddr,
    pa: PhysFrame,
    flags: MappingFlags,
) -> Result<(), AddressSpaceError> {
    let handle = resolve_address_space_cap(table, cap_handle)?;
    let address_space =
        get_address_space_mut(arena, handle).ok_or(AddressSpaceError::StaleHandle)?;
    let token = mmu
        .map(address_space.inner_mut(), va, pa, flags, pmm)
        .map_err(AddressSpaceError::MmuMapError)?;
    flush_after_mutation(mmu, address_space.inner(), token);
    Ok(())
}

/// Capability-gated mapping removal.
///
/// Per [ADR-0028 §Simulation row 2][adr-0028]. Mirrors [`cap_map`]
/// inversely: resolve the cap, `&mut AddressSpace<M>` from the
/// arena, call [`Mmu::unmap`], discharge the flush token, return
/// the orphaned [`PhysFrame`] for caller-side handling (typically
/// PMM `free_frame` once `cap_revoke(MemoryRegionCap)` lands in
/// B4+; v1's T-018 tests just verify the return value matches the
/// originally-mapped PA).
///
/// The intermediate L1/L2/L3 frames that become orphaned when the
/// last L3 page in a subtree is unmapped are deferred to the per-AS
/// destroy path (B4+); T-018 wires the per-page unmap discipline
/// only.
///
/// # Errors
///
/// - [`CapError(_)`] — cap lookup / kind validation.
/// - [`StaleHandle`] — the cap's [`AddressSpaceHandle`] no longer
///   names a live arena slot.
/// - [`MmuUnmapError(MmuError)`] — pass-through from `Mmu::unmap`
///   (`NotMapped`, `MisalignedAddress`, ...).
///
/// [adr-0028]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0028-address-space-data-structure.md
/// [`CapError(_)`]: AddressSpaceError::CapError
/// [`StaleHandle`]: AddressSpaceError::StaleHandle
/// [`MmuUnmapError(MmuError)`]: AddressSpaceError::MmuUnmapError
pub fn cap_unmap<M: Mmu>(
    table: &CapabilityTable,
    cap_handle: CapHandle,
    mmu: &M,
    arena: &mut AddressSpaceArena<M>,
    va: VirtAddr,
) -> Result<PhysFrame, AddressSpaceError> {
    let handle = resolve_address_space_cap(table, cap_handle)?;
    let address_space =
        get_address_space_mut(arena, handle).ok_or(AddressSpaceError::StaleHandle)?;
    let (token, pa) = mmu
        .unmap(address_space.inner_mut(), va)
        .map_err(AddressSpaceError::MmuUnmapError)?;
    flush_after_mutation(mmu, address_space.inner(), token);
    Ok(pa)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests may use pragmas forbidden in production kernel code"
)]
mod tests {
    use super::{
        cap_create_address_space, cap_map, cap_unmap, create_address_space, destroy_address_space,
        get_address_space, get_address_space_mut, resolve_address_space_cap, AddressSpace,
        AddressSpaceArena, AddressSpaceError,
    };
    use crate::cap::{CapError, CapObject, CapRights, Capability, CapabilityTable};
    use tyrne_hal::{mmu::Mmu, MappingFlags, MmuError, PhysAddr, PhysFrame, VirtAddr};
    use tyrne_test_hal::{
        BlockMappedMmu, FakeMmu, OutOfFramesMmu, VecFrameProvider, ZeroedFrameBacking,
    };

    fn frame(addr: usize) -> PhysFrame {
        PhysFrame::from_aligned(PhysAddr(addr)).expect("test addr must be page-aligned")
    }

    /// Construct an opaque fake address-space value for wrapping tests.
    fn fake_inner(mmu: &FakeMmu, root: PhysFrame) -> <FakeMmu as Mmu>::AddressSpace {
        // SAFETY: the aligned frame is an opaque identity in this fake.
        // FakeMmu neither dereferences it nor installs a hardware root.
        unsafe { mmu.create_address_space(root) }
    }

    #[test]
    fn committed_mismatch_uses_full_scope_and_preserves_leaf_result() {
        let mmu = FakeMmu::new();
        let mut target = fake_inner(&mmu, frame(0x4000));
        let wrong = frame(0x8000);
        let va = VirtAddr(0x1000);
        let page = frame(0x2000);
        let flags = MappingFlags::USER;
        let mut frames = VecFrameProvider::default();
        let installed = mmu.map(&mut target, va, page, flags, &mut frames).unwrap();
        // Simulate a disagreement after commit. The conservative full
        // recovery is also responsible for the original obligation.
        installed.ignore();
        super::flush_after_mutation(&mmu, &target, tyrne_hal::MapperFlush::new(va, wrong));
        assert_eq!(mmu.tlb_all_count(), 1);
        assert_eq!(mmu.translate(&target, va), Ok((page, flags)));
        let (removed, actual) = mmu.unmap(&mut target, va).unwrap();
        removed.ignore();
        super::flush_after_mutation(&mmu, &target, tyrne_hal::MapperFlush::new(va, wrong));
        assert_eq!(actual, page);
        assert_eq!(mmu.translate(&target, va), Err(MmuError::NotMapped));
        assert!(mmu.tlb_address_invalidations().is_empty());
        assert_eq!(mmu.tlb_all_count(), 2);
    }

    impl super::isolated::IsolatedDriver for FakeMmu {
        type Candidate = Self::AddressSpace;

        fn into_empty(space: Self::Candidate) -> Option<Self::AddressSpace> {
            (space.mapping_count() == 0).then_some(space)
        }

        fn generation(space: &Self::AddressSpace) -> u32 {
            space.isolated_generation
        }

        fn detach_and_sweep(&self, space: &Self::AddressSpace) -> bool {
            space.complete_detach && space.mapping_count() == 0
        }
    }

    fn simulated(identity: usize) -> super::isolated::Isolated<FakeMmu> {
        super::isolated::Isolated::simulated(core::num::NonZeroUsize::new(identity).unwrap())
    }

    fn tagged(mmu: &FakeMmu, root: PhysFrame, generation: u32) -> <FakeMmu as Mmu>::AddressSpace {
        let mut space = fake_inner(mmu, root);
        space.isolated_generation = generation;
        space
    }

    #[test]
    fn isolated_rejects_populated_candidate_before_committing_generation() {
        let mmu = FakeMmu::new();
        let root = frame(0x4000);
        let mut store = simulated(1);
        let mut initial = tagged(&mmu, root, 1);
        mmu.map(
            &mut initial,
            VirtAddr(0x1000),
            frame(0x2000),
            MappingFlags::USER,
            &mut VecFrameProvider::default(),
        )
        .unwrap()
        .ignore();
        assert!(matches!(
            store.register(&mmu, root, || initial),
            Err(AddressSpaceError::InvalidLeafCount)
        ));
        let id = store
            .register(&mmu, root, || tagged(&mmu, root, 1))
            .unwrap();
        store.retire(&mmu, id).unwrap();
    }

    #[test]
    fn isolated_generation_and_retirement_require_driver_completion() {
        let mmu = FakeMmu::new();
        let root = frame(0x4000);
        let mut store = simulated(1);
        assert!(matches!(
            store.register(&mmu, root, || fake_inner(&mmu, root)),
            Err(AddressSpaceError::InvalidGeneration)
        ));
        let id = store
            .register(&mmu, root, || {
                let mut space = tagged(&mmu, root, 1);
                space.complete_detach = false;
                space
            })
            .unwrap();
        assert_eq!(
            store.retire(&mmu, id),
            Err(AddressSpaceError::IncompleteRetirement)
        );
        assert!(store.resolve(&mmu, id).is_ok());
    }

    #[test]
    fn isolated_same_root_reuse_and_partial_batches() {
        for full in [false, true] {
            let mmu = if full {
                FakeMmu::new().with_full_invalidation()
            } else {
                FakeMmu::new()
            };
            let mut store = simulated(1);
            let root = frame(0x4000);
            let mut frames = VecFrameProvider::default();
            let id = store
                .register(&mmu, root, || tagged(&mmu, root, 1))
                .unwrap();
            let pages = [VirtAddr(0x1000), VirtAddr(0x2000)];
            for page in pages {
                store
                    .map(
                        id,
                        &mmu,
                        &mut frames,
                        page,
                        frame(page.0),
                        MappingFlags::USER,
                    )
                    .unwrap();
            }
            assert_eq!(
                store.retire(&mmu, id),
                Err(AddressSpaceError::IncompleteRetirement)
            );
            let before = mmu.tlb_all_count();
            assert_eq!(before, u64::from(full) * 2);
            assert_eq!(
                store.unmap_pair(id, &mmu, pages),
                [Ok(frame(0x1000)), Ok(frame(0x2000))]
            );
            assert_eq!(mmu.tlb_all_count(), before + 1);
            store
                .map(
                    id,
                    &mmu,
                    &mut frames,
                    pages[1],
                    frame(0x3000),
                    MappingFlags::USER,
                )
                .unwrap();
            let before = mmu.tlb_all_count();
            let [missing, removed] = store.unmap_pair(id, &mmu, pages);
            assert!(missing.is_err());
            assert_eq!(removed, Ok(frame(0x3000)));
            assert!(store.unmap_pair(id, &mmu, pages).iter().all(Result::is_err));
            assert_eq!(mmu.tlb_all_count(), before + 1);
            store.retire(&mmu, id).unwrap();
            assert!(matches!(
                store.register(&mmu, root, || tagged(&mmu, root, 1)),
                Err(AddressSpaceError::InvalidGeneration)
            ));
            let fresh = store
                .register(&mmu, root, || tagged(&mmu, root, 2))
                .unwrap();
            assert!(fresh != id, "retired registration reused");
            assert!(store.resolve(&mmu, id).is_err());
            assert!(store.unmap(id, &mmu, pages[1]).is_err());
            assert!(store.retire(&mmu, id).is_err());
            assert!(store.resolve(&mmu, fresh).is_ok());
            assert_eq!(mmu.tlb_all_count(), before + 1);
            store.retire(&mmu, fresh).unwrap();
        }
    }

    #[test]
    fn isolated_registration_cannot_cross_domains() {
        // Each simulated MMU owns its own context. Match the numerical root
        // and slot generations so only the domain distinguishes the grants.
        let first_mmu = FakeMmu::new();
        let mmu = FakeMmu::new();
        let mut first = simulated(1);
        let mut second = simulated(2);
        let root = frame(0x4000);
        let first_id = first
            .register(&first_mmu, root, || tagged(&first_mmu, root, 1))
            .unwrap();
        let second_id = second
            .register(&mmu, root, || tagged(&mmu, root, 1))
            .unwrap();
        let va = VirtAddr(0x1000);
        let leaf = frame(0x2000);

        assert!(matches!(
            second.resolve(&mmu, first_id),
            Err(AddressSpaceError::StaleHandle)
        ));
        assert_eq!(
            second.map(
                first_id,
                &mmu,
                &mut VecFrameProvider::default(),
                va,
                leaf,
                MappingFlags::USER
            ),
            Err(AddressSpaceError::StaleHandle)
        );
        assert_eq!(
            second.unmap(first_id, &mmu, va),
            Err(AddressSpaceError::StaleHandle)
        );
        assert_eq!(
            second.unmap_pair(first_id, &mmu, [va, VirtAddr(0x2000)]),
            [Err(AddressSpaceError::StaleHandle); 2]
        );
        assert_eq!(
            second.retire(&mmu, first_id),
            Err(AddressSpaceError::StaleHandle)
        );
        assert!(second.resolve(&mmu, second_id).is_ok());
        assert_eq!(mmu.tlb_all_count(), 0);
        assert!(mmu.tlb_address_invalidations().is_empty());
    }

    #[test]
    fn isolated_duplicate_root_is_rejected_before_construction() {
        let mmu = FakeMmu::new();
        let mut store = simulated(1);
        let root = frame(0x4000);
        let id = store
            .register(&mmu, root, || tagged(&mmu, root, 1))
            .unwrap();
        let duplicate = store.register(&mmu, root, || panic!("duplicate constructor called"));
        assert!(matches!(duplicate, Err(AddressSpaceError::DuplicateRoot)));
        assert_eq!(
            mmu.address_space_root(store.resolve(&mmu, id).unwrap()),
            root
        );
    }

    #[test]
    fn isolated_registration_refuses_root_mismatch_and_checks_capacity_first() {
        let mmu = FakeMmu::new();
        let mut store = simulated(1);
        let mismatch = store.register(&mmu, frame(0x1000), || fake_inner(&mmu, frame(0x2000)));
        assert!(matches!(mismatch, Err(AddressSpaceError::RootMismatch)));

        for i in 1..=super::ADDRESS_SPACE_ARENA_CAPACITY {
            let root = frame(i * tyrne_hal::PAGE_SIZE);
            assert!(store
                .register(&mmu, root, || tagged(&mmu, root, u32::try_from(i).unwrap()))
                .is_ok());
        }
        let extra = frame(0x10000);
        assert!(matches!(
            store.register(&mmu, extra, || panic!(
                "exhausted registration called constructor"
            )),
            Err(AddressSpaceError::ArenaFull)
        ));
    }

    #[test]
    fn wrap_bootstrap_returns_address_space_with_root() {
        // Pin ADR-0028 §Simulation row 0: given a BSP-side
        // M::AddressSpace value constructed from a root frame,
        // `AddressSpace::wrap_bootstrap(inner)` returns a kernel-object
        // value whose `root_frame()` matches the original root.
        let mmu = FakeMmu::new();
        let root = frame(0x4000_0000);
        let inner = fake_inner(&mmu, root);

        let address_space: AddressSpace<FakeMmu> = AddressSpace::wrap_bootstrap(inner);

        assert_eq!(address_space.root_frame(&mmu), root);
    }

    #[test]
    fn physical_root_alias_is_not_a_distinct_user_domain() {
        let mmu = FakeMmu::new();
        let mut arena = AddressSpaceArena::new();
        let root = frame(0x4000_0000);
        let space = || AddressSpace::wrap_bootstrap(fake_inner(&mmu, root));
        let a = create_address_space(&mut arena, space()).unwrap();
        assert!(super::unique_root(&arena, &mmu, a));
        let b = create_address_space(&mut arena, space()).unwrap();
        assert_ne!(a, b);
        assert!(!super::unique_root(&arena, &mmu, a));
        assert!(!super::unique_root(&arena, &mmu, b));
        destroy_address_space(&mut arena, b).unwrap();
        assert!(!super::unique_root(&arena, &mmu, b));
    }

    #[test]
    fn arena_alloc_returns_distinct_handles() {
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();

        let as_a = AddressSpace::wrap_bootstrap(fake_inner(&mmu, frame(0x4000_0000)));
        let as_b = AddressSpace::wrap_bootstrap(fake_inner(&mmu, frame(0x4000_1000)));

        let h_a = create_address_space(&mut arena, as_a).unwrap();
        let h_b = create_address_space(&mut arena, as_b).unwrap();

        assert_ne!(h_a, h_b, "distinct allocs produce distinct handles");
        assert_eq!(
            get_address_space(&arena, h_a).map(|a| a.root_frame(&mmu)),
            Some(frame(0x4000_0000))
        );
        assert_eq!(
            get_address_space(&arena, h_b).map(|a| a.root_frame(&mmu)),
            Some(frame(0x4000_1000))
        );
    }

    #[test]
    fn arena_get_with_stale_handle_returns_none() {
        // Pin the generation-tag contract: alloc + free + alloc-again
        // at the same slot; the original handle's generation no longer
        // matches the slot's, and `get` returns None.
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();

        let first = AddressSpace::wrap_bootstrap(fake_inner(&mmu, frame(0x4000_0000)));
        let h_first = create_address_space(&mut arena, first).unwrap();

        let _removed = destroy_address_space(&mut arena, h_first).unwrap();

        // After free, the original handle no longer resolves.
        assert!(get_address_space(&arena, h_first).is_none());
        assert!(get_address_space_mut(&mut arena, h_first).is_none());

        // Slot reuse: alloc-again returns a handle with a different
        // generation tag, even if it picks the same slot index.
        let second = AddressSpace::wrap_bootstrap(fake_inner(&mmu, frame(0x4000_1000)));
        let h_second = create_address_space(&mut arena, second).unwrap();
        assert_ne!(
            h_first, h_second,
            "slot reuse must produce a distinct handle (generation tag bumped)"
        );

        // The new handle resolves; the stale one still does not.
        assert_eq!(
            get_address_space(&arena, h_second).map(|a| a.root_frame(&mmu)),
            Some(frame(0x4000_1000))
        );
        assert!(get_address_space(&arena, h_first).is_none());
    }

    #[test]
    fn arena_full_returns_arena_full_error() {
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();

        // Fill the arena to ADDRESS_SPACE_ARENA_CAPACITY.
        for i in 0..super::ADDRESS_SPACE_ARENA_CAPACITY {
            let inner = fake_inner(&mmu, frame(0x4000_0000 + i * 0x1000));
            create_address_space(&mut arena, AddressSpace::wrap_bootstrap(inner))
                .expect("arena fill within capacity must succeed");
        }

        // One more should fail with `ArenaFull`.
        let overflow_inner = fake_inner(&mmu, frame(0x4001_0000));
        let result = create_address_space(&mut arena, AddressSpace::wrap_bootstrap(overflow_inner));
        assert_eq!(result, Err(AddressSpaceError::ArenaFull));
    }

    #[test]
    fn destroy_with_stale_handle_returns_stale_handle_error() {
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();

        let inner = fake_inner(&mmu, frame(0x4000_0000));
        let handle = create_address_space(&mut arena, AddressSpace::wrap_bootstrap(inner)).unwrap();

        // First free succeeds.
        destroy_address_space(&mut arena, handle).unwrap();

        // Second free returns StaleHandle (the handle is no longer live).
        // `assert_eq!` on Result<AddressSpace<M>, _> would need `Debug +
        // PartialEq` on `AddressSpace<M>`, which would require an `M::AddressSpace:
        // Debug + PartialEq` bound that the [`Mmu`] trait does not impose. Use
        // `matches!` to match on the error discriminant without comparing the Ok
        // variant.
        let result = destroy_address_space(&mut arena, handle);
        assert!(
            matches!(result, Err(AddressSpaceError::StaleHandle)),
            "expected Err(StaleHandle) on double-free of the same handle"
        );
    }

    #[test]
    fn inner_accessors_provide_borrow_and_borrow_mut() {
        // Crate-internal `inner()` / `inner_mut()` are tested through
        // `root_frame` (which uses `inner()`) and a manual mutable
        // borrow round-trip that mirrors how the T-018 commit 3
        // cap-gated wrappers will use `inner_mut()`.
        let mmu = FakeMmu::new();
        let mut address_space: AddressSpace<FakeMmu> =
            AddressSpace::wrap_bootstrap(fake_inner(&mmu, frame(0x4000_0000)));

        // `inner()` shape (via `root_frame`): borrows immutably, returns the root.
        assert_eq!(address_space.root_frame(&mmu), frame(0x4000_0000));

        // `inner_mut()` shape: borrow returns the BSP-specific value;
        // the borrow ends at scope end so subsequent reads are fine.
        let _inner_mut = address_space.inner_mut();

        // The address space is still readable after `inner_mut` drops.
        assert_eq!(address_space.root_frame(&mmu), frame(0x4000_0000));
    }

    // ── Cap-gated wrapper tests (commit 3) ────────────────────────────────────

    /// Set up: a `CapabilityTable` holding the bootstrap AS cap.
    /// Returns `(table, bootstrap_cap_handle, bootstrap_as_handle, mmu, arena)`.
    /// Used by every cap-wrapper test to avoid repeating the boilerplate.
    fn bootstrap_setup() -> (
        CapabilityTable,
        crate::cap::CapHandle,
        super::AddressSpaceHandle,
        FakeMmu,
        AddressSpaceArena<FakeMmu>,
    ) {
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();
        let mut table = CapabilityTable::new();

        // Wrap the fake bootstrap address space and allocate its arena slot.
        let bootstrap_inner = fake_inner(&mmu, frame(0x4000_0000));
        let bootstrap_as = AddressSpace::wrap_bootstrap(bootstrap_inner);
        let as_handle = create_address_space(&mut arena, bootstrap_as).unwrap();

        // Mint the bootstrap AS cap. All rights (the kernel-init holds
        // full authority over the bootstrap AS).
        let bootstrap_cap = Capability::new(
            CapRights::DUPLICATE | CapRights::DERIVE | CapRights::REVOKE | CapRights::TRANSFER,
            CapObject::AddressSpace(as_handle),
        );
        let cap_handle = table.insert_root(bootstrap_cap).unwrap();

        (table, cap_handle, as_handle, mmu, arena)
    }

    #[test]
    fn resolve_address_space_cap_returns_handle_on_correct_kind() {
        let (table, cap_handle, as_handle, _mmu, _arena) = bootstrap_setup();
        let resolved = resolve_address_space_cap(&table, cap_handle).unwrap();
        assert_eq!(resolved, as_handle);
    }

    #[test]
    fn resolve_address_space_cap_accepts_empty_v1_rights() {
        let (mut table, _, handle, _, _) = bootstrap_setup();
        let restricted = table
            .insert_root(Capability::new(
                CapRights::empty(),
                CapObject::AddressSpace(handle),
            ))
            .unwrap();

        assert_eq!(resolve_address_space_cap(&table, restricted), Ok(handle));
    }

    #[test]
    fn resolve_address_space_cap_returns_wrong_kind_on_endpoint_cap() {
        // Mint a non-AS cap (Endpoint) and try to resolve it as an AS cap.
        let mut table = CapabilityTable::new();
        let ep_handle = crate::obj::EndpointHandle::test_handle(0, 0);
        let ep_cap = Capability::new(CapRights::empty(), CapObject::Endpoint(ep_handle));
        let cap_handle = table.insert_root(ep_cap).unwrap();

        let result = resolve_address_space_cap(&table, cap_handle);
        assert!(matches!(
            result,
            Err(AddressSpaceError::CapError(CapError::WrongKind))
        ));
    }

    #[test]
    fn cap_create_address_space_consumes_one_pmm_frame_and_mints_cap() {
        let mut backing = ZeroedFrameBacking::<2>::default();
        let (mut table, parent_cap, _bootstrap_as, mmu, mut arena) = bootstrap_setup();
        // PMM has exactly two frames available; we expect cap_create to
        // consume one of them.
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };
        let pmm_before = pmm.remaining();

        let new_cap = cap_create_address_space(
            &mut table,
            parent_cap,
            CapRights::empty(),
            &mmu,
            &mut pmm,
            &mut arena,
        )
        .expect("cap_create with healthy PMM + arena + table must succeed");

        // Exactly one frame consumed.
        assert_eq!(pmm.remaining(), pmm_before - 1);

        // The new cap resolves to a fresh AS handle (distinct from
        // bootstrap).
        let new_as_handle = resolve_address_space_cap(&table, new_cap).unwrap();
        assert!(get_address_space(&arena, new_as_handle).is_some());
    }

    #[test]
    fn cap_create_address_space_returns_out_of_frames_on_pmm_exhaustion() {
        let (mut table, parent_cap, _, mmu, mut arena) = bootstrap_setup();
        let mut pmm = VecFrameProvider::default(); // PMM pre-drained

        let result = cap_create_address_space(
            &mut table,
            parent_cap,
            CapRights::empty(),
            &mmu,
            &mut pmm,
            &mut arena,
        );

        assert!(matches!(result, Err(AddressSpaceError::OutOfFrames)));
        // PMM still empty; arena and table unchanged (fail-fast before
        // any mutation).
        assert_eq!(pmm.remaining(), 0);
    }

    #[test]
    fn cap_create_address_space_rejects_wrong_parent_kind() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        // Parent cap is an Endpoint cap, not an AS cap.
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();
        let mut table = CapabilityTable::new();
        let ep_handle = crate::obj::EndpointHandle::test_handle(0, 0);
        let ep_cap = Capability::new(
            CapRights::DUPLICATE | CapRights::DERIVE,
            CapObject::Endpoint(ep_handle),
        );
        let ep_cap_handle = table.insert_root(ep_cap).unwrap();
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };

        let result = cap_create_address_space(
            &mut table,
            ep_cap_handle,
            CapRights::empty(),
            &mmu,
            &mut pmm,
            &mut arena,
        );

        assert!(matches!(
            result,
            Err(AddressSpaceError::CapError(CapError::WrongKind))
        ));
        // PMM untouched (validation rejects before alloc).
        assert_eq!(pmm.remaining(), 1);
    }

    #[test]
    fn cap_create_address_space_rejects_widened_rights() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        // Parent has DERIVE but not DUPLICATE; child cannot request
        // DUPLICATE (widening). Note: parent MUST have DERIVE to even
        // attempt the widen check — the DERIVE check fires first per
        // `cap_create_address_space`'s step 2a; this test isolates the
        // widening-rights branch (step 2b).
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();
        let mut table = CapabilityTable::new();
        let bootstrap_inner = fake_inner(&mmu, frame(0x4000_0000));
        let bootstrap_as = AddressSpace::wrap_bootstrap(bootstrap_inner);
        let as_handle = create_address_space(&mut arena, bootstrap_as).unwrap();
        let derive_only_cap = Capability::new(
            CapRights::DERIVE, // can derive a child but cannot grant DUPLICATE
            CapObject::AddressSpace(as_handle),
        );
        let derive_only_cap_handle = table.insert_root(derive_only_cap).unwrap();
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };

        let result = cap_create_address_space(
            &mut table,
            derive_only_cap_handle,
            CapRights::DUPLICATE, // trying to widen — parent lacks DUPLICATE
            &mmu,
            &mut pmm,
            &mut arena,
        );

        assert!(matches!(
            result,
            Err(AddressSpaceError::CapError(CapError::WidenedRights))
        ));
        assert_eq!(pmm.remaining(), 1);
    }

    #[test]
    fn cap_create_address_space_rejects_missing_derive() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        // Parent has empty rights — no DERIVE authority. The wrapper
        // must reject with InsufficientRights before touching PMM.
        // Mirrors `CapabilityTable::cap_derive`'s discipline.
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();
        let mut table = CapabilityTable::new();
        let bootstrap_inner = fake_inner(&mmu, frame(0x4000_0000));
        let bootstrap_as = AddressSpace::wrap_bootstrap(bootstrap_inner);
        let as_handle = create_address_space(&mut arena, bootstrap_as).unwrap();
        let no_derive_cap = Capability::new(CapRights::empty(), CapObject::AddressSpace(as_handle));
        let no_derive_cap_handle = table.insert_root(no_derive_cap).unwrap();
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };

        let result = cap_create_address_space(
            &mut table,
            no_derive_cap_handle,
            CapRights::empty(),
            &mmu,
            &mut pmm,
            &mut arena,
        );

        assert!(matches!(
            result,
            Err(AddressSpaceError::CapError(CapError::InsufficientRights))
        ));
        // Preflight rejected before PMM was touched.
        assert_eq!(pmm.remaining(), 1);
    }

    #[test]
    fn cap_map_installs_mapping_and_flushes_tlb() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        let (mut table, bootstrap_cap, bootstrap_as, mmu, mut arena) = bootstrap_setup();
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };
        let task_cap = cap_create_address_space(
            &mut table,
            bootstrap_cap,
            CapRights::empty(),
            &mmu,
            &mut pmm,
            &mut arena,
        )
        .unwrap();
        let task_as = super::resolve_address_space_cap(&table, task_cap).unwrap();
        let va = VirtAddr(0x0001_0000);
        let boot_frame = frame(0x7000_0000);
        let task_frame = frame(0x7000_1000);

        for (cap, pa) in [(bootstrap_cap, boot_frame), (task_cap, task_frame)] {
            cap_map(
                &table,
                cap,
                &mmu,
                &mut pmm,
                &mut arena,
                va,
                pa,
                MappingFlags::WRITE,
            )
            .unwrap();
        }

        for (handle, pa) in [(bootstrap_as, boot_frame), (task_as, task_frame)] {
            let target = get_address_space(&arena, handle).unwrap();
            assert_eq!(
                mmu.translate(target.inner(), va),
                Ok((pa, MappingFlags::WRITE))
            );
        }
        assert_eq!(
            cap_unmap(&table, task_cap, &mmu, &mut arena, va),
            Ok(task_frame)
        );
        let bootstrap = get_address_space(&arena, bootstrap_as).unwrap();
        assert_eq!(
            mmu.translate(bootstrap.inner(), va),
            Ok((boot_frame, MappingFlags::WRITE))
        );
        assert_eq!(mmu.tlb_address_invalidations(), vec![va, va, va]);
        assert_eq!(mmu.tlb_all_count(), 0);
    }

    #[test]
    fn cap_map_and_unmap_preserve_committed_results_when_full_invalidation_is_required() {
        let (table, cap, handle, mmu, mut arena) = bootstrap_setup();
        let mmu = mmu.with_full_invalidation();
        let mut frames = VecFrameProvider::default();
        let va = VirtAddr(0x0001_0000);
        let pa = frame(0x7000_0000);

        assert_eq!(
            cap_map(
                &table,
                cap,
                &mmu,
                &mut frames,
                &mut arena,
                va,
                pa,
                MappingFlags::WRITE
            ),
            Ok(())
        );
        let target = get_address_space(&arena, handle).unwrap();
        assert_eq!(
            mmu.translate(target.inner(), va),
            Ok((pa, MappingFlags::WRITE))
        );
        assert_eq!(mmu.tlb_all_count(), 1);

        assert_eq!(cap_unmap(&table, cap, &mmu, &mut arena, va), Ok(pa));
        let target = get_address_space(&arena, handle).unwrap();
        assert_eq!(mmu.translate(target.inner(), va), Err(MmuError::NotMapped));
        assert_eq!(mmu.tlb_all_count(), 2);
        assert!(mmu.tlb_address_invalidations().is_empty());
    }

    #[test]
    fn cap_map_wraps_mmu_error_passthrough() {
        let (table, bootstrap_cap, _, mmu, mut arena) = bootstrap_setup();
        let mut pmm = VecFrameProvider::default();
        // FakeMmu::map returns MisalignedAddress for non-page-aligned VAs.
        let bad_va = VirtAddr(0x0001_0001);
        let pa = frame(0x7000_0000);

        let result = cap_map(
            &table,
            bootstrap_cap,
            &mmu,
            &mut pmm,
            &mut arena,
            bad_va,
            pa,
            MappingFlags::WRITE,
        );

        assert!(matches!(
            result,
            Err(AddressSpaceError::MmuMapError(MmuError::MisalignedAddress))
        ));
    }

    #[test]
    fn cap_map_rejects_wrong_kind() {
        // Use an Endpoint cap with cap_map; expect WrongKind.
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();
        let mut table = CapabilityTable::new();
        let ep_handle = crate::obj::EndpointHandle::test_handle(0, 0);
        let ep_cap = Capability::new(CapRights::empty(), CapObject::Endpoint(ep_handle));
        let ep_cap_handle = table.insert_root(ep_cap).unwrap();
        let mut pmm = VecFrameProvider::default();

        let result = cap_map(
            &table,
            ep_cap_handle,
            &mmu,
            &mut pmm,
            &mut arena,
            VirtAddr(0x0001_0000),
            frame(0x7000_0000),
            MappingFlags::WRITE,
        );

        assert!(matches!(
            result,
            Err(AddressSpaceError::CapError(CapError::WrongKind))
        ));
    }

    #[test]
    fn cap_unmap_returns_unmapped_frame() {
        let (table, bootstrap_cap, _, mmu, mut arena) = bootstrap_setup();
        let mut pmm = VecFrameProvider::default();
        let va = VirtAddr(0x0001_0000);
        let pa = frame(0x7000_0000);

        // Install a mapping first.
        cap_map(
            &table,
            bootstrap_cap,
            &mmu,
            &mut pmm,
            &mut arena,
            va,
            pa,
            MappingFlags::WRITE,
        )
        .unwrap();

        // Now unmap it; the returned PhysFrame must match the original PA.
        let unmapped = cap_unmap(&table, bootstrap_cap, &mmu, &mut arena, va).unwrap();
        assert_eq!(unmapped, pa);

        // The flush token from unmap was discharged, so we should see
        // two flush calls now (one from map, one from unmap).
        assert_eq!(mmu.tlb_address_invalidations(), vec![va, va]);
    }

    #[test]
    fn cap_unmap_wraps_mmu_error_passthrough() {
        let (table, bootstrap_cap, _, mmu, mut arena) = bootstrap_setup();
        let va = VirtAddr(0x0001_0000);

        // Unmap something that was never mapped — FakeMmu returns NotMapped.
        let result = cap_unmap(&table, bootstrap_cap, &mmu, &mut arena, va);
        assert!(matches!(
            result,
            Err(AddressSpaceError::MmuUnmapError(MmuError::NotMapped))
        ));
    }

    // ── MR-018: pin the `Mmu::map` failure contract through `cap_map` ──────────
    //
    // `FakeMmu` has a flat-HashMap design with no intermediate page
    // tables, so it cannot model `MmuError::OutOfFrames` during table
    // allocation or `MmuError::AlreadyMapped` from a block descriptor.
    // These are two clauses of the
    // `Mmu::map` failure contract that `cap_map` rides for unsafe-free
    // callers (C2-006). The sibling test-hal stream's `OutOfFramesMmu` /
    // `BlockMappedMmu` decorators inject exactly those failures *before*
    // any address-space mutation and *without* consuming `pa`. These
    // tests drive `cap_map` through both clauses and assert the wrapper
    // surfaces the error, does not consume the leaf `pa`, and leaves no
    // mapping behind.

    /// Generic cap-wrapper setup over an arbitrary `M: Mmu`. Builds a
    /// bootstrap address space in `arena`, mints a full-rights cap for
    /// it in a fresh `CapabilityTable`, and returns
    /// `(table, cap_handle, arena)`. Mirrors `bootstrap_setup` but is
    /// parametric in the MMU type so the failure-injecting decorators
    /// can be threaded through `cap_map` as `M`.
    fn bootstrap_setup_generic<M: Mmu>(
        mmu: &M,
    ) -> (CapabilityTable, crate::cap::CapHandle, AddressSpaceArena<M>) {
        let mut arena: AddressSpaceArena<M> = AddressSpaceArena::new();
        let mut table = CapabilityTable::new();

        // SAFETY:
        // (a) `Mmu::create_address_space` is `unsafe` at the trait boundary,
        //     so this call site discharges the contract manually.
        // (b) `frame(0x4000_0000)` is page-aligned, and these decorators
        //     delegate to `FakeMmu`, a host-side mock that only stores the
        //     `PhysFrame` and never dereferences `root` — no UB.
        // (c) A local safe shim would hide, not remove, the trait-level
        //     `unsafe` contract and weaken audit visibility at the call site.
        let bootstrap_inner = unsafe { mmu.create_address_space(frame(0x4000_0000)) };
        let bootstrap_as = AddressSpace::wrap_bootstrap(bootstrap_inner);
        let as_handle = create_address_space(&mut arena, bootstrap_as).unwrap();

        let bootstrap_cap = Capability::new(
            CapRights::DUPLICATE | CapRights::DERIVE | CapRights::REVOKE | CapRights::TRANSFER,
            CapObject::AddressSpace(as_handle),
        );
        let cap_handle = table.insert_root(bootstrap_cap).unwrap();

        (table, cap_handle, arena)
    }

    #[test]
    fn cap_map_propagates_intermediate_out_of_frames_and_does_not_consume_pa() {
        // C2-006: drive `cap_map` through the `Mmu::map` clause-3
        // intermediate-frame `OutOfFrames` path. `OutOfFramesMmu::map`
        // pulls one frame from the provider (modelling an intermediate
        // page-table allocation); with an empty provider it returns
        // `OutOfFrames` before any AS mutation and without consuming
        // `pa`.
        let mmu = OutOfFramesMmu::new();
        let (table, bootstrap_cap, mut arena) = bootstrap_setup_generic(&mmu);

        // Empty provider → the intermediate-frame alloc fails.
        let mut empty = VecFrameProvider::default();
        let va = VirtAddr(0x0001_0000);
        let pa = frame(0x7000_0000);

        let result = cap_map(
            &table,
            bootstrap_cap,
            &mmu,
            &mut empty,
            &mut arena,
            va,
            pa,
            MappingFlags::WRITE,
        );

        // The wrapper surfaces the HAL error verbatim.
        assert!(
            matches!(
                result,
                Err(AddressSpaceError::MmuMapError(MmuError::OutOfFrames))
            ),
            "cap_map must propagate the intermediate-frame OutOfFrames \
             from Mmu::map"
        );

        // Rollback contract: `pa` (the leaf frame) was NOT consumed —
        // the caller may safely return it to its provider. The provider
        // started empty, so a successful re-alloc would mean a frame was
        // wrongly handed back; we instead confirm the leaf `pa` is still
        // mappable (no mapping was installed for `va`).
        let handle = resolve_address_space_cap(&table, bootstrap_cap).unwrap();
        let as_ref = get_address_space(&arena, handle).unwrap();
        assert_eq!(
            as_ref.inner().mapping_count(),
            0,
            "no mapping must be installed on the OutOfFrames error path"
        );

        // The flush token is never produced on the error path, so no TLB
        // invalidation was issued (`?` returns before `token.flush`).
        assert!(
            mmu.inner().tlb_address_invalidations().is_empty(),
            "no TLB flush must be issued when map fails"
        );
    }

    #[test]
    fn cap_map_propagates_already_mapped_for_a_block_descriptor() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        // C2-006: drive `cap_map` through the `Mmu::map` `AlreadyMapped`
        // clause. `BlockMappedMmu` returns `AlreadyMapped` for a blocked
        // VA before any AS mutation and without consuming `pa`.
        let va = VirtAddr(0x0001_0000);
        let mmu = BlockMappedMmu::with_blocked([va]);
        let (table, bootstrap_cap, mut arena) = bootstrap_setup_generic(&mmu);

        // A populated provider proves the failure is the block descriptor,
        // not frame exhaustion: even with frames available, the blocked VA
        // must short-circuit to AlreadyMapped.
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };
        let pa = frame(0x7000_0000);
        let pmm_before = pmm.remaining();

        let result = cap_map(
            &table,
            bootstrap_cap,
            &mmu,
            &mut pmm,
            &mut arena,
            va,
            pa,
            MappingFlags::WRITE,
        );

        assert!(
            matches!(
                result,
                Err(AddressSpaceError::MmuMapError(MmuError::AlreadyMapped))
            ),
            "cap_map must propagate AlreadyMapped from Mmu::map"
        );

        // `pa` not consumed and no intermediate frame pulled: the block
        // check fires before any allocation, so the provider is untouched.
        assert_eq!(
            pmm.remaining(),
            pmm_before,
            "AlreadyMapped must fire before any frame is consumed"
        );

        // No mapping installed and no TLB flush issued.
        let handle = resolve_address_space_cap(&table, bootstrap_cap).unwrap();
        let as_ref = get_address_space(&arena, handle).unwrap();
        assert_eq!(
            as_ref.inner().mapping_count(),
            0,
            "no mapping must be installed on the blocked VA error path"
        );
        assert!(
            mmu.inner().tlb_address_invalidations().is_empty(),
            "no TLB flush must be issued when map fails"
        );

        // Sanity: a non-blocked VA on the same MMU still maps (the
        // decorator is faithful for the success path).
        let ok_va = VirtAddr(0x0002_0000);
        let ok = cap_map(
            &table,
            bootstrap_cap,
            &mmu,
            &mut pmm,
            &mut arena,
            ok_va,
            pa,
            MappingFlags::WRITE,
        );
        assert!(ok.is_ok(), "a non-blocked VA must still map successfully");
    }

    // ── Revocation cascade regression (Fix 1) ────────────────────────────────

    #[test]
    fn cap_create_uses_cap_derive_so_revoke_parent_invalidates_child() {
        let mut backing = ZeroedFrameBacking::<1>::default();
        // Pin ADR-0014 revocation semantics: a cap produced by
        // cap_create_address_space must be a *child* of the parent cap
        // in the derivation tree so that revoking the parent also
        // destroys the child.  If cap_create were using insert_root the
        // child would be a tree root and survive the parent's revocation.
        let (mut table, parent_cap, _bootstrap_as, mmu, mut arena) = bootstrap_setup();
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };

        let child_cap = cap_create_address_space(
            &mut table,
            parent_cap,
            CapRights::DERIVE | CapRights::REVOKE,
            &mmu,
            &mut pmm,
            &mut arena,
        )
        .expect("cap_create must succeed with healthy PMM + arena + table");

        // The child cap resolves before revocation.
        assert!(resolve_address_space_cap(&table, child_cap).is_ok());

        // Revoking the parent must cascade and destroy the child.
        table
            .cap_revoke(parent_cap)
            .expect("cap_revoke must succeed");

        // The child cap must no longer resolve.
        assert!(
            matches!(
                resolve_address_space_cap(&table, child_cap),
                Err(AddressSpaceError::CapError(CapError::InvalidHandle))
            ),
            "child cap must be invalidated when parent is revoked"
        );
    }

    #[test]
    fn cap_create_rejects_too_deep_parent_without_consuming_pmm() {
        // Pin Fix-1 review note: step 2c's depth preflight must fire
        // *before* PMM is touched. Without it, cap_derive at step 7
        // would return DerivationTooDeep after step 4 had already
        // consumed the PMM frame — leaking it (`FrameProvider` has
        // no `free_frame` in v1). The arena slot at step 6 is also
        // committed pre-preflight in the buggy ordering, but
        // `AddressSpaceArena` exposes no stable allocated-count
        // observable to assert on directly today; PMM remaining is
        // the load-bearing leak signature.
        use crate::cap::MAX_DERIVATION_DEPTH;

        let mut backing = ZeroedFrameBacking::<1>::default();
        let mmu = FakeMmu::new();
        let mut arena: AddressSpaceArena<FakeMmu> = AddressSpaceArena::new();
        let mut table = CapabilityTable::new();

        // Bootstrap AS + root cap at depth 0.
        let bootstrap_inner = fake_inner(&mmu, frame(0x4000_0000));
        let bootstrap_as = AddressSpace::wrap_bootstrap(bootstrap_inner);
        let as_handle = create_address_space(&mut arena, bootstrap_as).unwrap();
        let root_cap = Capability::new(
            CapRights::DUPLICATE | CapRights::DERIVE | CapRights::REVOKE | CapRights::TRANSFER,
            CapObject::AddressSpace(as_handle),
        );
        let mut deep_handle = table.insert_root(root_cap).unwrap();

        // Chain caps via cap_derive until the next derivation would
        // overflow MAX_DERIVATION_DEPTH. The terminal handle sits at
        // depth = MAX_DERIVATION_DEPTH (one off the cliff).
        for _ in 0..MAX_DERIVATION_DEPTH {
            deep_handle = table
                .cap_derive(
                    deep_handle,
                    CapRights::DUPLICATE | CapRights::DERIVE | CapRights::REVOKE,
                    CapObject::AddressSpace(as_handle),
                )
                .expect("derive within MAX_DERIVATION_DEPTH must succeed");
        }

        // Seed PMM with one frame: if the preflight is missing,
        // step 4 will consume it before cap_derive trips
        // DerivationTooDeep at step 7 — the frame is leaked.
        // SAFETY: the backing stays fixed and exclusive and outlives the
        // provider and any simulated allocations recorded in this test.
        let mut pmm = unsafe { backing.provider() };

        let result = cap_create_address_space(
            &mut table,
            deep_handle,
            CapRights::empty(),
            &mmu,
            &mut pmm,
            &mut arena,
        );

        assert!(
            matches!(
                result,
                Err(AddressSpaceError::CapError(CapError::DerivationTooDeep))
            ),
            "deep parent must return DerivationTooDeep, got {result:?}"
        );

        // Load-bearing assertion: PMM is unchanged. If the preflight
        // ever regresses, this assertion catches the leak.
        assert_eq!(
            pmm.remaining(),
            1,
            "PMM must be untouched on depth-preflight rejection"
        );
    }
}
