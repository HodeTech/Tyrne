//! ADR-0054. Fixed-membership live translations on QEMU virt.
//! All cores are on high run stacks with DAIF masked. CPU 0 alone
//! holds the management table, arena and physical allocation inventory.
use super::{
    bootstrap_table, empty_root, installed, switch_low, MappingFlags, Mmu, MmuError, PhysAddr,
    PhysFrame, QemuVirtAddressSpace as Space, QemuVirtMmu as Driver, VirtAddr, PAGE_SIZE, SEALED,
};
use crate::{
    primary::{require_primary, Local, Owned, Primary},
    rendezvous::{self, Gate, ABORTED, RELEASED},
    run::{budget, count, fail, observed_stop, require, TYRNE_SETUP},
    CPU,
};
use core::{
    arch::asm,
    sync::atomic::{
        AtomicU32, AtomicU64, AtomicUsize,
        Ordering::{Acquire, Relaxed, Release},
    },
};
use tyrne_kernel::{
    mm::address_space::isolated::Isolated,
    syscall::{copy_from_user, UserAccessWindow},
};

mod owner;
const VA: VirtAddr = VirtAddr(0x0080_0000);
const SECOND: VirtAddr = VirtAddr(VA.0 + PAGE_SIZE);
const DETACH: u32 = 1;
const SYNC: u32 = 2;
const INSPECT: u32 = 3;
const COPY: u32 = 4;
const BEFORE: u32 = 5;
const AFTER: u32 = 6;
const LEAVE: u32 = 7;
const WRITE: u32 = 8;
const GAP: u32 = 9;
const FINISH: u32 = 10;

static RETIRED: Primary<Space> = Primary::new();
static STORE: Owned<Isolated<Driver>> = Owned::new();
static GATE: Gate = Gate::new();
static OP: AtomicU32 = AtomicU32::new(0);
static PAUSED: AtomicU32 = AtomicU32::new(0);
static ROOT: AtomicUsize = AtomicUsize::new(0);
static GENERATION: AtomicU32 = AtomicU32::new(0);
static PAGE: AtomicUsize = AtomicUsize::new(0);
static DATA: AtomicU64 = AtomicU64::new(0);
static WRITABLE: AtomicU32 = AtomicU32::new(0);
static LOOKUPS: AtomicU32 = AtomicU32::new(0);

// SAFETY: The unique TYRNE_HANDOFF export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0047.
#[unsafe(no_mangle)]
static TYRNE_HANDOFF: AtomicU32 = AtomicU32::new(0);
const _: () = assert!(ABORTED == 1);
// SAFETY: The unique TYRNE_MEMORY export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0047.
#[unsafe(no_mangle)]
static TYRNE_MEMORY: [[AtomicU32; 16]; 4] = [const { [const { AtomicU32::new(0) }; 16] }; 4];
// SAFETY: The unique TYRNE_COST export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0047.
#[unsafe(no_mangle)]
static TYRNE_COST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn note(id: usize, index: usize) {
    let word = &TYRNE_MEMORY[id][index];
    word.store(
        word.load(Relaxed).checked_add(1).unwrap_or_else(|| fail()),
        Release,
    );
}

fn members() -> usize {
    let n = TYRNE_SETUP.load(Acquire) as usize;
    require((1..=4).contains(&n));
    n
}

fn stop_check() {
    if TYRNE_HANDOFF.load(Acquire) == ABORTED {
        observed_stop();
    }
}

fn wait(here: &Local, ready: impl Fn() -> bool) {
    let mut within = budget(CPU.get(here).frequency_hz());
    while within() {
        stop_check();
        if ready() {
            let in_time = within();
            stop_check();
            require(in_time);
            return;
        }
        core::hint::spin_loop();
    }
    stop_check();
    fail()
}

fn frame(pa: usize) -> PhysFrame {
    PhysFrame::from_aligned(PhysAddr(pa)).unwrap_or_else(|| fail())
}
fn flags() -> MappingFlags {
    if WRITABLE.load(Acquire) == 1 {
        MappingFlags::USER | MappingFlags::WRITE
    } else {
        MappingFlags::USER
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Reader,
    Build,
    Map(VirtAddr),
    Unmap,
    Pair,
    Sweep,
}

// Private value. Every use checks the exact command and physical owner.
// A reader that already entered may finish even after admission closes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Permit {
    epoch: u32,
    generation: u32,
    id: usize,
    role: Role,
    leaves: Option<[PhysFrame; 2]>,
}
impl Permit {
    fn matches(self, space: &Space) -> bool {
        self.generation != 0
            && self.generation == space.generation
            && self.generation == GENERATION.load(Acquire)
            && space.root.as_usize() == ROOT.load(Acquire)
            && !bootstrap_table(space.root)
            && crate::cpu::affinity() == self.id as u64
    }

    fn writer(self) -> bool {
        self.id == 0
            && self.role != Role::Reader
            && self.epoch != 0
            && crate::cpu::affinity() == 0
            && self.generation != 0
            && GENERATION.load(Acquire) == self.generation
            && SEALED.load(Acquire)
            && GATE.closed(self.epoch, members())
            && match TYRNE_HANDOFF.load(Acquire) {
                0 => true,
                ABORTED => observed_stop(),
                _ => false,
            }
    }

    pub(super) fn map_path(
        self,
        space: &Space,
        va: VirtAddr,
        page: PhysFrame,
        permission: MappingFlags,
    ) -> Option<super::Walk> {
        if !self.matches(space)
            || !self.writer()
            || page != frame(PAGE.load(Acquire))
            || permission != flags()
        {
            return None;
        }
        match self.role {
            Role::Build if va == VA && installed(empty_root()) => Some(super::Walk::MapAllocating),
            Role::Map(target) if va == target => Some(super::Walk::MapExisting),
            _ => None,
        }
    }

    pub(super) fn expected_leaf(self, space: &Space, va: VirtAddr) -> Option<PhysFrame> {
        if !self.matches(space) || !self.writer() {
            return None;
        }
        let [first, second] = self.leaves?;
        match self.role {
            Role::Unmap | Role::Pair if va == VA => Some(first),
            Role::Pair if va == SECOND => Some(second),
            _ => None,
        }
    }

    fn admitted(self, space: &Space) -> bool {
        self.role == Role::Reader && self.matches(space) && GATE.holds(self.id, self.epoch)
    }

    pub(super) fn read(self, space: &Space) -> bool {
        self.admitted(space) && installed(space.root.as_usize())
    }

    pub(super) fn translated(self, leaf: PhysFrame) {
        if OP.load(Acquire) == COPY {
            require(leaf.as_usize() == PAGE.load(Acquire) && self.id == 1);
            let pass = LOOKUPS.load(Relaxed);
            require(pass < 2);
            LOOKUPS.store(pass + 1, Release);
            if pass == 1 {
                // The second pass has its PA. Close while the caller
                // still needs this allocation for the direct-map read.
                hold(&Local::admitted(), self.epoch);
            }
        }
    }

    pub(super) fn complete(self) {
        require(self.writer());
        let here = require_primary();
        let start = count();
        if members() == 1 {
            // SAFETY: One admitted CPU and closed aggregate. DSB also
            // orders the aligned store against the local TLB. No safe
            // Rust equivalent. Audit: UNSAFE-2026-0024 and UNSAFE-2026-0047.
            unsafe {
                asm!(
                    "dsb ish",
                    "tlbi vmalle1",
                    "dsb ish",
                    "isb",
                    options(nostack)
                );
            }
            note(0, 10);
        } else {
            // SAFETY: One EL1 regime, coherent inner-shareable table
            // walks. No lease survives the drain. Broadcast covers the
            // whole current VMID. A local TLBI would omit installed peers.
            // Audit: UNSAFE-2026-0024 and UNSAFE-2026-0047.
            unsafe {
                asm!(
                    "dsb ish",
                    "tlbi vmalle1is",
                    "dsb ish",
                    "isb",
                    options(nostack)
                );
            }
            note(0, 11);
        }
        let elapsed = count().wrapping_sub(start);
        round(&here, SYNC);
        for (i, ticks) in [(1, elapsed), (2, count().wrapping_sub(start))] {
            let word = &TYRNE_COST[i];
            word.store(word.load(Relaxed).wrapping_add(ticks), Release);
        }
    }
}

fn hold(here: &Local, epoch: u32) {
    PAUSED.store(epoch, Release);
    wait(here, || !GATE.admitting(epoch));
    require(GATE.next(here.id()) == Some(epoch));
}

fn enter(here: &Local, epoch: u32, space: &Space, op: u32) -> Option<Permit> {
    let id = here.id();
    if op == BEFORE {
        hold(here, epoch);
    }
    if !GATE.enter(id, epoch) {
        return None;
    }
    let permit = Permit {
        epoch,
        generation: space.generation,
        id,
        role: Role::Reader,
        leaves: None,
    };
    if id == 0 && space.generation == 3 {
        let old = RETIRED.get(&require_primary());
        let driver = Driver {
            permit: Some(permit),
        };
        require(old.root == space.root && !permit.admitted(old));
        require(driver.translate(old, VA) == Err(MmuError::ProtectedTable));
        note(0, 14);
    }
    require(permit.admitted(space));
    if op == AFTER {
        require(installed(empty_root()));
        hold(here, epoch);
    }
    if !installed(space.root.as_usize()) {
        switch_low(Some(space));
        note(id, 1);
    }
    require(permit.read(space));
    Some(permit)
}

fn probe(write: bool) -> u64 {
    let par: u64;
    // SAFETY: EL1, all masks, no competing PAR user. Query only the
    // admitted scratch VA in this regime and order PAR before reading.
    // A software walk cannot check the effective user permissions.
    // Audit: UNSAFE-2026-0048.
    unsafe {
        if write {
            asm!("at s1e0w, {va}", "isb", "mrs {par}, par_el1",va=in(reg) VA.0,par=out(reg) par,options(nostack));
        } else {
            asm!("at s1e0r, {va}", "isb", "mrs {par}, par_el1",va=in(reg) VA.0,par=out(reg) par,options(nostack));
        }
    }
    par
}

fn access(here: &Local, epoch: u32, op: u32) {
    let id = here.id();
    let single = usize::from(members() > 1);
    if !matches!(op, INSPECT | GAP) && id != single {
        return;
    }
    let space = Space {
        root: frame(ROOT.load(Acquire)),
        generation: GENERATION.load(Acquire),
    };
    let admitted = enter(here, epoch, &space, op);
    if op == BEFORE {
        require(admitted.is_none() && installed(empty_root()));
        note(id, 4);
        return;
    }
    let permit = admitted.unwrap_or_else(|| fail());
    let driver = Driver {
        permit: Some(permit),
    };
    let expected = DATA.load(Acquire);
    let leaf = frame(PAGE.load(Acquire));
    match op {
        LEAVE => {
            hold(here, epoch);
            switch_low(None);
            require(installed(empty_root()));
            note(id, 6);
        }
        COPY => {
            let mut bytes = [0u8; 8];
            // SAFETY: One live lease through both passes and the final
            // copy. Initialized ordinary USER data, no writer, stack
            // destination disjoint from the retained page. Pure numeric
            // checks cannot prove lifetime. Audit: UNSAFE-2026-0030.
            unsafe {
                copy_from_user(
                    &driver,
                    &space,
                    &UserAccessWindow::new(VA, PAGE_SIZE),
                    VA,
                    &mut bytes,
                )
            }
            .unwrap_or_else(|_| fail());
            require(LOOKUPS.load(Acquire) == 2 && u64::from_le_bytes(bytes) == expected);
            note(id, 3);
        }
        WRITE => {
            require(flags().contains(MappingFlags::WRITE));
            // SAFETY: Sole admitted data accessor for this operation,
            // aligned initialized writable scratch word. No Rust reference
            // to this leaf. Prime the real writable low translation.
            // The direct map cannot do so. Audit: UNSAFE-2026-0048.
            unsafe {
                asm!("str {value}, [{va}]",value=in(reg) expected,va=in(reg) VA.0,options(nostack));
            }
            note(id, 7);
        }
        GAP => {
            require(
                probe(false) & 0x7f == 15
                    && driver.translate(&space, VA) == Err(MmuError::NotMapped),
            );
            note(id, 8);
        }
        INSPECT | AFTER => {
            let value: u64;
            // SAFETY: The checked lease names the resident data leaf.
            // Only concurrent readers. Use the installed low translation
            // before software walks or AT. A high alias would mask stale
            // translations. Audit: UNSAFE-2026-0048.
            unsafe {
                asm!("ldr {value}, [{va}]",value=out(reg) value,va=in(reg) VA.0,options(nostack));
            }
            require(value == expected);
            let read = probe(false);
            let write = probe(true);
            require(read & (super::PAGE_OA_MASK_L3 | 1) == leaf.as_usize() as u64);
            if flags().contains(MappingFlags::WRITE) {
                require(write & (super::PAGE_OA_MASK_L3 | 1) == leaf.as_usize() as u64);
            } else {
                require(write & 0x7f == 31);
            }
            require(driver.translate(&space, VA) == Ok((leaf, flags())));
            require(Driver::new().translate(&space, VA) == Err(MmuError::ProtectedTable));
            note(id, if op == AFTER { 5 } else { 2 });
        }
        _ => fail(),
    }
}

fn participate(here: &Local, epoch: u32, op: u32) {
    let id = here.id();
    match op {
        DETACH | FINISH => {
            if !installed(empty_root()) {
                switch_low(None);
            }
            require(installed(empty_root()));
            note(id, 9);
        }
        SYNC => {}
        INSPECT | COPY | BEFORE | AFTER | LEAVE | WRITE | GAP => access(here, epoch, op),
        _ => fail(),
    }
    // SAFETY: Finish this owner's old accesses and synchronize the
    // context after acquiring the command. No portable fence drains
    // architecture-specific accesses or fetch. Audit: UNSAFE-2026-0047.
    unsafe {
        asm!("dsb ish", "isb", options(nostack));
    }
    TYRNE_MEMORY[id][0].store(epoch, Release);
    require(GATE.report(id, epoch));
}

fn round(here: &Local, op: u32) {
    let n = members();
    stop_check();
    require(here.id() == 0 && GATE.closed(GATE.epoch(), n));
    OP.store(op, Relaxed);
    let access = !matches!(op, DETACH | SYNC | FINISH);
    let epoch = GATE.issue(n, access).unwrap_or_else(|| fail());
    participate(here, epoch, op);
    if matches!(op, COPY | BEFORE | AFTER | LEAVE) {
        wait(here, || PAUSED.load(Acquire) == epoch);
        require(!GATE.complete(epoch, n));
        require(GATE.close(epoch));
    }
    wait(here, || GATE.complete(epoch, n));
    if GATE.admitting(epoch) {
        require(GATE.close(epoch));
    }
    require(GATE.closed(epoch, n));
    stop_check();
}

pub(crate) fn prepare() {
    STORE.init(Isolated::new().unwrap_or_else(|_| fail()));
}

#[inline(never)]
pub(crate) fn execute(here: &Local) {
    stop_check();
    require(SEALED.load(Acquire));
    let hz = CPU.get(here).frequency_hz();
    if here.id() == 0 {
        let start = count();
        round(here, DETACH);
        owner::exercise();
        round(here, FINISH);
        TYRNE_COST[0].store(count().wrapping_sub(start), Release);
        match rendezvous::release(&TYRNE_HANDOFF, budget(hz)) {
            RELEASED => {}
            ABORTED => observed_stop(),
            _ => fail(),
        }
    } else {
        loop {
            wait(here, || GATE.next(here.id()).is_some());
            let epoch = GATE.next(here.id()).unwrap_or_else(|| fail());
            let op = OP.load(Acquire);
            participate(here, epoch, op);
            if op == FINISH {
                break;
            }
        }
        wait(here, || TYRNE_HANDOFF.load(Acquire) == RELEASED);
    }
    stop_check();
    require(installed(empty_root()));
}
