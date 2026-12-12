//! Private management domain for ADR-0054. No handle to this table or
//! arena is published to a task. Retirement removes software authority
//! only. The owner must separately discharge all access and MMU duties.
use super::{
    cap_map, cap_unmap, create_address_space, destroy_address_space, get_address_space,
    get_address_space_mut, resolve_address_space_cap, AddressSpace, AddressSpaceArena,
    AddressSpaceError as Error, AddressSpaceHandle, CapHandle, CapObject, CapRights,
    CapabilityTable, FrameProvider, MappingFlags, Mmu, PhysFrame, VirtAddr,
};
use crate::cap::Capability;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicUsize, Ordering};

// Relaxed ordering suffices for uniqueness. Each store publishes its own state.
// The BSP creates its sole domain before starting any peer.
static NEXT_DOMAIN: AtomicUsize = AtomicUsize::new(1);

/// Identity of one live root in this management domain, including both generations.
/// Deliberately omit Debug to keep both management handles private.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Registration {
    domain: NonZeroUsize,
    root: PhysFrame,
    cap: CapHandle,
    handle: AddressSpaceHandle,
}

/// Exclusive manager for unpublished, nondelegable isolated roots.
/// Share only inert hardware identities with authorized readers.
pub struct Isolated<M: Mmu> {
    domain: NonZeroUsize,
    table: CapabilityTable,
    arena: AddressSpaceArena<M>,
}

impl<M: Mmu> Isolated<M> {
    /// Create an empty management domain.
    ///
    /// # Errors
    ///
    /// Return [`Error::IsolatedDomainsExhausted`] before a domain identity could repeat.
    pub fn new() -> Result<Self, Error> {
        let domain = NEXT_DOMAIN
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                next.checked_add(1)
            })
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or(Error::IsolatedDomainsExhausted)?;
        Ok(Self {
            domain,
            table: CapabilityTable::new(),
            arena: AddressSpaceArena::new(),
        })
    }

    /// Construct and record a root after checking capacity and root uniqueness.
    ///
    /// The constructor must return a space at `root`. The caller keeps
    /// responsibility for the physical inventory throughout.
    ///
    /// # Errors
    ///
    /// Reject a duplicate root or exhausted storage before calling `create`.
    /// Reject a constructor result whose root differs from `root`.
    pub fn register(
        &mut self,
        mmu: &M,
        root: PhysFrame,
        create: impl FnOnce() -> M::AddressSpace,
    ) -> Result<Registration, Error> {
        if self
            .arena
            .values()
            .any(|space| space.root_frame(mmu) == root)
        {
            return Err(Error::DuplicateRoot);
        }
        if self.arena.is_full() {
            return Err(Error::ArenaFull);
        }
        if self.table.is_full() {
            return Err(Error::CapError(super::CapError::CapsExhausted));
        }
        let inner = create();
        if mmu.address_space_root(&inner) != root {
            return Err(Error::RootMismatch);
        }
        let handle =
            create_address_space(&mut self.arena, AddressSpace::from_mmu_address_space(inner))?;
        match self.table.insert_root(Capability::new(
            CapRights::empty(),
            CapObject::AddressSpace(handle),
        )) {
            Ok(cap) => Ok(Registration {
                domain: self.domain,
                root,
                cap,
                handle,
            }),
            Err(error) => {
                destroy_address_space(&mut self.arena, handle)?;
                Err(Error::CapError(error))
            }
        }
    }

    /// Check the domain, both generations, and the live root.
    ///
    /// # Errors
    ///
    /// Reject stale or mismatched identities before using the root.
    pub fn resolve(&self, mmu: &M, id: Registration) -> Result<&M::AddressSpace, Error> {
        if id.domain != self.domain || resolve_address_space_cap(&self.table, id.cap)? != id.handle
        {
            return Err(Error::StaleHandle);
        }
        get_address_space(&self.arena, id.handle)
            .filter(|space| space.root_frame(mmu) == id.root)
            .map(AddressSpace::inner)
            .ok_or(Error::StaleHandle)
    }

    /// Install one leaf with the supplied driver's completion scope.
    ///
    /// # Errors
    ///
    /// Reject stale authority and propagate the ordinary mapping errors.
    pub fn map(
        &mut self,
        id: Registration,
        mmu: &M,
        frames: &mut dyn FrameProvider,
        va: VirtAddr,
        frame: PhysFrame,
        flags: MappingFlags,
    ) -> Result<(), Error> {
        self.resolve(mmu, id)?;
        cap_map(
            &self.table,
            id.cap,
            mmu,
            frames,
            &mut self.arena,
            va,
            frame,
            flags,
        )
    }

    /// Remove one leaf after checking the complete registration.
    /// A shared-domain driver also checks its allowed backing before removal.
    ///
    /// # Errors
    ///
    /// Reject stale authority and propagate the ordinary removal errors.
    pub fn unmap(&mut self, id: Registration, mmu: &M, va: VirtAddr) -> Result<PhysFrame, Error> {
        self.resolve(mmu, id)?;
        cap_unmap(&self.table, id.cap, mmu, &mut self.arena, va)
    }

    /// Remove two leaves with one full invalidation. Each result reports
    /// its own commit, even if only one leaf was present. Neither frame
    /// escapes before the common completion point. A shared-domain driver
    /// checks the allowed backing for each leaf before removing it.
    pub fn unmap_pair(
        &mut self,
        id: Registration,
        mmu: &M,
        pages: [VirtAddr; 2],
    ) -> [Result<PhysFrame, Error>; 2] {
        if let Err(error) = self.resolve(mmu, id) {
            return [Err(error); 2];
        }
        let Some(space) = get_address_space_mut(&mut self.arena, id.handle) else {
            return [Err(Error::StaleHandle); 2];
        };
        let results = pages.map(|va| {
            mmu.unmap(space.inner_mut(), va)
                .map(|(token, frame)| {
                    token.ignore();
                    frame
                })
                .map_err(Error::MmuUnmapError)
        });
        if results.iter().any(Result::is_ok) {
            mmu.invalidate_tlb_all();
        }
        results
    }

    /// Retire the sole authority and live object after verified detach.
    /// This operation by itself cannot authorize freeing any allocation.
    ///
    /// # Errors
    ///
    /// Reject a stale registration before consuming the capability.
    pub fn retire(&mut self, mmu: &M, id: Registration) -> Result<(), Error> {
        self.resolve(mmu, id)?;
        self.table.cap_drop(id.cap).map_err(Error::CapError)?;
        destroy_address_space(&mut self.arena, id.handle)?;
        Ok(())
    }
}
