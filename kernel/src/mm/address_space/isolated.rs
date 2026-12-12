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

/// Relative to this management domain, including both generations.
/// Deliberately omit Debug to keep both management handles private.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Registration {
    cap: CapHandle,
    handle: AddressSpaceHandle,
}

/// Exclusive manager for unpublished, nondelegable isolated roots.
/// Share only inert hardware identities with authorized readers.
pub struct Isolated<M: Mmu> {
    table: CapabilityTable,
    arena: AddressSpaceArena<M>,
}

impl<M: Mmu> Default for Isolated<M> {
    fn default() -> Self {
        Self {
            table: CapabilityTable::new(),
            arena: AddressSpaceArena::new(),
        }
    }
}

impl<M: Mmu> Isolated<M> {
    /// Record an already constructed root, retaining the only capability.
    ///
    /// # Errors
    ///
    /// Return the allocation failure. No registration escapes on error.
    pub fn register(&mut self, inner: M::AddressSpace) -> Result<Registration, Error> {
        let handle =
            create_address_space(&mut self.arena, AddressSpace::from_mmu_address_space(inner))?;
        match self.table.insert_root(Capability::new(
            CapRights::empty(),
            CapObject::AddressSpace(handle),
        )) {
            Ok(cap) => Ok(Registration { cap, handle }),
            Err(error) => {
                destroy_address_space(&mut self.arena, handle)?;
                Err(Error::CapError(error))
            }
        }
    }

    /// Check both generations in this domain. This is no backing lease.
    ///
    /// # Errors
    ///
    /// Reject stale or mismatched identities before using the root.
    pub fn resolve(&self, id: Registration) -> Result<&M::AddressSpace, Error> {
        if resolve_address_space_cap(&self.table, id.cap)? != id.handle {
            return Err(Error::StaleHandle);
        }
        get_address_space(&self.arena, id.handle)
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
        self.resolve(id)?;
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
    ///
    /// # Errors
    ///
    /// Reject stale authority and propagate the ordinary removal errors.
    pub fn unmap(&mut self, id: Registration, mmu: &M, va: VirtAddr) -> Result<PhysFrame, Error> {
        self.resolve(id)?;
        cap_unmap(&self.table, id.cap, mmu, &mut self.arena, va)
    }

    /// Remove two leaves with one full invalidation. Each result reports
    /// its own commit, even if only one leaf was present. Neither frame
    /// escapes before the common completion point.
    pub fn unmap_pair(
        &mut self,
        id: Registration,
        mmu: &M,
        pages: [VirtAddr; 2],
    ) -> [Result<PhysFrame, Error>; 2] {
        if let Err(error) = self.resolve(id) {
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
    pub fn retire(&mut self, id: Registration) -> Result<(), Error> {
        self.resolve(id)?;
        self.table.cap_drop(id.cap).map_err(Error::CapError)?;
        destroy_address_space(&mut self.arena, id.handle)?;
        Ok(())
    }
}
