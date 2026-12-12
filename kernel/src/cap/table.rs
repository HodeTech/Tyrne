//! Capability table with generation-tagged handles and an index-based
//! derivation tree.
//!
//! Shape and rationale: [ADR-0014][adr-0014]. This module implements the
//! data structure and the four public operations — `cap_copy`,
//! `cap_derive`, `cap_revoke`, `cap_drop` — plus `insert_root` for
//! bootstrapping. Shared [`Arena`] storage owns slot reuse and generation
//! checks. The table owns derivation links. [`CapabilityTable::resolve_typed`]
//! centralizes handle, kind and rights check ordering.
//!
//! [adr-0014]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0014-capability-representation.md

use super::{CapError, CapObject, CapRights, Capability};
use crate::obj::arena::{Arena, SlotId};

/// Maximum number of capabilities in a single table.
///
/// Per [ADR-0014][adr-0014]; revisit when a real use-case demands more.
/// For v1 this is a compile-time constant.
///
/// [adr-0014]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0014-capability-representation.md
pub const CAP_TABLE_CAPACITY: usize = 64;

/// Hard cap on derivation depth.
///
/// Prevents pathological chains from consuming the whole table through a
/// single derivation path. `cap_derive` returns
/// [`CapError::DerivationTooDeep`] when it would cross this limit.
pub const MAX_DERIVATION_DEPTH: usize = 16;

/// Index into the slot array.
type Index = u16;

/// Generation counter for a slot. Incremented on every free to make
/// stale handles detectable.
type Generation = u32;

/// Opaque handle into a [`CapabilityTable`].
///
/// Handles are stable for the lifetime of the capability they refer to
/// (equivalently: until the slot is freed). A handle whose slot has been
/// freed or reused fails lookup with [`CapError::InvalidHandle`].
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct CapHandle {
    index: Index,
    generation: Generation,
}

impl CapHandle {
    /// Return the raw index component. Kernel-internal; used by tests and by
    /// the syscall ABI layer ([`crate::syscall`]) to pack a handle into a
    /// register word.
    #[must_use]
    #[doc(hidden)]
    pub const fn index(self) -> u16 {
        self.index
    }

    /// Return the raw generation component. Kernel-internal; used by tests and
    /// by the syscall ABI layer ([`crate::syscall`]) to pack a handle into a
    /// register word.
    #[must_use]
    #[doc(hidden)]
    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// Reconstruct a handle from raw `(index, generation)` components.
    ///
    /// This is the **ABI-decode constructor**: the syscall layer
    /// ([`crate::syscall`], [T-021][t021]) unpacks a userspace-supplied
    /// register word into its components and rebuilds the `CapHandle` here.
    /// Lookup verifies that the index and generation identify a live
    /// slot in the caller's table. A stale handle, empty slot or
    /// out-of-range index returns [`CapError::InvalidHandle`].
    /// Mirrors [`CapRights::from_raw`][crate::cap::CapRights::from_raw]'s
    /// "land the ABI-boundary constructor with its first consumer"
    /// discipline (Forward-API note C1-007).
    ///
    /// [t021]: https://github.com/HodeTech/Tyrne/blob/main/docs/analysis/tasks/phase-b/T-021-syscall-dispatch.md
    #[must_use]
    pub const fn from_raw(index: u16, generation: u32) -> Self {
        Self { index, generation }
    }

    fn slot_id(self) -> SlotId {
        SlotId::from_parts(self.index, self.generation)
    }

    fn from_slot_id(id: SlotId) -> Self {
        Self::from_raw(id.index(), id.generation())
    }
}

/// Populated slot contents.
struct SlotEntry {
    capability: Capability,
    parent: Option<Index>,
    first_child: Option<Index>,
    next_sibling: Option<Index>,
    depth: u8,
}

/// Per-task capability table.
///
/// Bounded capacity ([`CAP_TABLE_CAPACITY`]), `no_std`, heap-free. The
/// table holds every capability the owning task can reach; the
/// derivation tree is embedded inside it via slot indices.
pub struct CapabilityTable {
    entries: Arena<SlotEntry, CAP_TABLE_CAPACITY>,
}

impl Default for CapabilityTable {
    fn default() -> Self {
        Self::new()
    }
}

impl CapabilityTable {
    /// Construct an empty table with every slot in the free list.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Arena::new(),
        }
    }

    /// Insert a *root* capability into the table — one with no parent.
    ///
    /// Returns a fresh [`CapHandle`] whose generation matches the freshly
    /// allocated slot.
    ///
    /// # Errors
    ///
    /// Returns [`CapError::CapsExhausted`] when no free slot is
    /// available.
    pub fn insert_root(&mut self, cap: Capability) -> Result<CapHandle, CapError> {
        self.allocate_entry(SlotEntry {
            capability: cap,
            parent: None,
            first_child: None,
            next_sibling: None,
            depth: 0,
        })
    }

    /// Install a peer capability with the same kind and object, narrower
    /// or equal rights, at the same position in the derivation tree as
    /// the source.
    ///
    /// # Errors
    ///
    /// - [`CapError::InvalidHandle`] if `src` is stale.
    /// - [`CapError::InsufficientRights`] if `src` lacks
    ///   [`CapRights::DUPLICATE`].
    /// - [`CapError::WidenedRights`] if `new_rights` is not a subset of
    ///   `src`'s rights.
    /// - [`CapError::CapsExhausted`] if the table is full.
    pub fn cap_copy(
        &mut self,
        src: CapHandle,
        new_rights: CapRights,
    ) -> Result<CapHandle, CapError> {
        // Snapshot the source. `kind` is no longer a separate field on
        // `Capability` (ADR-0016 put it on `CapObject`), so we read
        // rights / object / tree-link fields directly.
        let (rights, object, parent, depth) = {
            let entry = self.entry_of(src)?;
            (
                entry.capability.rights(),
                entry.capability.object(),
                entry.parent,
                entry.depth,
            )
        };

        if !rights.contains(CapRights::DUPLICATE) {
            return Err(CapError::InsufficientRights);
        }
        if !rights.contains(new_rights) {
            return Err(CapError::WidenedRights);
        }

        self.allocate_entry(SlotEntry {
            capability: Capability::new(new_rights, object),
            parent,
            first_child: None,
            next_sibling: None,
            depth,
        })
    }

    /// Install a child capability — one whose parent is `src`. Typically
    /// used when narrowing the capability's *scope*: the caller supplies
    /// narrowed rights and a `new_object` identifying the target kernel
    /// object.
    ///
    /// # Errors
    ///
    /// - [`CapError::InvalidHandle`] if `src` is stale.
    /// - [`CapError::InsufficientRights`] if `src` lacks
    ///   [`CapRights::DERIVE`].
    /// - [`CapError::WidenedRights`] if `new_rights` is not a subset of
    ///   `src`'s rights.
    /// - [`CapError::DerivationTooDeep`] if the new child's depth would
    ///   exceed [`MAX_DERIVATION_DEPTH`].
    /// - [`CapError::CapsExhausted`] if the table is full.
    pub fn cap_derive(
        &mut self,
        src: CapHandle,
        new_rights: CapRights,
        new_object: super::CapObject,
    ) -> Result<CapHandle, CapError> {
        // `entry_of` already validates the handle and resolves to a live
        // slot; its input handle gives us the index we need for the new
        // entry's `parent` link without a second `entry_of` call.
        // `kind` moved onto `CapObject` in ADR-0016, so we no longer
        // snapshot it here — the new entry's kind is carried by
        // `new_object`'s variant.
        let (rights, parent_index, parent_depth) = {
            let entry = self.entry_of(src)?;
            (entry.capability.rights(), src.index, entry.depth)
        };

        if !rights.contains(CapRights::DERIVE) {
            return Err(CapError::InsufficientRights);
        }
        if !rights.contains(new_rights) {
            return Err(CapError::WidenedRights);
        }

        // Enforce the depth cap.
        let new_depth_usize = (parent_depth as usize).saturating_add(1);
        if new_depth_usize > MAX_DERIVATION_DEPTH {
            return Err(CapError::DerivationTooDeep);
        }
        // `new_depth_usize` fits in `u8` because MAX_DERIVATION_DEPTH ≤
        // u8::MAX. The const-assert (C1-009) converts a future ADR that
        // raises the cap above 255 — which the `depth: u8` field and
        // this cast would otherwise silently truncate — into a hard
        // build error.
        const { assert!(MAX_DERIVATION_DEPTH <= u8::MAX as usize) };
        #[allow(
            clippy::cast_possible_truncation,
            reason = "bounded by MAX_DERIVATION_DEPTH"
        )]
        let new_depth = new_depth_usize as u8;

        self.allocate_entry(SlotEntry {
            capability: Capability::new(new_rights, new_object),
            parent: Some(parent_index),
            first_child: None,
            next_sibling: None,
            depth: new_depth,
        })
    }

    /// Invalidate every descendant of `src`. `src` itself remains valid.
    ///
    /// # Errors
    ///
    /// - [`CapError::InvalidHandle`] if `src` is stale.
    /// - [`CapError::InsufficientRights`] if `src` lacks
    ///   [`CapRights::REVOKE`].
    pub fn cap_revoke(&mut self, src: CapHandle) -> Result<(), CapError> {
        let entry = self.entry_of(src)?;
        if !entry.capability.rights().contains(CapRights::REVOKE) {
            return Err(CapError::InsufficientRights);
        }
        let mut child = entry.first_child;

        // Collect descendants via BFS on a fixed-size scratch array.
        //
        // Invariant: the derivation tree is rooted at a slot in this
        // table and can contain at most `CAP_TABLE_CAPACITY - 1`
        // descendants (the root itself is excluded from the queue). If
        // either `desc_len` bound check below fires at runtime, it means
        // the tree has a cycle or a duplicate node — an internal bug in
        // the table's bookkeeping, not a user-visible capacity issue.
        // The `debug_assert!` surfaces that bug in tests. The bound
        // also stops traversal from writing past the scratch array.
        //
        // Size proof: every descendant has exactly one parent
        // and appears in at most one parent's `first_child`/`next_sibling`
        // chain (the in-tree linked-list invariants `cap_copy` /
        // `cap_derive` / `cap_drop` maintain). Therefore each live node
        // is enqueued at most once, and the BFS visits at most
        // `CAP_TABLE_CAPACITY` distinct indices total — which fits in
        // the `descendants` array sized exactly at that capacity.
        let mut descendants = [0 as Index; CAP_TABLE_CAPACITY];
        let mut desc_len: usize = 0;

        // Seed the queue with the direct children of `src`.
        while let Some(c) = child {
            debug_assert!(
                desc_len < CAP_TABLE_CAPACITY,
                "derivation tree contains a cycle or duplicate node"
            );
            if desc_len >= CAP_TABLE_CAPACITY {
                break;
            }
            descendants[desc_len] = c;
            desc_len = desc_len.saturating_add(1);
            child = self.entries.get_at(c).and_then(|entry| entry.next_sibling);
        }

        // Expand: for each queued descendant, add its children.
        let mut scan: usize = 0;
        while scan < desc_len {
            let idx = descendants[scan];
            let mut gc = self.entries.get_at(idx).and_then(|entry| entry.first_child);
            while let Some(g) = gc {
                debug_assert!(
                    desc_len < CAP_TABLE_CAPACITY,
                    "derivation tree contains a cycle or duplicate node"
                );
                if desc_len >= CAP_TABLE_CAPACITY {
                    break;
                }
                descendants[desc_len] = g;
                desc_len = desc_len.saturating_add(1);
                gc = self.entries.get_at(g).and_then(|entry| entry.next_sibling);
            }
            scan = scan.saturating_add(1);
        }

        // Free every collected descendant.
        for &idx in &descendants[..desc_len] {
            if let Some(id) = self.entries.id_at(idx) {
                let _ = self.entries.free(id);
            }
        }

        // Clear src's first_child list now that every descendant is gone.
        if let Some(entry) = self.entries.get_mut(src.slot_id()) {
            entry.first_child = None;
        }

        Ok(())
    }

    /// Release the capability at `handle` from this table. Peers and
    /// siblings are unaffected; only the slot itself is freed.
    ///
    /// The caller must first revoke any descendants with `cap_revoke`:
    /// dropping an interior node would orphan its children and violate
    /// the derivation-tree invariant from [ADR-0014][adr-0014]. The
    /// conservative choice of refusing to drop interior nodes keeps the
    /// contract auditable and leaves cascade semantics to `cap_revoke`.
    ///
    /// [adr-0014]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0014-capability-representation.md
    ///
    /// # Errors
    ///
    /// - [`CapError::InvalidHandle`] if `handle` is stale.
    /// - [`CapError::HasChildren`] if the capability still has at least
    ///   one derived descendant in this table.
    pub fn cap_drop(&mut self, handle: CapHandle) -> Result<(), CapError> {
        self.cap_take(handle).map(|_| ())
    }

    /// Remove the capability at `handle` from this table and return it,
    /// transferring ownership to the caller. Behaves like [`Self::cap_drop`]
    /// but gives the caller the capability value instead of discarding it.
    ///
    /// Used by the IPC layer ([`crate::ipc`]) to atomically move a capability
    /// from a sender's table into an in-flight message during `ipc_send`.
    ///
    /// # Errors
    ///
    /// - [`CapError::InvalidHandle`] if `handle` is stale.
    /// - [`CapError::HasChildren`] if the capability still has descendants;
    ///   the caller must `cap_revoke` first.
    pub fn cap_take(&mut self, handle: CapHandle) -> Result<Capability, CapError> {
        let entry = self.entry_of(handle)?;
        if entry.first_child.is_some() {
            return Err(CapError::HasChildren);
        }
        self.unlink_from_siblings(handle.index, entry.parent, entry.next_sibling)?;
        let entry = self
            .entries
            .free(handle.slot_id())
            .ok_or(CapError::InvalidHandle)?;
        Ok(entry.capability)
    }

    /// Return `true` when every slot in this table is occupied.
    ///
    /// Used by the IPC layer to pre-flight-check that a receiver's table has
    /// room for a transferred capability before the transfer is committed.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.entries.is_full()
    }

    /// Return the capability at `handle`, if the handle is still valid.
    ///
    /// # Errors
    ///
    /// Returns [`CapError::InvalidHandle`] if `handle` is stale.
    pub fn lookup(&self, handle: CapHandle) -> Result<&Capability, CapError> {
        let entry = self.entry_of(handle)?;
        Ok(&entry.capability)
    }

    /// Resolve a live capability, extract its kind and check the required rights.
    ///
    /// [ADR-0030] orders invalid handles before wrong kinds and missing rights.
    /// An empty rights mask grants no additional authority and imposes no
    /// requirement on a live capability of the requested kind.
    ///
    /// [ADR-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md#error-return-encoding-and-the-syscallerror-space
    #[inline]
    pub(crate) fn resolve_typed<T>(
        &self,
        handle: CapHandle,
        extract: impl FnOnce(CapObject) -> Option<T>,
        required: CapRights,
    ) -> Result<T, CapError> {
        let capability = &self.entry_of(handle)?.capability;
        let Some(object) = extract(capability.object()) else {
            return Err(CapError::WrongKind);
        };
        if !capability.rights().contains(required) {
            return Err(CapError::InsufficientRights);
        }
        Ok(object)
    }

    /// Return the depth of the capability at `handle` in the derivation
    /// tree. A root capability minted via [`insert_root`] has depth `0`;
    /// each [`cap_derive`] adds one. Used by cap-wrapper preflights
    /// (e.g. [`crate::mm::cap_create_address_space`]) to reject
    /// `parent_depth + 1 > MAX_DERIVATION_DEPTH` **before** consuming
    /// downstream resources (PMM frames, arena slots) that the cap
    /// table could not roll back.
    ///
    /// `pub(crate)`: this is an internal preflight helper, not part
    /// of the cap-table public surface. Promote to `pub` if a future
    /// downstream crate (syscall layer, userspace shim) needs to
    /// query depth.
    ///
    /// # Errors
    ///
    /// Returns [`CapError::InvalidHandle`] if `handle` is stale.
    ///
    /// [`insert_root`]: Self::insert_root
    /// [`cap_derive`]: Self::cap_derive
    pub(crate) fn depth_of(&self, handle: CapHandle) -> Result<u8, CapError> {
        let entry = self.entry_of(handle)?;
        Ok(entry.depth)
    }

    /// Return `true` if any live capability in this table names the
    /// given kernel object. Used by the [`crate::obj`] destroy paths
    /// to implement the reachability check described in
    /// [ADR-0016][adr-0016] — callers pass their watcher tables and
    /// refuse destruction if any of them reports a reference.
    ///
    /// The check is linear in [`CAP_TABLE_CAPACITY`] (a full-table scan,
    /// no early reverse index). The [`crate::obj`] destroy paths call it
    /// **per candidate-destroy against every watcher table**, so the
    /// aggregate cost is `O(watcher_tables × CAP_TABLE_CAPACITY)` — i.e.
    /// bounded by the total capability space, not by a small constant or
    /// a derivation subtree. This is the one operation in the module
    /// whose complexity is not subtree-bounded. Any future reverse index
    /// or reference count must account for every insertion and removal,
    /// including peers, transfers and subtree revocations (ADR-0023).
    ///
    /// [adr-0016]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0016-kernel-object-storage.md
    #[must_use]
    pub fn references_object(&self, target: CapObject) -> bool {
        self.entries
            .values()
            .any(|entry| entry.capability.object() == target)
    }

    // ----- internals -----

    /// Return a reference to the slot entry after validating the handle.
    #[inline]
    fn entry_of(&self, handle: CapHandle) -> Result<&SlotEntry, CapError> {
        self.entries
            .get(handle.slot_id())
            .ok_or(CapError::InvalidHandle)
    }

    /// Allocate first, then publish the new first-child link.
    fn allocate_entry(&mut self, mut entry: SlotEntry) -> Result<CapHandle, CapError> {
        let parent = entry.parent;
        if let Some(index) = parent {
            entry.next_sibling = self
                .entries
                .get_at(index)
                .ok_or(CapError::InvalidHandle)?
                .first_child;
        }
        let id = self
            .entries
            .allocate(entry)
            .ok_or(CapError::CapsExhausted)?;

        // A live parent stays live across allocation, which fills a free
        // slot. This update cannot occur on an exhausted table.
        if let Some(parent_entry) = parent.and_then(|index| self.entries.get_at_mut(index)) {
            parent_entry.first_child = Some(id.index());
        }
        Ok(CapHandle::from_slot_id(id))
    }

    /// Remove the validated slot at `index` from its parent's child list.
    fn unlink_from_siblings(
        &mut self,
        index: Index,
        parent: Option<Index>,
        next_sibling: Option<Index>,
    ) -> Result<(), CapError> {
        let Some(parent_idx) = parent else {
            // Root capability — nothing to unlink.
            return Ok(());
        };

        // Walk the parent's child list to find us and remove.
        let Some(parent_entry) = self.entries.get_at(parent_idx) else {
            // C1-003: we hold a parent index but the parent slot is
            // empty. The caller already validated the handle, so this is
            // internal tree corruption, not a stale handle. Surface it
            // loudly in tests; release still returns conservatively
            // without mutating state. (Mirrors the `cap_revoke`
            // cycle/duplicate guard.)
            debug_assert!(false, "unlink_from_siblings: parent slot is empty");
            return Err(CapError::InvalidHandle);
        };
        let mut cursor = parent_entry.first_child;

        // Case 1: we are the head of the list.
        if cursor == Some(index) {
            if let Some(parent_entry) = self.entries.get_at_mut(parent_idx) {
                parent_entry.first_child = next_sibling;
            }
            return Ok(());
        }

        // Case 2: walk the sibling chain.
        while let Some(c) = cursor {
            let c_next = self.entries.get_at(c).and_then(|entry| entry.next_sibling);
            if c_next == Some(index) {
                if let Some(c_entry) = self.entries.get_at_mut(c) {
                    c_entry.next_sibling = next_sibling;
                }
                return Ok(());
            }
            cursor = c_next;
        }

        // Not found — the slot claims this parent, but it is absent from
        // the parent's child list. Since the caller already validated the
        // handle via `entry_of`, this can only mean the derivation
        // tree's bookkeeping is inconsistent — an internal bug, not a
        // stale handle (C1-003). The `debug_assert!` distinguishes the
        // two in tests/CI; release returns `InvalidHandle` conservatively
        // (no state mutation) rather than corrupting the tree further.
        debug_assert!(
            false,
            "unlink_from_siblings: slot not found in parent's child list"
        );
        Err(CapError::InvalidHandle)
    }
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests may use pragmas forbidden in production kernel code"
)]
mod tests {
    use super::{CapHandle, CapabilityTable, CAP_TABLE_CAPACITY, MAX_DERIVATION_DEPTH};
    use crate::cap::{CapError, CapKind, CapObject, CapRights, Capability};
    use crate::obj::TaskHandle;

    /// All v1 rights set.
    fn all_rights() -> CapRights {
        CapRights::DUPLICATE | CapRights::DERIVE | CapRights::REVOKE | CapRights::TRANSFER
    }

    /// Build a task-kind `CapObject` with a synthesized handle — for
    /// tests that need distinct capability values without allocating
    /// through a real arena.
    fn task_object(tag: u16) -> CapObject {
        CapObject::Task(TaskHandle::test_handle(tag, 0))
    }

    fn root_cap() -> Capability {
        Capability::new(all_rights(), task_object(0xAA))
    }

    #[test]
    fn new_table_can_accept_one_root() {
        let mut t = CapabilityTable::new();
        let h = t.insert_root(root_cap()).unwrap();
        let cap = t.lookup(h).unwrap();
        assert_eq!(cap.kind(), CapKind::Task);
        assert_eq!(cap.rights(), all_rights());
        assert_eq!(cap.object(), task_object(0xAA));
    }

    #[test]
    fn drop_invalidates_handle() {
        let mut t = CapabilityTable::new();
        let h = t.insert_root(root_cap()).unwrap();
        t.cap_drop(h).unwrap();
        assert_eq!(t.lookup(h).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn drop_twice_returns_invalid_handle() {
        let mut t = CapabilityTable::new();
        let h = t.insert_root(root_cap()).unwrap();
        t.cap_drop(h).unwrap();
        assert_eq!(t.cap_drop(h).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn freed_slot_is_reused_with_bumped_generation() {
        let mut t = CapabilityTable::new();
        let h1 = t.insert_root(root_cap()).unwrap();
        t.cap_drop(h1).unwrap();
        let h2 = t.insert_root(root_cap()).unwrap();
        assert_eq!(h1.index(), h2.index(), "slot should be reused");
        assert_ne!(
            h1.generation(),
            h2.generation(),
            "generation must differ after reuse"
        );
        assert_eq!(t.lookup(h1).unwrap_err(), CapError::InvalidHandle);
        assert!(t.lookup(h2).is_ok());
    }

    #[test]
    fn cap_copy_with_same_rights_succeeds() {
        let mut t = CapabilityTable::new();
        let src = t.insert_root(root_cap()).unwrap();
        let dup = t.cap_copy(src, all_rights()).unwrap();
        assert_eq!(t.lookup(dup).unwrap().rights(), all_rights());
        assert!(t.lookup(src).is_ok(), "original is unaffected");
    }

    #[test]
    fn cap_copy_narrows_rights() {
        let mut t = CapabilityTable::new();
        let src = t.insert_root(root_cap()).unwrap();
        let narrower = CapRights::DUPLICATE;
        let dup = t.cap_copy(src, narrower).unwrap();
        assert_eq!(t.lookup(dup).unwrap().rights(), narrower);
    }

    #[test]
    fn cap_copy_rejects_widened_rights() {
        let mut t = CapabilityTable::new();
        let narrow = Capability::new(CapRights::DUPLICATE, task_object(0));
        let src = t.insert_root(narrow).unwrap();
        let wider = CapRights::DUPLICATE | CapRights::REVOKE;
        assert_eq!(t.cap_copy(src, wider).unwrap_err(), CapError::WidenedRights);
    }

    #[test]
    fn cap_copy_without_duplicate_right_fails() {
        let mut t = CapabilityTable::new();
        let no_dup = Capability::new(CapRights::DERIVE, task_object(0));
        let src = t.insert_root(no_dup).unwrap();
        assert_eq!(
            t.cap_copy(src, CapRights::EMPTY).unwrap_err(),
            CapError::InsufficientRights
        );
    }

    #[test]
    fn cap_derive_creates_child_with_narrower_rights() {
        let mut t = CapabilityTable::new();
        let src = t.insert_root(root_cap()).unwrap();
        let child_rights = CapRights::DUPLICATE;
        let child = t.cap_derive(src, child_rights, task_object(0xBB)).unwrap();
        let child_cap = t.lookup(child).unwrap();
        assert_eq!(child_cap.rights(), child_rights);
        assert_eq!(child_cap.object(), task_object(0xBB));
    }

    #[test]
    fn cap_derive_without_derive_right_fails() {
        let mut t = CapabilityTable::new();
        let no_derive = Capability::new(CapRights::DUPLICATE, task_object(0));
        let src = t.insert_root(no_derive).unwrap();
        assert_eq!(
            t.cap_derive(src, CapRights::EMPTY, task_object(0))
                .unwrap_err(),
            CapError::InsufficientRights
        );
    }

    #[test]
    fn cap_derive_rejects_widened_rights() {
        let mut t = CapabilityTable::new();
        let narrow = Capability::new(CapRights::DERIVE, task_object(0));
        let src = t.insert_root(narrow).unwrap();
        let wider = CapRights::DERIVE | CapRights::REVOKE;
        assert_eq!(
            t.cap_derive(src, wider, task_object(0)).unwrap_err(),
            CapError::WidenedRights
        );
    }

    #[test]
    fn cap_derive_enforces_depth_cap() {
        let mut t = CapabilityTable::new();
        let mut current = t.insert_root(root_cap()).unwrap();
        // Build MAX_DERIVATION_DEPTH-deep chain (each child gets DERIVE so we
        // can go again); the next derive should fail.
        for _ in 0..MAX_DERIVATION_DEPTH {
            current = t.cap_derive(current, all_rights(), task_object(0)).unwrap();
        }
        assert_eq!(
            t.cap_derive(current, all_rights(), task_object(0))
                .unwrap_err(),
            CapError::DerivationTooDeep
        );
    }

    #[test]
    fn cap_revoke_removes_only_descendants() {
        let mut t = CapabilityTable::new();
        let src = t.insert_root(root_cap()).unwrap();
        let child = t.cap_derive(src, all_rights(), task_object(1)).unwrap();

        t.cap_revoke(src).unwrap();

        assert!(t.lookup(src).is_ok(), "src is preserved");
        assert_eq!(
            t.lookup(child).unwrap_err(),
            CapError::InvalidHandle,
            "child is revoked"
        );
    }

    #[test]
    fn cap_revoke_cascades_depth_three() {
        let mut t = CapabilityTable::new();
        let root = t.insert_root(root_cap()).unwrap();
        let child = t.cap_derive(root, all_rights(), task_object(1)).unwrap();
        let grand = t.cap_derive(child, all_rights(), task_object(2)).unwrap();
        let great = t.cap_derive(grand, all_rights(), task_object(3)).unwrap();

        t.cap_revoke(root).unwrap();

        assert!(t.lookup(root).is_ok());
        for h in [child, grand, great] {
            assert_eq!(t.lookup(h).unwrap_err(), CapError::InvalidHandle);
        }
    }

    #[test]
    fn references_object_sees_live_caps_only() {
        // `references_object` supports the ADR-0016 reachability check.
        // It returns true iff some live capability names the target.
        let mut t = CapabilityTable::new();
        let target = task_object(0xCC);
        let other = task_object(0xDD);
        assert!(
            !t.references_object(target),
            "empty table references nothing"
        );

        let h = t
            .insert_root(Capability::new(all_rights(), target))
            .unwrap();
        assert!(t.references_object(target));
        assert!(!t.references_object(other));

        // Cap-drop removes the reference.
        t.cap_drop(h).unwrap();
        assert!(!t.references_object(target));
    }

    #[test]
    fn cap_revoke_clears_references_object() {
        // After cap_revoke, references_object must return false for the
        // objects named only by the revoked descendants.
        let mut t = CapabilityTable::new();
        let target = task_object(0xEE);
        let root = t
            .insert_root(Capability::new(all_rights(), task_object(0xAA)))
            .unwrap();
        let child = t.cap_derive(root, all_rights(), target).unwrap();

        assert!(t.references_object(target), "child names the target");
        t.cap_revoke(root).unwrap();
        assert!(
            !t.references_object(target),
            "revoke must clear the child's reference"
        );
        assert_eq!(t.lookup(child).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn cap_revoke_without_revoke_right_fails() {
        let mut t = CapabilityTable::new();
        let no_revoke = Capability::new(CapRights::DUPLICATE | CapRights::DERIVE, task_object(0));
        let src = t.insert_root(no_revoke).unwrap();
        assert_eq!(t.cap_revoke(src).unwrap_err(), CapError::InsufficientRights);
    }

    #[test]
    fn cap_revoke_on_leaf_is_a_noop() {
        let mut t = CapabilityTable::new();
        let leaf = t.insert_root(root_cap()).unwrap();
        assert!(t.cap_revoke(leaf).is_ok());
        assert!(t.lookup(leaf).is_ok());
    }

    #[test]
    fn cap_revoke_on_stale_handle_fails() {
        let mut t = CapabilityTable::new();
        let h = t.insert_root(root_cap()).unwrap();
        t.cap_drop(h).unwrap();
        assert_eq!(t.cap_revoke(h).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn copy_of_a_child_shares_parent() {
        let mut t = CapabilityTable::new();
        let root = t.insert_root(root_cap()).unwrap();
        let child = t.cap_derive(root, all_rights(), task_object(1)).unwrap();
        let peer = t.cap_copy(child, all_rights()).unwrap();

        // Revoking `root` must invalidate both `child` and `peer` — they
        // share the same parent.
        t.cap_revoke(root).unwrap();
        assert_eq!(t.lookup(child).unwrap_err(), CapError::InvalidHandle);
        assert_eq!(t.lookup(peer).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn drop_peer_does_not_affect_other_peer() {
        let mut t = CapabilityTable::new();
        let root = t.insert_root(root_cap()).unwrap();
        let peer_a = t.cap_copy(root, all_rights()).unwrap();
        let peer_b = t.cap_copy(root, all_rights()).unwrap();
        t.cap_drop(peer_a).unwrap();
        assert_eq!(t.lookup(peer_a).unwrap_err(), CapError::InvalidHandle);
        assert!(t.lookup(peer_b).is_ok(), "peer B survives peer A drop");
        assert!(t.lookup(root).is_ok(), "root survives peer drop");
    }

    #[test]
    fn table_exhaustion_returns_caps_exhausted() {
        let mut t = CapabilityTable::new();
        let mut handles: [Option<CapHandle>; CAP_TABLE_CAPACITY] = [None; CAP_TABLE_CAPACITY];
        for h in &mut handles {
            *h = Some(t.insert_root(root_cap()).unwrap());
        }
        assert_eq!(
            t.insert_root(root_cap()).unwrap_err(),
            CapError::CapsExhausted
        );
        // Free one, then reinserting should succeed.
        t.cap_drop(handles[0].unwrap()).unwrap();
        assert!(t.insert_root(root_cap()).is_ok());
    }

    #[test]
    fn cap_drop_on_interior_node_returns_has_children() {
        // Root has at least one derived child — dropping the root must
        // refuse rather than orphan the child.
        let mut t = CapabilityTable::new();
        let parent = t.insert_root(root_cap()).unwrap();
        let _child = t.cap_derive(parent, all_rights(), task_object(1)).unwrap();

        assert_eq!(
            t.cap_drop(parent).unwrap_err(),
            CapError::HasChildren,
            "dropping an interior node must refuse to orphan descendants"
        );

        // Revoking first, then dropping, works.
        t.cap_revoke(parent).unwrap();
        assert!(t.cap_drop(parent).is_ok());
    }

    #[test]
    fn cap_take_returns_capability_and_invalidates_handle() {
        let mut t = CapabilityTable::new();
        let h = t.insert_root(root_cap()).unwrap();
        let taken = t.cap_take(h).unwrap();
        assert_eq!(taken.rights(), all_rights());
        assert_eq!(taken.object(), task_object(0xAA));
        assert_eq!(t.lookup(h).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn cap_take_on_node_with_children_fails() {
        let mut t = CapabilityTable::new();
        let parent = t.insert_root(root_cap()).unwrap();
        let _child = t.cap_derive(parent, all_rights(), task_object(1)).unwrap();
        assert_eq!(t.cap_take(parent).unwrap_err(), CapError::HasChildren);
        // Parent must still be live.
        assert!(t.lookup(parent).is_ok());
    }

    #[test]
    fn cap_take_stale_handle_fails() {
        let mut t = CapabilityTable::new();
        let h = t.insert_root(root_cap()).unwrap();
        t.cap_take(h).unwrap();
        assert_eq!(t.cap_take(h).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn cap_take_middle_sibling_preserves_list_integrity() {
        let mut t = CapabilityTable::new();
        let root = t.insert_root(root_cap()).unwrap();
        let a = t.cap_derive(root, all_rights(), task_object(1)).unwrap();
        let b = t.cap_derive(root, all_rights(), task_object(2)).unwrap();
        let c = t.cap_derive(root, all_rights(), task_object(3)).unwrap();
        let taken = t.cap_take(b).unwrap();
        assert_eq!(taken.object(), task_object(2));
        assert!(t.lookup(a).is_ok());
        assert!(t.lookup(c).is_ok());
        assert_eq!(t.lookup(b).unwrap_err(), CapError::InvalidHandle);
        // Revoking root must still reach both remaining children.
        t.cap_revoke(root).unwrap();
        assert_eq!(t.lookup(a).unwrap_err(), CapError::InvalidHandle);
        assert_eq!(t.lookup(c).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn cap_take_slot_reusable_with_bumped_generation() {
        let mut t = CapabilityTable::new();
        let h1 = t.insert_root(root_cap()).unwrap();
        t.cap_take(h1).unwrap();
        let h2 = t.insert_root(root_cap()).unwrap();
        assert_eq!(h1.index(), h2.index(), "slot should be reused");
        assert_ne!(h1.generation(), h2.generation(), "generation must differ");
        assert_eq!(t.lookup(h1).unwrap_err(), CapError::InvalidHandle);
        assert!(t.lookup(h2).is_ok());
    }

    #[test]
    fn is_full_transitions() {
        let mut t = CapabilityTable::new();
        assert!(!t.is_full());

        let mut handles: [Option<CapHandle>; CAP_TABLE_CAPACITY] = [None; CAP_TABLE_CAPACITY];
        for h in &mut handles {
            *h = Some(t.insert_root(root_cap()).unwrap());
        }
        assert!(t.is_full());

        // cap_take frees a slot.
        t.cap_take(handles[0].unwrap()).unwrap();
        assert!(!t.is_full());

        // Fill it again.
        let refill = t.insert_root(root_cap()).unwrap();
        assert!(t.is_full());

        // cap_drop also frees a slot.
        t.cap_drop(refill).unwrap();
        assert!(!t.is_full());
    }

    #[test]
    fn drop_middle_sibling_preserves_list_integrity() {
        // Build three peers under a root and drop the middle one; the
        // outer two must remain reachable.
        let mut t = CapabilityTable::new();
        let root = t.insert_root(root_cap()).unwrap();
        let a = t.cap_derive(root, all_rights(), task_object(1)).unwrap();
        let b = t.cap_derive(root, all_rights(), task_object(2)).unwrap();
        let c = t.cap_derive(root, all_rights(), task_object(3)).unwrap();
        t.cap_drop(b).unwrap();
        assert!(t.lookup(a).is_ok());
        assert!(t.lookup(c).is_ok());
        assert_eq!(t.lookup(b).unwrap_err(), CapError::InvalidHandle);
        // Revoking root must still reach both remaining children.
        t.cap_revoke(root).unwrap();
        assert_eq!(t.lookup(a).unwrap_err(), CapError::InvalidHandle);
        assert_eq!(t.lookup(c).unwrap_err(), CapError::InvalidHandle);
    }

    // ── targeted error-branch coverage (T-011) ────────────────────────────────
    //
    // The four tests below close specific gaps that the R2 coverage
    // baseline flagged (cap/table.rs at 96.84 % regions before T-011):
    //
    // 1. `cap_derive` on a full table returns `CapsExhausted`.
    //    `table_exhaustion_returns_caps_exhausted` exercises the same
    //    branch via `insert_root`, but `cap_derive` has its own call
    //    site and the path needs an active parent capability to derive
    //    from.
    // 2. `cap_copy` on a stale handle — symmetric to
    //    `cap_take_stale_handle_fails` and `drop_twice_returns_invalid_handle`,
    //    but for a third entry point that resolves through `lookup`.
    // 3. `lookup` on a stale handle — direct exercise of the
    //    handle-validation branch every other API delegates to. Distinct
    //    from the indirect coverage other tests give.
    // 4. `cap_drop` on a first-child — `unlink_from_siblings`'s "head of
    //    the list" branch. `drop_middle_sibling_preserves_list_integrity`
    //    above covers the middle case; this completes the unlink-path
    //    branch coverage.
    //
    // Refs: ADR-0014 (capability representation), ADR-0001 (capability
    // table foundation), R2 coverage baseline (2026-04-23).

    #[test]
    fn cap_derive_on_full_table_returns_caps_exhausted() {
        let mut t = CapabilityTable::new();
        // Reserve slot 0 as the parent we will try to derive from.
        let parent = t.insert_root(root_cap()).unwrap();
        // Fill the rest of the table with roots so arena allocation returns
        // None when `cap_derive` reaches it.
        let mut handles: [Option<CapHandle>; CAP_TABLE_CAPACITY] = [None; CAP_TABLE_CAPACITY];
        handles[0] = Some(parent);
        let mut idx = 1;
        while !t.is_full() {
            handles[idx] = Some(t.insert_root(root_cap()).unwrap());
            idx += 1;
        }
        assert!(t.is_full(), "test setup: table must be full");

        // Now `cap_derive` from `parent` must fail with CapsExhausted —
        // the parent itself is valid (has DERIVE right by construction)
        // but no slot is free for the new child entry.
        assert_eq!(
            t.cap_derive(parent, all_rights(), task_object(0xCD))
                .unwrap_err(),
            CapError::CapsExhausted,
        );
        // Parent must still be live — `cap_derive`'s pre-flight does not
        // mutate the parent before allocating the child slot.
        assert!(t.lookup(parent).is_ok());
    }

    #[test]
    fn cap_copy_on_stale_handle_returns_invalid_handle() {
        // After `cap_drop`, the handle's generation lags the slot's
        // bumped generation; `cap_copy` resolves through `lookup` and
        // must surface the stale-handle error rather than copying a
        // half-dead capability.
        let mut t = CapabilityTable::new();
        let h = t.insert_root(root_cap()).unwrap();
        t.cap_drop(h).unwrap();
        assert_eq!(
            t.cap_copy(h, all_rights()).unwrap_err(),
            CapError::InvalidHandle,
        );
    }

    #[test]
    fn lookup_on_stale_handle_returns_invalid_handle() {
        // Direct exercise of `CapabilityTable::lookup`'s validation
        // branch. Slot reuse with a bumped generation must produce the
        // same `InvalidHandle` error as a never-allocated handle.
        let mut t = CapabilityTable::new();
        let h1 = t.insert_root(root_cap()).unwrap();
        t.cap_drop(h1).unwrap();
        // After drop, the slot's generation is bumped — a subsequent
        // insert_root in the same slot returns a *different* handle
        // value, and h1 is permanently stale.
        let h2 = t.insert_root(root_cap()).unwrap();
        assert_eq!(h1.index(), h2.index(), "test setup: same slot reused");
        assert_ne!(
            h1.generation(),
            h2.generation(),
            "test setup: generation must differ",
        );
        assert_eq!(t.lookup(h1).unwrap_err(), CapError::InvalidHandle);
        assert!(t.lookup(h2).is_ok(), "fresh handle still resolves");
    }

    #[test]
    fn drop_first_child_updates_parent_first_child_pointer() {
        // `unlink_from_siblings` has three branches: root (no parent),
        // first-child (parent.first_child == self), and mid-list. The
        // existing `drop_middle_sibling_preserves_list_integrity` test
        // covers mid-list; this test pins the first-child branch by
        // dropping the head of the parent's child list and then
        // observing that revoke (which walks first_child → siblings)
        // still reaches the remaining children. Without the head-of-
        // list branch firing correctly, revoke would skip the new head
        // and the remaining children would leak.
        //
        // Note on list ordering: `cap_derive` *prepends* — each new
        // child becomes the new head, with the previous head as its
        // `next_sibling`. After the three derives below, the list head
        // is `last` (most-recently-derived), then `middle`, then
        // `first`. To exercise the head branch we therefore drop
        // `last`, not `first` — the variable names track derivation
        // order, not list position.
        let mut t = CapabilityTable::new();
        let root = t.insert_root(root_cap()).unwrap();
        let first = t.cap_derive(root, all_rights(), task_object(1)).unwrap();
        let middle = t.cap_derive(root, all_rights(), task_object(2)).unwrap();
        let last = t.cap_derive(root, all_rights(), task_object(3)).unwrap();

        // Drop the head of the child list (= the most-recently-derived
        // entry, `last`, by the prepend rule above).
        t.cap_drop(last).unwrap();
        assert_eq!(t.lookup(last).unwrap_err(), CapError::InvalidHandle);
        assert!(
            t.lookup(first).is_ok(),
            "first-derived child still reachable"
        );
        assert!(t.lookup(middle).is_ok(), "middle child still reachable");

        // If `unlink_from_siblings` left `parent.first_child` pointing at
        // the freed slot, revoke would walk into a dead entry and miss
        // the surviving children. Both must be revoked by the BFS.
        t.cap_revoke(root).unwrap();
        assert_eq!(t.lookup(first).unwrap_err(), CapError::InvalidHandle);
        assert_eq!(t.lookup(middle).unwrap_err(), CapError::InvalidHandle);
    }

    #[test]
    fn cap_copy_of_root_then_revoke_root_leaves_peer_alive() {
        // C1-004: a peer produced by `cap_copy` of a *root* capability
        // is itself an independent root (same tree position = no parent,
        // depth 0). `cap_revoke` is subtree-only — it walks the source's
        // descendants — so revoking the original root does NOT reach a
        // peer-of-a-root (the peer is a sibling root, not a descendant).
        // This is the within-table analogue of the cross-table
        // revocation gap ADR-0023 defers, and the documented asymmetry
        // vs. `copy_of_a_child_shares_parent` (where the peer shares the
        // child's parent and so dies with the parent).
        let mut t = CapabilityTable::new();
        let root = t.insert_root(root_cap()).unwrap();
        let peer = t.cap_copy(root, all_rights()).unwrap();

        // Revoking the original root must NOT invalidate the peer-of-root.
        t.cap_revoke(root).unwrap();
        assert!(
            t.lookup(peer).is_ok(),
            "a peer of a root survives cap_revoke of the original root \
             (peers are siblings; revoke is subtree-only)"
        );
        assert!(t.lookup(root).is_ok(), "the revoked root itself survives");
    }

    #[test]
    fn typed_resolution_checks_liveness_then_kind_then_rights() {
        let mut table = CapabilityTable::new();
        let wrong = table
            .insert_root(Capability::new(CapRights::empty(), CapObject::DebugConsole))
            .unwrap();
        let object = task_object(1);
        let limited = table
            .insert_root(Capability::new(CapRights::empty(), object))
            .unwrap();
        let authorized = table
            .insert_root(Capability::new(CapRights::SEND, object))
            .unwrap();
        let task = |obj| match obj {
            CapObject::Task(handle) => Some(handle),
            _ => None,
        };

        let stale = CapHandle::from_raw(wrong.index(), wrong.generation() + 1);
        assert_eq!(
            table.resolve_typed(stale, task, CapRights::SEND),
            Err(CapError::InvalidHandle)
        );
        assert_eq!(
            table.resolve_typed(wrong, task, CapRights::SEND),
            Err(CapError::WrongKind)
        );
        assert_eq!(
            table.resolve_typed(limited, task, CapRights::SEND),
            Err(CapError::InsufficientRights)
        );
        assert_eq!(
            table.resolve_typed(limited, task, CapRights::empty()),
            Ok(TaskHandle::test_handle(1, 0))
        );
        assert_eq!(
            table.resolve_typed(authorized, task, CapRights::SEND),
            Ok(TaskHandle::test_handle(1, 0))
        );
    }

    #[test]
    fn capability_operations_preserve_handle_order_and_reuse() {
        let mut table = CapabilityTable::new();
        let parts = |handle: CapHandle| (handle.index(), handle.generation());
        let root = table.insert_root(root_cap()).unwrap();
        let peer = table.cap_copy(root, all_rights()).unwrap();
        let child = table
            .cap_derive(root, all_rights(), task_object(2))
            .unwrap();
        let sibling = table.cap_copy(child, all_rights()).unwrap();
        let grandchild = table
            .cap_derive(child, all_rights(), task_object(4))
            .unwrap();
        for (handle, expected) in [
            (root, 0),
            (peer, 1),
            (child, 2),
            (sibling, 3),
            (grandchild, 4),
        ] {
            assert_eq!(parts(handle), (expected, 0));
        }

        table.cap_drop(peer).unwrap();
        let taken = table.cap_take(sibling).unwrap();
        assert_eq!(taken.object(), task_object(2));
        assert_eq!(taken.rights(), all_rights());
        assert_eq!(parts(table.insert_root(root_cap()).unwrap()), (3, 1));

        table.cap_revoke(root).unwrap();
        assert!(table.lookup(root).is_ok());
        for stale in [peer, sibling, child, grandchild] {
            assert!(matches!(table.lookup(stale), Err(CapError::InvalidHandle)));
        }

        // Breadth-first revoke frees child (2) before grandchild (4).
        // Each free prepends its slot to the list, including the earlier peer.
        for expected in [(4, 1), (2, 1), (1, 1)] {
            assert_eq!(parts(table.insert_root(root_cap()).unwrap()), expected);
        }
        for index in 5u16..64 {
            assert_eq!(parts(table.insert_root(root_cap()).unwrap()), (index, 0));
        }
        assert!(table.is_full());
        assert_eq!(table.insert_root(root_cap()), Err(CapError::CapsExhausted));
    }

    #[test]
    fn branching_revoke_frees_breadth_first_before_lifo_reuse() {
        let mut table = CapabilityTable::new();
        let root = table.insert_root(root_cap()).unwrap();
        let older_child = table
            .cap_derive(root, all_rights(), task_object(1))
            .unwrap();
        let newer_child = table
            .cap_derive(root, all_rights(), task_object(2))
            .unwrap();
        let grandchild = table
            .cap_derive(newer_child, all_rights(), task_object(3))
            .unwrap();

        assert_eq!(older_child, CapHandle::from_raw(1, 0));
        assert_eq!(newer_child, CapHandle::from_raw(2, 0));
        assert_eq!(grandchild, CapHandle::from_raw(3, 0));
        table.cap_revoke(root).unwrap();

        // Revoke visits the two children before the grandchild.
        for index in [3, 1, 2] {
            assert_eq!(
                table.insert_root(root_cap()),
                Ok(CapHandle::from_raw(index, 1))
            );
        }
        assert!(table.lookup(root).is_ok());
    }

    #[test]
    fn failed_copy_and_derivation_leave_full_table_tree_intact() {
        let mut table = CapabilityTable::new();
        let parent = table.insert_root(root_cap()).unwrap();
        let child = table
            .cap_derive(parent, all_rights(), task_object(1))
            .unwrap();
        for _ in 2..CAP_TABLE_CAPACITY {
            table.insert_root(root_cap()).unwrap();
        }

        assert_eq!(
            table.cap_copy(child, all_rights()),
            Err(CapError::CapsExhausted)
        );
        assert_eq!(
            table.cap_derive(child, all_rights(), task_object(2)),
            Err(CapError::CapsExhausted)
        );

        // Derive must have left no child under `child`, and copy no peer
        // under `parent`. Removing both also pins the surviving free-list order.
        table.cap_drop(child).unwrap();
        table.cap_drop(parent).unwrap();
        assert_eq!(table.insert_root(root_cap()), Ok(CapHandle::from_raw(0, 1)));
        assert_eq!(table.insert_root(root_cap()), Ok(CapHandle::from_raw(1, 1)));
        assert!(table.is_full());
    }

    #[test]
    fn slot_entry_size_matches_adr_0023() {
        // X2-N4: pin `SlotEntry`'s in-memory size so a future field
        // addition / reorder that bloats the `CapabilityTable`'s L1-cache
        // footprint (64 slots × slot size) is a visible test change, and
        // to confirm the ADR-0023:47 cross-reference ("Capability slot is
        // currently 32 bytes"). The value is layout-dependent
        // (`Capability` = `CapRights(u32)` + `CapObject` enum; plus three
        // `Option<Index>` tree links + a `u8` depth with padding); assert
        // the concrete number rather than an upper bound so any drift is
        // caught.
        assert_eq!(
            core::mem::size_of::<super::SlotEntry>(),
            32,
            "SlotEntry size drifted from ADR-0023's 32 bytes"
        );
    }
}
