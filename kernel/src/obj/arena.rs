//! Generic bounded arena for kernel-object storage.
//!
//! `Arena<T, N>` is a fixed-size array of slots, each either empty or
//! holding a `T`. Slot identity is captured by a [`SlotId`] — a pair of
//! `(index, generation)` that survives slot reuse by matching both
//! parts. A stale id fails lookup after the slot is refilled until the
//! generation counter cycles.
//!
//! Shape and rationale: [ADR-0016][adr-0016]. Kernel-object stores and
//! the [`CapabilityTable`][`crate::cap::CapabilityTable`] share this
//! implementation of slot reuse and generation checks.
//!
//! [adr-0016]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0016-kernel-object-storage.md

/// Index into an [`Arena`]'s backing array.
type Index = u16;

/// Generation counter, incremented on every successful free.
///
/// A slot can reuse a generation after 2³² frees. V1 retains fixed capacity
/// and wrapping generations as documented in ADR-0016 and ADR-0014.
type Generation = u32;

/// Identifier of a slot within an arena.
///
/// A `SlotId` is valid as long as the slot it names still holds the
/// value that was allocated with that id. Once the slot is freed and
/// reused, the slot's generation advances and the old id fails lookup
/// until the generation counter cycles.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct SlotId {
    index: Index,
    generation: Generation,
}

impl SlotId {
    /// Raw index component. Crate-internal; used by the IPC layer to index
    /// into parallel state arrays.
    #[must_use]
    pub(crate) const fn index(self) -> u16 {
        self.index
    }

    /// Raw generation component. Crate-internal; used by the IPC layer to
    /// detect stale waiter state after endpoint slot reuse.
    #[must_use]
    pub(crate) const fn generation(self) -> Generation {
        self.generation
    }

    /// Reconstruct an ID at a crate boundary. A generation-checked arena
    /// operation must still validate the returned value before using a slot.
    #[must_use]
    pub(crate) const fn from_parts(index: Index, generation: Generation) -> Self {
        Self { index, generation }
    }

    /// The canonical "first slot" identifier — index 0, generation 0.
    ///
    /// An empty arena's first allocation yields this identifier. It is
    /// used by [`crate::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE`] as the
    /// expected value for the BSP's post-allocation debug check. An
    /// identifier only refers to a live object after arena allocation.
    #[must_use]
    pub const fn first_slot() -> Self {
        Self {
            index: 0,
            generation: 0,
        }
    }
}

/// One storage cell of an [`Arena`]. Either populated or participating
/// in the free list.
struct Slot<T> {
    entry: Option<T>,
    generation: Generation,
    next_free: Option<Index>,
}

/// Fixed-capacity, heap-free, generation-tagged arena.
///
/// `N` is the compile-time capacity. The arena never allocates; free
/// slots form an embedded linked list threaded through `next_free`.
pub struct Arena<T, const N: usize> {
    slots: [Slot<T>; N],
    free_head: Option<Index>,
}

impl<T, const N: usize> Default for Arena<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> Arena<T, N> {
    /// Construct an empty arena with every slot threaded into the free
    /// list. The first allocation returns index `0`.
    ///
    /// Every slot index must fit in `u16`, so the capacity can be at most
    /// `u16::MAX + 1`. The `const` assertion rejects larger capacities
    /// at compile time.
    #[must_use]
    pub fn new() -> Self {
        const {
            assert!(
                N <= (Index::MAX as usize) + 1,
                "arena capacity exceeds the number of representable slot indices"
            );
        }

        let slots: [Slot<T>; N] = core::array::from_fn(|i| {
            let next = i.wrapping_add(1);
            let next_free = if next < N {
                // next < N and N <= Index::MAX + 1, so next fits.
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "next is below N, so it is at most Index::MAX"
                )]
                Some(next as Index)
            } else {
                None
            };
            Slot {
                entry: None,
                generation: 0,
                next_free,
            }
        });

        Self {
            slots,
            free_head: if N > 0 { Some(0) } else { None },
        }
    }

    /// Allocate a new slot, storing `value` in it. Returns a [`SlotId`]
    /// that refers to the allocation until it is freed.
    ///
    /// Returns `None` when every slot is in use.
    #[must_use]
    pub fn allocate(&mut self, value: T) -> Option<SlotId> {
        let head = self.free_head?;
        debug_assert!((head as usize) < N, "free_head out of bounds");
        let slot = self.slots.get_mut(head as usize)?;
        let next_free = slot.next_free;
        slot.entry = Some(value);
        slot.next_free = None;
        self.free_head = next_free;
        Some(SlotId {
            index: head,
            generation: slot.generation,
        })
    }

    /// Free the slot named by `id`, returning the stored value.
    ///
    /// The slot's `u32` generation advances and wraps after 2³² frees.
    /// Returns `None` if the id is stale (generation mismatch) or
    /// points at an already-free slot.
    pub fn free(&mut self, id: SlotId) -> Option<T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        let value = slot.entry.take()?;
        slot.generation = slot.generation.wrapping_add(1);
        slot.next_free = self.free_head;
        self.free_head = Some(id.index);
        Some(value)
    }

    /// Return a reference to the value at `id`, or `None` if stale /
    /// freed.
    #[must_use]
    pub fn get(&self, id: SlotId) -> Option<&T> {
        let slot = self.slots.get(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.entry.as_ref()
    }

    /// Return a mutable reference to the value at `id`, or `None` if
    /// stale / freed.
    pub fn get_mut(&mut self, id: SlotId) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.entry.as_mut()
    }

    /// Read a live entry through a trusted internal index link.
    pub(crate) fn get_at(&self, index: Index) -> Option<&T> {
        self.slots.get(usize::from(index))?.entry.as_ref()
    }

    /// Mutate a live entry through a trusted internal index link.
    pub(crate) fn get_at_mut(&mut self, index: Index) -> Option<&mut T> {
        self.slots.get_mut(usize::from(index))?.entry.as_mut()
    }

    /// Resolve a trusted internal index link to the current live slot ID.
    pub(crate) fn id_at(&self, index: Index) -> Option<SlotId> {
        let slot = self.slots.get(usize::from(index))?;
        slot.entry.as_ref()?;
        Some(SlotId {
            index,
            generation: slot.generation,
        })
    }

    /// Iterate over live values for a bounded reachability scan.
    pub(crate) fn values(&self) -> impl Iterator<Item = &T> {
        self.slots.iter().filter_map(|slot| slot.entry.as_ref())
    }

    /// Return `true` when `id` still names a live slot.
    #[must_use]
    pub fn contains(&self, id: SlotId) -> bool {
        self.get(id).is_some()
    }

    /// Return `true` when every slot is in use (the free list is empty).
    ///
    /// Useful for preflight capacity checks at composite operations
    /// that allocate from multiple resources — e.g.,
    /// `cap_create_address_space` checks both the arena and the
    /// capability table for capacity before allocating a PMM frame,
    /// so a downstream `ArenaFull` cannot leak the just-allocated
    /// frame (the `FrameProvider` trait has no `free_frame` method
    /// in v1; preflight + fail-fast is the structurally-safe path).
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.free_head.is_none()
    }
}

// Generate the typed arena API while keeping each kind's contract at its declaration.
macro_rules! typed_object_arena {
    (
        object: $object:ident, capacity: $capacity:ident,
        $(#[$handle_doc:meta])* handle: $handle:ident,
        $(#[$test_doc:meta])* test_handle,
        $(#[$arena_doc:meta])* arena: $arena:ident,
        $(#[$create_doc:meta])* create: $create:ident,
        $(#[$destroy_doc:meta])* destroy: $destroy:ident,
        $(#[$get_doc:meta])* get: $get:ident $(,)?
    ) => {
        $(#[$handle_doc])*
        #[derive(Copy, Clone, Debug, Eq, PartialEq)]
        pub struct $handle($crate::obj::arena::SlotId);

        impl $handle {
            pub(crate) const fn from_slot(slot: $crate::obj::arena::SlotId) -> Self {
                Self(slot)
            }

            pub(crate) const fn slot(self) -> $crate::obj::arena::SlotId {
                self.0
            }

            $(#[$test_doc])*
            #[cfg(test)]
            #[allow(dead_code, reason = "uniform test fixture API across object kinds")]
            #[must_use]
            pub(crate) const fn test_handle(index: u16, generation: u32) -> Self {
                Self($crate::obj::arena::SlotId::from_parts(index, generation))
            }
        }

        $(#[$arena_doc])*
        pub type $arena = $crate::obj::arena::Arena<$object, $capacity>;

        $(#[$create_doc])*
        /// # Errors
        ///
        /// A full arena returns [`ObjError::ArenaFull`][super::ObjError::ArenaFull].
        pub fn $create(arena: &mut $arena, object: $object) -> Result<$handle, $crate::obj::ObjError> {
            arena.allocate(object).map($handle::from_slot).ok_or($crate::obj::ObjError::ArenaFull)
        }

        $(#[$destroy_doc])*
        /// # Errors
        ///
        /// Stale or freed handles return [`ObjError::InvalidHandle`][super::ObjError::InvalidHandle].
        pub fn $destroy(arena: &mut $arena, handle: $handle) -> Result<$object, $crate::obj::ObjError> {
            arena.free(handle.slot()).ok_or($crate::obj::ObjError::InvalidHandle)
        }

        $(#[$get_doc])*
        #[must_use]
        pub fn $get(arena: &$arena, handle: $handle) -> Option<&$object> {
            arena.get(handle.slot())
        }
    };
}

pub(crate) use typed_object_arena;

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests may use pragmas forbidden in production kernel code"
)]
mod tests {
    use super::Arena;

    #[test]
    fn allocate_and_get_round_trip() {
        let mut arena: Arena<u32, 4> = Arena::new();
        let id = arena.allocate(42).unwrap();
        assert_eq!(arena.get(id), Some(&42));
        assert!(arena.contains(id));
    }

    #[test]
    fn free_invalidates_id() {
        let mut arena: Arena<u32, 4> = Arena::new();
        let id = arena.allocate(7).unwrap();
        assert_eq!(arena.free(id), Some(7));
        assert_eq!(arena.get(id), None);
        assert!(!arena.contains(id));
    }

    #[test]
    fn free_then_allocate_bumps_generation() {
        let mut arena: Arena<u32, 4> = Arena::new();
        let first = arena.allocate(1).unwrap();
        arena.free(first).unwrap();
        let second = arena.allocate(2).unwrap();
        assert_eq!(first.index(), second.index(), "slot reuse expected");
        assert_ne!(first.generation(), second.generation());
        assert_eq!(arena.get(first), None, "stale id must fail");
        assert_eq!(arena.get(second), Some(&2));
    }

    #[test]
    fn exhaustion_returns_none() {
        let mut arena: Arena<u8, 2> = Arena::new();
        let _a = arena.allocate(1).unwrap();
        let _b = arena.allocate(2).unwrap();
        assert!(arena.allocate(3).is_none());
    }

    #[test]
    fn free_middle_then_allocate_reuses_that_slot() {
        let mut arena: Arena<u32, 3> = Arena::new();
        let a = arena.allocate(10).unwrap();
        let b = arena.allocate(20).unwrap();
        let c = arena.allocate(30).unwrap();
        arena.free(b).unwrap();
        let d = arena.allocate(99).unwrap();
        assert_eq!(d.index(), b.index(), "b's slot was reused");
        assert_eq!(arena.get(a), Some(&10));
        assert_eq!(arena.get(c), Some(&30));
        assert_eq!(arena.get(d), Some(&99));
        assert_eq!(arena.get(b), None);
    }

    #[test]
    fn get_mut_permits_mutation() {
        let mut arena: Arena<u32, 2> = Arena::new();
        let id = arena.allocate(1).unwrap();
        *arena.get_mut(id).unwrap() = 2;
        assert_eq!(arena.get(id), Some(&2));
    }

    #[test]
    fn trusted_index_access_observes_only_live_entries() {
        let mut arena: Arena<u8, 2> = Arena::new();
        let old = arena.allocate(7).unwrap();
        let second = arena.allocate(8).unwrap();
        let index = old.index();

        assert_eq!(arena.id_at(index), Some(old));
        assert_eq!(arena.get_at(index), Some(&7));
        *arena.get_at_mut(index).unwrap() = 9;
        assert_eq!(arena.values().copied().collect::<Vec<_>>(), vec![9, 8]);

        assert_eq!(arena.free(old), Some(9));
        assert_eq!(arena.id_at(index), None);
        assert_eq!(arena.get_at(index), None);
        assert_eq!(arena.get_at_mut(index), None);
        assert_eq!(arena.values().copied().collect::<Vec<_>>(), vec![8]);
        let reused = arena.allocate(10).unwrap();
        assert_eq!(arena.id_at(index), Some(reused));
        assert_eq!(
            arena.get(super::SlotId::from_parts(index, old.generation())),
            None
        );
        assert_eq!(arena.get(second), Some(&8));

        assert_eq!(arena.id_at(u16::MAX), None);
        assert_eq!(arena.get_at(u16::MAX), None);
        assert_eq!(arena.get_at_mut(u16::MAX), None);
    }

    #[test]
    fn empty_capacity_arena_has_no_free_slot() {
        let mut arena: Arena<u32, 0> = Arena::new();
        assert!(arena.allocate(0).is_none());
    }
}
