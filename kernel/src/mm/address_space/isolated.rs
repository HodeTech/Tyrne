//! Private management domain for ADR-0054. No handle to this table or
//! arena is published to a task. Retirement requires driver detach and
//! synchronized sweep before removing software authority. Only the inventory
//! owner may release physical backing after all accesses have drained.
use super::{
    cap_map, cap_unmap, create_address_space, destroy_address_space, get_address_space,
    get_address_space_mut, resolve_address_space_cap, AddressSpace, AddressSpaceArena,
    AddressSpaceError as Error, AddressSpaceHandle, CapHandle, CapObject, CapRights,
    CapabilityTable, FrameProvider, MappingFlags, Mmu, PhysFrame, VirtAddr,
};
use crate::cap::Capability;
use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, Ordering};

// ADR-0057. One claim across all driver types. No release, including on drop.
// This bit conveys exclusion only. STORE publishes the initialized manager.
static CLAIMED: AtomicBool = AtomicBool::new(false);

fn claim_with(mut attempt: impl FnMut() -> Result<bool, bool>) -> Result<(), Error> {
    for _ in 0..16 {
        match attempt() {
            Ok(_) => return Ok(()),
            Err(true) => return Err(Error::IsolatedDomainClaimed),
            Err(false) => {}
        }
    }
    Err(Error::IsolatedClaimExhausted)
}

#[inline(never)]
fn claim_boot_domain() -> Result<(), Error> {
    claim_with(|| CLAIMED.compare_exchange_weak(false, true, Ordering::Relaxed, Ordering::Relaxed))
}

/// The isolated driver extends the ordinary local MMU completion contract.
/// Its invalidations must synchronize every admitted user of a shared root.
pub trait IsolatedDriver: Mmu {
    /// Driver-specific construction witness, consumed once at registration.
    type Candidate;
    /// Return a fresh, exclusively owned root with zero leaves. A driver may
    /// establish this by construction or validate it here before handoff.
    fn into_empty(candidate: Self::Candidate) -> Option<Self::AddressSpace>;
    /// Read the immutable allocation generation. Ordinary roots return zero.
    fn generation(space: &Self::AddressSpace) -> u32;
    /// Check the live command, detach every owner and complete the final
    /// synchronized sweep. Reject before mutation or stop on partial failure.
    fn detach_and_sweep(&self, space: &Self::AddressSpace) -> bool;
}

/// Identity of one live root in this management domain, including both generations.
/// Deliberately omit Debug to keep both management handles private.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Registration {
    domain: NonZeroUsize,
    generation: u32,
    root: PhysFrame,
    cap: CapHandle,
    handle: AddressSpaceHandle,
}

/// Exclusive manager for unpublished, nondelegable isolated roots.
/// Share only inert hardware identities with authorized readers.
pub struct Isolated<M: Mmu> {
    domain: NonZeroUsize,
    high_water: u32,
    leaves: [usize; super::ADDRESS_SPACE_ARENA_CAPACITY],
    table: CapabilityTable,
    arena: AddressSpaceArena<M>,
}

impl<M: IsolatedDriver> Isolated<M> {
    /// Permanently claim the only production manager for this boot.
    ///
    /// # Errors
    ///
    /// A second claim returns [`Error::IsolatedDomainClaimed`]. Sixteen
    /// failed exclusive stores return [`Error::IsolatedClaimExhausted`].
    pub fn new() -> Result<Self, Error> {
        claim_boot_domain()?;
        Ok(Self::empty(NonZeroUsize::MIN))
    }

    fn empty(domain: NonZeroUsize) -> Self {
        Self {
            domain,
            high_water: 0,
            leaves: [0; super::ADDRESS_SPACE_ARENA_CAPACITY],
            table: CapabilityTable::new(),
            arena: AddressSpaceArena::new(),
        }
    }

    #[cfg(test)]
    pub(super) fn simulated(identity: NonZeroUsize) -> Self {
        Self::empty(identity)
    }

    /// Construct and record a root after checking capacity and root uniqueness.
    ///
    /// The constructor must supply an empty private root at `root`. The caller keeps
    /// responsibility for the physical inventory throughout.
    ///
    /// # Errors
    ///
    /// Reject a duplicate root or exhausted storage before calling `create`.
    /// Reject a nonempty candidate, a different root or a stale generation.
    pub fn register(
        &mut self,
        mmu: &M,
        root: PhysFrame,
        create: impl FnOnce() -> M::Candidate,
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
        let inner = M::into_empty(create()).ok_or(Error::InvalidLeafCount)?;
        if mmu.address_space_root(&inner) != root {
            return Err(Error::RootMismatch);
        }
        let generation = M::generation(&inner);
        if generation <= self.high_water {
            return Err(Error::InvalidGeneration);
        }
        let handle =
            create_address_space(&mut self.arena, AddressSpace::from_mmu_address_space(inner))?;
        match self.table.insert_root(Capability::new(
            CapRights::empty(),
            CapObject::AddressSpace(handle),
        )) {
            Ok(cap) => {
                self.high_water = generation;
                Ok(Registration {
                    generation,
                    domain: self.domain,
                    root,
                    cap,
                    handle,
                })
            }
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
            .filter(|space| M::generation(space) == id.generation)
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
        let leaves = &mut self.leaves[usize::from(id.handle.slot().index())];
        let next = leaves.checked_add(1).ok_or(Error::InvalidLeafCount)?;
        cap_map(
            &self.table,
            id.cap,
            mmu,
            frames,
            &mut self.arena,
            va,
            frame,
            flags,
        )?;
        *leaves = next;
        Ok(())
    }

    /// Remove one leaf after checking the complete registration.
    /// A shared-domain driver also checks its allowed backing before removal.
    ///
    /// # Errors
    ///
    /// Reject stale authority and propagate the ordinary removal errors.
    pub fn unmap(&mut self, id: Registration, mmu: &M, va: VirtAddr) -> Result<PhysFrame, Error> {
        self.resolve(mmu, id)?;
        let frame = cap_unmap(&self.table, id.cap, mmu, &mut self.arena, va)?;
        self.account_removal(id, 1);
        Ok(frame)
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
            self.account_removal(id, results.iter().filter(|r| r.is_ok()).count());
        }
        results
    }

    fn account_removal(&mut self, id: Registration, count: usize) {
        // Committed unmaps must return their frames. Impossible counts
        // permanently disqualify the registration from retirement.
        let leaves = &mut self.leaves[usize::from(id.handle.slot().index())];
        if *leaves != usize::MAX {
            *leaves = leaves.checked_sub(count).unwrap_or(usize::MAX);
        }
    }

    /// Detach and sweep the empty tree before retiring its sole authority.
    /// This operation by itself cannot authorize freeing any allocation.
    ///
    /// # Errors
    ///
    /// Reject stale authority, live leaves or missing driver completion.
    pub fn retire(&mut self, mmu: &M, id: Registration) -> Result<(), Error> {
        let space = self.resolve(mmu, id)?;
        if self.leaves[usize::from(id.handle.slot().index())] != 0 || !mmu.detach_and_sweep(space) {
            return Err(Error::IncompleteRetirement);
        }
        self.table.cap_drop(id.cap).map_err(Error::CapError)?;
        destroy_address_space(&mut self.arena, id.handle)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{claim_with, Error, Isolated};
    use tyrne_test_hal::FakeMmu;

    #[test]
    fn claim_has_a_finite_exclusive_budget() {
        let mut attempts = 0;
        assert_eq!(
            claim_with(|| {
                attempts += 1;
                Err(false)
            }),
            Err(Error::IsolatedClaimExhausted)
        );
        assert_eq!(attempts, 16);
        let mut attempts = 0;
        assert_eq!(
            claim_with(|| {
                attempts += 1;
                if attempts == 16 {
                    Ok(false)
                } else {
                    Err(false)
                }
            }),
            Ok(())
        );
        assert_eq!(attempts, 16);
        assert_eq!(claim_with(|| Err(true)), Err(Error::IsolatedDomainClaimed));
    }

    #[test]
    fn production_claim_survives_drop() {
        {
            assert!(Isolated::<FakeMmu>::new().is_ok());
        }
        assert!(matches!(
            Isolated::<FakeMmu>::new(),
            Err(Error::IsolatedDomainClaimed)
        ));
    }
}
