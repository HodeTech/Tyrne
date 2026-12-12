//! Sole controller. Reserve all pages before walking. Never hold the
//! allocator across a descriptor change, TLBI or peer synchronization.
use super::{
    bootstrap_table, empty_root, flags, installed, members, note, require, require_primary, round,
    stop_check, Driver, Isolated, Mmu, MmuError, Permit, PhysFrame, Role, Space, VirtAddr, AFTER,
    BEFORE, COPY, CPU, DATA, DETACH, GAP, GATE, GENERATION, INSPECT, LEAVE, PAGE, PAGE_SIZE, ROOT,
    SECOND, STORE, VA, WRITABLE, WRITE,
};
use crate::{primary::Access, BspPmm, PMM};
use core::sync::atomic::Ordering::{Acquire, Release};
use tyrne_hal::{phys_to_kernel_va, FrameProvider};
use tyrne_kernel::mm::address_space::isolated::Registration;
use tyrne_kernel::mm::AddressSpaceError;

type Store = Isolated<Driver>;

/// Only `Tree::create` can mint this non-copyable witness in the owner module.
/// Copied `Space` identities, including `RETIRED`, cannot serve as candidates.
pub struct FreshRoot(Space);

impl tyrne_kernel::mm::address_space::isolated::IsolatedDriver for Driver {
    type Candidate = FreshRoot;

    fn into_empty(candidate: FreshRoot) -> Option<Space> {
        Some(candidate.0)
    }

    fn generation(space: &Space) -> u32 {
        space.generation
    }

    fn detach_and_sweep(&self, space: &Space) -> bool {
        let Some(mut permit) = self.permit else {
            return false;
        };
        if permit.role != Role::Sweep || !permit.matches(space) || !permit.writer() {
            return false;
        }
        // Only the exclusive owner can advance the closed epoch. DETACH
        // verifies every empty root. complete performs full TLBI and SYNC.
        round(&require_primary(), DETACH);
        permit.epoch = GATE.epoch();
        require(permit.matches(space) && permit.writer() && installed(empty_root()));
        permit.complete();
        stop_check();
        true
    }
}
const FIRST: u64 = 0x1133_5577;
const OTHER: u64 = 0x2244_6688;
const NEW: u64 = 0xaabb_ccdd;
const FRESH: u64 = 0x7788_99aa;

fn allocate<R>(here: &Access, f: impl FnOnce(&mut BspPmm) -> R) -> R {
    stop_check();
    require(GATE.closed(GATE.epoch(), members()));
    PMM.get(here)
        .try_with(CPU.get(here), f)
        .unwrap_or_else(|_| crate::run::fail())
}

fn take(here: &Access, seed: Option<u64>) -> PhysFrame {
    // Ownership moves out before zero checking or any terminal action.
    let page = allocate(here, BspPmm::alloc_frame).unwrap_or_else(|| crate::run::fail());
    require(!bootstrap_table(page));
    let raw = phys_to_kernel_va(page.addr()).0 as *const u64;
    for i in 0..PAGE_SIZE / 8 {
        // SAFETY: Exclusive fresh aligned PMM page and bounded word index.
        // Volatile verifies actual backing. Audit: UNSAFE-2026-0049.
        require(unsafe { raw.add(i).read_volatile() } == 0);
    }
    if let Some(value) = seed {
        // SAFETY: Still fresh and unmapped. The direct
        // map reaches an aligned owned PMM allocation without other accesses.
        // No typed mapping exists yet. Audit: UNSAFE-2026-0049.
        unsafe {
            (phys_to_kernel_va(page.addr()).0 as *mut u64).write_volatile(value);
        }
    }
    page
}

struct Tables([Option<PhysFrame>; 3]);
// SAFETY: The only nonempty instance receives three distinct pages
// from take, none used as roots or data. Transfer each exclusive page
// once. The inventory tracks allocation for teardown, never access.
// A bare address cannot prove ownership. Audit: UNSAFE-2026-0049.
unsafe impl FrameProvider for Tables {
    fn alloc_frame(&mut self) -> Option<PhysFrame> {
        self.0.iter_mut().find_map(Option::take)
    }
}

struct Tree {
    id: Registration,
    space: Space,
    pages: [PhysFrame; 7],
}

impl Tree {
    fn create(here: &Access, store: &mut Store, generation: u32, initial: u64) -> Self {
        // The initial DETACH, or the DETACH in retirement before a PA is
        // reissued, left every member on the empty root. Construction runs
        // closed, so nobody can install this allocation before it is complete.
        require(installed(empty_root()));
        let pages: [PhysFrame; 7] = {
            [
                None,
                None,
                None,
                None,
                Some(initial),
                Some(OTHER),
                Some(NEW),
            ]
            .map(|seed| take(here, seed))
        };
        let [root, l1, l2, l3, first, second, _] = pages;
        require(generation != 0);
        // A tagged identity is usable only after manager registration
        // and binding to an authorized command. All seven remain owned.
        let space = Space { root, generation };
        let id = store
            // take(here, None) verified every word in this exclusively
            // owned L0. No table write or publication has intervened.
            .register(&Driver::new(), root, || FreshRoot(space))
            .unwrap_or_else(|_| crate::run::fail());
        let tree = Self { id, space, pages };
        let mut tables = Tables([Some(l1), Some(l2), Some(l3)]);
        tree.describe(first, initial, true);
        let driver = tree.authorize(store, Role::Build, None);
        store
            .map(id, &driver, &mut tables, VA, first, flags())
            .unwrap_or_else(|_| crate::run::fail());
        require(tables.0.iter().all(Option::is_none));
        tree.describe(second, OTHER, false);
        let driver = tree.authorize(store, Role::Map(SECOND), None);
        store
            .map(id, &driver, &mut tables, SECOND, second, flags())
            .unwrap_or_else(|_| crate::run::fail());
        tree.describe(first, initial, true);
        tree
    }

    fn describe(&self, page: PhysFrame, value: u64, write: bool) {
        require(GATE.closed(GATE.epoch(), members()) && self.pages[4..].contains(&page));
        ROOT.store(self.space.root.as_usize(), Release);
        GENERATION.store(self.space.generation, Release);
        PAGE.store(page.as_usize(), Release);
        DATA.store(value, Release);
        WRITABLE.store(u32::from(write), Release);
    }

    fn authorize(&self, store: &Store, role: Role, leaves: Option<[PhysFrame; 2]>) -> Driver {
        stop_check();
        let space = store
            .resolve(&Driver::new(), self.id)
            .unwrap_or_else(|_| crate::run::fail());
        let permit = Permit {
            epoch: GATE.epoch(),
            id: 0,
            generation: self.space.generation,
            role,
            leaves,
        };
        require(permit.writer() && permit.matches(space) && self.space.root == space.root);
        Driver {
            permit: Some(permit),
        }
    }

    fn map(
        &self,
        store: &mut Store,
        tables: &mut Tables,
        page: PhysFrame,
        value: u64,
        write: bool,
    ) {
        self.describe(page, value, write);
        let driver = self.authorize(store, Role::Map(VA), None);
        store
            .map(self.id, &driver, tables, VA, page, flags())
            .unwrap_or_else(|_| crate::run::fail());
    }

    fn remove(&self, store: &mut Store) {
        let expected = self.pages[4];
        let driver = self.authorize(store, Role::Unmap, Some([expected, self.pages[5]]));
        require(PAGE.load(Acquire) == expected.as_usize());
        require(store.unmap(self.id, &driver, VA) == Ok(expected));
    }

    fn check_live_rejections(&self, store: &mut Store) {
        require(installed(self.space.root.as_usize()));
        let cold = VirtAddr(1 << 39);
        let driver = self.authorize(store, Role::Map(cold), None);
        require(
            store.map(
                self.id,
                &driver,
                &mut Tables([None; 3]),
                cold,
                self.pages[4],
                flags(),
            ) == Err(AddressSpaceError::MmuMapError(MmuError::ProtectedTable)),
        );
        let driver = self.authorize(store, Role::Unmap, Some([self.pages[6], self.pages[5]]));
        require(
            store.unmap(self.id, &driver, VA)
                == Err(AddressSpaceError::MmuUnmapError(MmuError::ProtectedTable)),
        );
    }

    fn recycle_leaf(&mut self, here: &Access) {
        let old = self.pages[4];
        require(PAGE.load(Acquire) == self.pages[6].as_usize());
        allocate(here, |pmm| {
            // SAFETY: Sole former leaf, removed and synchronized. Its
            // replacement uses another PA. No outstanding access or
            // token. Only PMM can retire it. Audit: UNSAFE-2026-0049.
            unsafe { pmm.free_frame(old) }
        })
        .unwrap_or_else(|_| crate::run::fail());
        self.pages[4] = take(here, Some(FRESH));
        require(self.pages[4] == old);
        note(0, 12);
    }

    fn retire(self, here: &Access, store: &mut Store, index: usize) {
        self.describe(self.pages[index], 0, false);
        let driver = self.authorize(store, Role::Pair, Some([self.pages[index], self.pages[5]]));
        let results = store.unmap_pair(self.id, &driver, [VA, SECOND]);
        require(results == [Ok(self.pages[index]), Ok(self.pages[5])]);
        let mmu = self.authorize(store, Role::Sweep, None);
        store
            .retire(&mmu, self.id)
            .unwrap_or_else(|_| crate::run::fail());
        require(store.resolve(&mmu, self.id).is_err());
        GENERATION.store(0, Release);
        ROOT.store(0, Release);
        for page in self.pages {
            allocate(here, |pmm| {
                // SAFETY: Both leaves removed, full sweep after every
                // CPU detached, object retired, no pending token or
                // borrower. Inventory consumed exactly once. Numerical
                // PMM checks are insufficient. Audit: UNSAFE-2026-0049.
                unsafe { pmm.free_frame(page) }
            })
            .unwrap_or_else(|_| crate::run::fail());
        }
        note(0, 13);
    }
}

pub(super) fn exercise() {
    let here = require_primary();
    let store = &mut *STORE.borrow_mut(&here);
    let baseline = allocate(&here, |pmm| pmm.stats());
    let mut first = Tree::create(&here, store, 1, FIRST);
    let other = Tree::create(&here, store, 2, OTHER);
    first.describe(first.pages[4], FIRST, true);
    if members() > 1 {
        round(&here, BEFORE);
        round(&here, AFTER);
        round(&here, LEAVE);
    }
    round(&here, INSPECT);
    first.check_live_rejections(store);
    round(&here, WRITE);
    if members() > 1 {
        // No intervening command may hide a premature copy report.
        round(&here, COPY);
    }
    // Keep TTBR0 installed through both same-PA permission reduction
    // and replacement by a different PA at the same low VA.
    first.remove(store);
    first.map(store, &mut Tables([None; 3]), first.pages[4], FIRST, false);
    round(&here, INSPECT);
    first.remove(store);
    round(&here, GAP);
    first.map(store, &mut Tables([None; 3]), first.pages[6], NEW, false);
    round(&here, INSPECT);
    first.recycle_leaf(&here);
    round(&here, INSPECT);
    other.describe(other.pages[4], OTHER, true);
    round(&here, INSPECT);
    first.describe(first.pages[6], NEW, false);
    round(&here, INSPECT);
    let old = first.space;
    let stale = first.id;
    first.retire(&here, store, 6);
    let fresh = Tree::create(&here, store, 3, FRESH);
    require(
        old.root == fresh.space.root
            && stale != fresh.id
            && store.resolve(&Driver::new(), stale).is_err(),
    );
    require(Driver::new().translate(&old, VA) == Err(MmuError::ProtectedTable));
    require(Driver::new().translate(&old, VirtAddr(1 << 48)) == Err(MmuError::ProtectedTable));
    require(store.unmap(stale, &Driver::new(), VA).is_err());
    super::RETIRED.init(old);
    round(&here, INSPECT);
    fresh.retire(&here, store, 4);
    other.retire(&here, store, 4);
    require(allocate(&here, |pmm| pmm.stats()) == baseline);
    note(0, 15);
}
