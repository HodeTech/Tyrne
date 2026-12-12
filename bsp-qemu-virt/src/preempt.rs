//! ADR-0052. Owner-local exception returns, with frozen boot identities.
use super::{
    arm, asm, bank, check_high, fail, guard, release, require, slot, started, startup, Acquire,
    AtomicU32, Frame, Local, Relaxed, Release, CPU, EL0T, EL1H, TYRNE_FAILED, TYRNE_SETUP,
};
use crate::{
    mmu::{self, QemuVirtAddressSpace, QemuVirtMmu},
    primary::{require_primary, Access},
};
use core::cell::{OnceCell, RefCell};
use tyrne_hal::{Console, MappingFlags, Mmu, PhysFrame, VirtAddr, PAGE_SIZE};
use tyrne_kernel::{
    cap::{CapObject, CapRights, CapabilityTable},
    ipc::pinned::{Owner, PinnedIpc},
    mm::{get_address_space, AddressSpaceHandle},
    obj::{
        task_loader::{load_image, task_create_from_image},
        LoadedImage,
    },
    sched::pinned::{RoundRobin, Transition},
    syscall::{FailClosedTable, SyscallArgs, SyscallCaller, SyscallEffect, UserAccessWindow},
};

#[cfg(feature = "remote-ipc")]
#[path = "remote.rs"]
mod remote;
#[cfg(feature = "remote-ipc")]
pub(super) use remote::{delivered, record_delivery, signal};
#[cfg(feature = "remote-ipc")]
pub(crate) const MIXED: &[u8] = remote::CLIENT;

const SLOTS: usize = 3;
const LIMIT: u64 = 1 << 26;

// A64 little endian. Users never read a timer, interrupt controller or
// kernel flag. Both pulse programs have precisely one SVC, task_exit.
const PULSE: &[u8] = &[
    0x00, 0x04, 0x00, 0x91, // add x0,x0,#1
    0xe0, 0xff, 0xd7, 0x36, // tbz x0,#26,.-4
    0x01, 0x00, 0x00, 0xd4, // svc #0, X8 initialized to 4
    0x00, 0x00, 0x20, 0xd4, // brk #0 on unexpected return
];

// A third task yields once, checks the result after suspension, requests
// the reserved number zero and verifies BadSyscallNumber before exiting.
#[cfg(not(feature = "remote-ipc"))]
pub(crate) const MIXED: &[u8] = &[
    0x68, 0x00, 0x80, 0xd2, 0x01, 0x00, 0x00, 0xd4, // mov x8,#3 / svc
    0x00, 0x01, 0x00, 0xb5, // cbnz x0,brk
    0x08, 0x00, 0x80, 0xd2, 0x01, 0x00, 0x00, 0xd4, // mov x8,#0 / svc
    0x1f, 0x04, 0x00, 0xf1, 0x81, 0x00, 0x00, 0x54, // cmp x0,#1 / b.ne brk
    0x00, 0x00, 0x80, 0xd2, 0x88, 0x00, 0x80, 0xd2, // mov x0,#0 / mov x8,#4
    0x01, 0x00, 0x00, 0xd4, 0x00, 0x00, 0x20, 0xd4, // svc / brk
];

/// This wrapper never exposes a root for another affinity.
pub(crate) struct RunRoot {
    owner: Owner,
    handle: AddressSpaceHandle,
    space: QemuVirtAddressSpace,
}

impl RunRoot {
    pub(crate) fn for_owner(&self, here: &Local) -> &QemuVirtAddressSpace {
        require(self.owner.cpu == here.id());
        &self.space
    }
}

struct Binding {
    root: RunRoot,
    actor: bool,
    index: usize,
    entry: VirtAddr,
    top: VirtAddr,
    stack: PhysFrame,
    code: PhysFrame,
    window: Option<UserAccessWindow>,
}

impl Binding {
    fn initial(&self) -> Frame {
        let cpu = self.root.owner.cpu;
        let tag = 0x2000 | ((cpu as u64) << 10) | ((self.index as u64) << 8);
        let mut frame = Frame::sentinels(cpu, tag, self.entry.0, self.top.0 as u64, true);
        frame.x[0] = if self.actor { 0x55 } else { 0 };
        frame.x[8] = 4;
        frame.fpcr = (self.index as u64).wrapping_add(1) << 22;
        frame.fpsr = 1 << self.index;
        frame
    }

    // The fixed register-only guests never adjust SP. A general user
    // stack would require a different return contract.
    fn validate(&self, frame: &Frame) {
        require(
            frame.bank == bank(self.root.owner.cpu)
                && frame.zero == 0
                && frame.status & !0xf000_0000 == EL0T
                && frame.sp == self.top.0 as u64
                && frame.pc.is_multiple_of(4)
                && frame.pc >= self.entry.0 as u64
                && frame.pc < self.entry.0.wrapping_add(PAGE_SIZE) as u64,
        );
        let mut expected = self.initial();
        expected.pc = frame.pc;
        if self.actor {
            // The program changes only argument/result words, X8 and NZCV.
            expected.x[..9].copy_from_slice(&frame.x[..9]);
            expected.status = frame.status;
        } else {
            require(frame.x[0] <= LIMIT);
            expected.x[0] = frame.x[0];
        }
        require(*frame == expected);
    }
}

struct Running {
    ready: RoundRobin<SLOTS>,
    #[cfg(feature = "remote-ipc")]
    deferred: [Option<u64>; SLOTS],
    saved: [Frame; SLOTS],
    active: Option<(Owner, AddressSpaceHandle, usize)>,
}

struct Bank {
    bindings: [OnceCell<Binding>; SLOTS],
    tables: [OnceCell<RefCell<CapabilityTable>>; SLOTS],
    fallback: OnceCell<RefCell<FailClosedTable>>,
    state: OnceCell<RefCell<Running>>,
    ipc: OnceCell<RefCell<PinnedIpc>>,
}

// SAFETY: Boot is the only writer before C1. No reference from the
// initializer survives the setup release. After its acquire, only the
// admitted, pinned affinity accesses its own bank under DAIF masks.
// RefCell checks each transaction. A shared lock would allow foreign
// access and could survive a switch. Audit: UNSAFE-2026-0043.
unsafe impl Sync for Bank {}

static BANKS: [Bank; 4] = [const {
    Bank {
        bindings: [const { OnceCell::new() }; SLOTS],
        tables: [const { OnceCell::new() }; SLOTS],
        fallback: OnceCell::new(),
        state: OnceCell::new(),
        ipc: OnceCell::new(),
    }
}; 4];

impl Bank {
    fn local(here: &Local) -> &Self {
        require(started());
        &BANKS[here.id()]
    }

    fn binding(&self, i: usize) -> &Binding {
        self.bindings
            .get(i)
            .and_then(OnceCell::get)
            .unwrap_or_else(|| fail())
    }

    // Task and AS generations are frozen at publication. No allocator
    // can recycle their slots while a bank or retained binding exists.
    fn identity(&self, i: usize) -> (Owner, AddressSpaceHandle, usize) {
        let b = self.binding(i);
        (
            b.root.owner,
            b.root.handle,
            // A missing value does not invalidate the retained slot.
            core::ptr::from_ref(&self.tables[i]) as usize,
        )
    }

    fn state(&self) -> core::cell::RefMut<'_, Running> {
        self.state
            .get()
            .unwrap_or_else(|| fail())
            .try_borrow_mut()
            .unwrap_or_else(|_| fail())
    }

    fn current(&self, here: &Local, state: &Running) -> usize {
        let i = state.ready.current().unwrap_or_else(|| fail());
        let b = self.binding(i);
        if let Some(window) = b.window {
            require(window == UserAccessWindow::new(b.entry, b.top.0.wrapping_sub(b.entry.0)));
        }
        require(
            b.index == i
                && state.active == Some(self.identity(i))
                && mmu::installed(b.root.for_owner(here).root().as_usize()),
        );
        i
    }
}

// Only the primary constructs bank contents. A capability table is a
// distinct static slot. The primary never sends a raw pointer to a peer.
fn register(here: &Access, cpu: usize, index: usize, image: &LoadedImage, actor: bool) {
    let mut management = crate::BOOTSTRAP_AS_TABLE.borrow_mut(here);
    let CapObject::AddressSpace(handle) = management
        .lookup(image.as_cap)
        .unwrap_or_else(|_| fail())
        .object()
    else {
        fail()
    };
    let task_cap = task_create_from_image(
        image,
        &mut management,
        &mut crate::TASK_ARENA.borrow_mut(here),
        u32::try_from(cpu.wrapping_mul(SLOTS).wrapping_add(index)).unwrap_or_else(|_| fail()),
        CapRights::empty(),
    )
    .unwrap_or_else(|_| fail());
    let CapObject::Task(task) = management
        .lookup(task_cap)
        .unwrap_or_else(|_| fail())
        .object()
    else {
        fail()
    };
    drop(management);
    crate::preflight_user(here, task, handle);
    let arena = crate::AS_ARENA.borrow(here);
    let space = *get_address_space(&arena, handle)
        .unwrap_or_else(|| fail())
        .inner();
    let mmu = crate::MMU.get(here);
    let entry = image.entry_va;
    let top = image.stack_top_va;
    let (code, rx) = mmu.translate(&space, entry).unwrap_or_else(|_| fail());
    let (stack, rw) = mmu
        .translate(
            &space,
            VirtAddr(top.0.checked_sub(PAGE_SIZE).unwrap_or_else(|| fail())),
        )
        .unwrap_or_else(|_| fail());
    require(
        code != stack
            && rx == MappingFlags::USER | MappingFlags::EXECUTE
            && rw == MappingFlags::USER | MappingFlags::WRITE
            && entry.0 == crate::USERSPACE_IMAGE_BASE_VA
            && top.0 == entry.0.wrapping_add(2 * PAGE_SIZE),
    );
    for other in BANKS
        .iter()
        .flat_map(|v| &v.bindings)
        .filter_map(OnceCell::get)
    {
        require(
            other.root.owner.task != task
                && other.root.handle != handle
                && other.root.space.root() != space.root()
                && ![other.code, other.stack]
                    .iter()
                    .any(|&p| p == stack || p == code),
        );
    }
    let local = &BANKS[cpu];
    require(
        local.tables[index]
            .set(RefCell::new(CapabilityTable::new()))
            .is_ok(),
    );
    let binding = Binding {
        root: RunRoot {
            owner: Owner { task, cpu },
            handle,
            space,
        },
        actor,
        index,
        entry,
        top,
        stack,
        code,
        window: Some(UserAccessWindow::new(entry, top.0.wrapping_sub(entry.0))),
    };
    require(local.bindings[index].set(binding).is_ok());
}

#[inline(never)]
fn populate(here: &Access, cpu: usize, mixed: &LoadedImage, cpus: usize) {
    require(cpu < cpus);
    let local = &BANKS[cpu];
    let count = if cpu == 0 { 3 } else { 1 };
    for index in 0..count {
        if index == 2 {
            register(here, cpu, index, mixed, true);
            continue;
        }
        #[cfg(feature = "remote-ipc")]
        let (program, actor) = if (cpu, index) == remote::server(cpus) {
            (remote::SERVER, true)
        } else {
            (PULSE, false)
        };
        #[cfg(not(feature = "remote-ipc"))]
        let (program, actor) = (PULSE, false);
        let mut table = crate::BOOTSTRAP_AS_TABLE.borrow_mut(here);
        let mut arena = crate::AS_ARENA.borrow_mut(here);
        let image = crate::PMM
            .get(here)
            .try_with(CPU.get(here), |pmm| {
                load_image(
                    program,
                    pmm,
                    crate::MMU.get(here),
                    &mut table,
                    &mut arena,
                    *crate::BOOTSTRAP_AS_CAP.get(here),
                    CapRights::empty(),
                    VirtAddr(crate::USERSPACE_IMAGE_BASE_VA),
                    crate::USERSPACE_STACK_PAGES,
                )
            })
            .unwrap_or_else(|_| fail())
            .unwrap_or_else(|_| fail());
        drop(arena);
        drop(table);
        register(here, cpu, index, &image, actor);
    }
    let state = Running {
        ready: RoundRobin::new(count).unwrap_or_else(|| fail()),
        active: None,
        #[cfg(feature = "remote-ipc")]
        deferred: [None; SLOTS],
        saved: core::array::from_fn(|i| {
            if i < count {
                local.binding(i).initial()
            } else {
                Frame::EMPTY
            }
        }),
    };
    require(local.state.set(RefCell::new(state)).is_ok());
    require(
        local
            .fallback
            .set(RefCell::new(FailClosedTable::default()))
            .is_ok(),
    );
    require(local.ipc.set(RefCell::new(PinnedIpc::default())).is_ok());
}

pub(crate) fn boot(count: u32, target: u32, mixed: &LoadedImage) {
    let here = require_primary();
    require(!started() && (1..=4).contains(&count));
    for cpu in 0..count as usize {
        populate(&here, cpu, mixed, count as usize);
    }
    #[cfg(feature = "remote-ipc")]
    remote::prepare(&here, count as usize);
    // C1 records a distinct, empty bootstrap scheduler on each core.
    crate::SCHED.init(&here, RefCell::new(tyrne_kernel::sched::Scheduler::new()));
    #[cfg(feature = "memory-check")]
    mmu::shared::prepare();
    mmu::seal();
    startup::launch(
        count,
        CPU.get(&here).frequency_hz(),
        target,
        crate::CONSOLE.get(&here),
    );
    release(count)
}

// One owner per row. Only immutable boot data, observation words,
// failure, stop and terminal reports cross CPUs. QMP reads the rows.
const TICKS: usize = 0;
const FIRST: usize = 1;
const SECOND: usize = 2;
const ROTATIONS: usize = 3;
const YIELDS: usize = 4;
const RESUMES: usize = 5;
const EXITS: usize = 6;
const IDLE: usize = 7;
const WAKE: usize = 8;
const OVERLAP: usize = 9;
const FIRST_DONE: usize = 10;
const SECOND_DONE: usize = 11;
const ALTERNATING: usize = 12;
const FIRST_ADVANCES: usize = 13;
const SECOND_ADVANCES: usize = 14;
const EXPECTED_EXIT: usize = 15;
const WIDTH: usize = 16;
// SAFETY: The unique TYRNE_OBS export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0043.
#[unsafe(no_mangle)]
static TYRNE_OBS: [[AtomicU32; WIDTH]; 4] = [const { [const { AtomicU32::new(0) }; WIDTH] }; 4];
// SAFETY: The unique TYRNE_STOPPED export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0043.
#[unsafe(no_mangle)]
static TYRNE_STOPPED: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
// SAFETY: The unique TYRNE_STOP export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0043.
#[unsafe(no_mangle)]
static TYRNE_STOP: AtomicU32 = AtomicU32::new(0);

fn increment(here: &Local, field: usize) {
    let word = &TYRNE_OBS[here.id()][field];
    word.store(word.load(Relaxed).wrapping_add(1), Release);
}

pub(super) fn check_stop() {
    if TYRNE_FAILED.load(Acquire) != 0 || TYRNE_STOP.load(Acquire) != 0 {
        // SAFETY: The owner has completed or abandoned only local work.
        // No application access follows the terminal release. A Rust
        // return could resume the failed workload. Audit: UNSAFE-2026-0044.
        unsafe { asm!("b tyrne_run_stop", options(noreturn, nostack)) }
    }
}

// SAFETY: The idle label is linked into the high run vector section.
// Only its address is used for the masked return. Audit: UNSAFE-2026-0044.
unsafe extern "C" {
    static tyrne_run_idle: u8;
    static tyrne_idle_delivery: u8;
}

fn select(here: &Local, local: &Bank, state: &mut Running, frame: &mut Frame) {
    check_stop();
    #[cfg(feature = "remote-ipc")]
    remote::poll(here, state, false);
    if let Some(i) = state.ready.select() {
        let b = local.binding(i);
        require(b.index == i);
        state.active = Some(local.identity(i));
        mmu::activate_run(here, Some(&b.root));
        require(local.current(here, state) == i);
        b.validate(&state.saved[i]);
        *frame = state.saved[i];
    } else {
        state.active = None;
        mmu::activate_run(here, None);
        *frame = Frame {
            pc: core::ptr::addr_of!(tyrne_run_idle) as u64,
            status: 0x3c5,
            bank: bank(here.id()),
            ..Frame::EMPTY
        };
    }
    check_stop();
}

pub(super) fn initial(here: &Local) -> Frame {
    #[cfg(feature = "remote-ipc")]
    remote::start(here);
    let local = Bank::local(here);
    let mut frame = Frame::EMPTY;
    select(here, local, &mut local.state(), &mut frame);
    frame
}

pub(super) fn interrupt(here: &Local, frame: &mut Frame, timer: bool) {
    let id = here.id();
    if timer {
        increment(here, TICKS);
    }
    if frame.status & 15 == 5 {
        require(
            frame.status & !0xf000_0000 == EL1H
                && mmu::idle_installed()
                && frame.bank == bank(id)
                && frame.zero == 0,
        );
        let delivery = core::ptr::addr_of!(tyrne_idle_delivery) as u64;
        require(frame.pc == delivery || frame.pc == delivery.wrapping_add(4));
        if timer {
            increment(here, WAKE);
            #[cfg(feature = "remote-ipc")]
            remote::poll(here, &mut Bank::local(here).state(), true);
        } else {
            check_stop();
        }
    } else {
        check_stop();
        let local = Bank::local(here);
        let state = &mut *local.state();
        let i = local.current(here, state);
        let b = local.binding(i);
        b.validate(frame);
        if !timer {
            guard(here);
            check_stop();
            return;
        }
        #[cfg(feature = "remote-ipc")]
        remote::poll(here, state, true);
        if !b.actor {
            let word = &TYRNE_OBS[id][if i == 0 { FIRST } else { SECOND }];
            let previous = word.load(Relaxed);
            let progress = u32::try_from(frame.x[0]).unwrap_or_else(|_| fail());
            require(progress >= previous);
            word.store(progress, Release);
            if progress > previous {
                increment(
                    here,
                    if i == 0 {
                        FIRST_ADVANCES
                    } else {
                        SECOND_ADVANCES
                    },
                );
            }
            let row = &TYRNE_OBS[id];
            if id == 0
                && (!cfg!(feature = "remote-ipc") || TYRNE_SETUP.load(Acquire) > 1)
                && row[FIRST_DONE].load(Relaxed) == 0
                && row[SECOND_DONE].load(Relaxed) == 0
            {
                require(row[ALTERNATING].load(Relaxed) as usize % 2 == i);
                increment(here, ALTERNATING);
            }
            let other = usize::from(id == 0);
            if TYRNE_SETUP.load(Acquire) > 1
                && progress > previous
                && TYRNE_OBS[other][FIRST].load(Acquire) > 0
                && TYRNE_OBS[other][FIRST_DONE].load(Acquire) == 0
            {
                increment(here, OVERLAP);
            }
        }
        state.saved[i] = *frame;
        require(state.ready.finish(i, Transition::Rotate));
        select(here, local, state, frame);
        if state.ready.current() != Some(i) {
            increment(here, ROTATIONS);
        }
    }
    guard(here);
    if timer {
        arm(CPU.get(here).frequency_hz());
    }
}

struct Silent;
impl Console for Silent {
    fn write_bytes(&self, _: &[u8]) {}
}

fn syscall(here: &Local, local: &Bank, i: usize, frame: &Frame) -> SyscallEffect {
    // Only CPU 0 has a console backend. Reject before touching caller
    // state so a future grant cannot turn a discarded write into success.
    use tyrne_kernel::syscall::{SyscallError, SyscallNumber, SyscallReturn};
    if here.id() != 0 && frame.x[8] == SyscallNumber::ConsoleWrite.as_u64() {
        return SyscallEffect::Resume(SyscallReturn::error(SyscallError::BadSyscallNumber));
    }
    let b = local.binding(i);
    let mut table;
    let mut ipc = local
        .ipc
        .get()
        .unwrap_or_else(|| fail())
        .try_borrow_mut()
        .unwrap_or_else(|_| fail());
    let mut fallback;
    let caller = if let (Some(slot), Some(window)) = (local.tables[i].get(), b.window) {
        table = slot.try_borrow_mut().unwrap_or_else(|_| fail());
        // SAFETY: The exact task and root are verified against frozen
        // generations. The loader allocated distinct retained user pages.
        // Both exclusive guards last through dispatch under all masks.
        // Safe Rust cannot establish physical ownership. Audit: UNSAFE-2026-0030.
        unsafe { SyscallCaller::bound(&mut table, window, &b.root.space) }
    } else {
        fallback = local
            .fallback
            .get()
            .unwrap_or_else(|| fail())
            .try_borrow_mut()
            .unwrap_or_else(|_| fail());
        SyscallCaller::fail_closed(&mut fallback, &b.root.space)
    };
    let console: &dyn Console = if here.id() == 0 {
        crate::CONSOLE.get(&require_primary())
    } else {
        &Silent
    };
    let args = SyscallArgs {
        number: frame.x[8],
        args: core::array::from_fn(|j| frame.x[j]),
    };
    #[cfg(feature = "remote-ipc")]
    {
        remote::invoke(here, &mut ipc, b.root.owner, caller, console, args)
    }
    #[cfg(not(feature = "remote-ipc"))]
    {
        let (effect, notify) = tyrne_kernel::syscall::dispatch::dispatch_pinned(
            &mut ipc,
            b.root.owner,
            caller,
            console,
            &QemuVirtMmu::new(),
            args,
        );
        require(notify.is_none());
        if matches!(effect, SyscallEffect::Terminate(_)) {
            ipc.retire(b.root.owner);
        }
        effect
    }
}

/// # Safety
///
/// Only the masked lower-AArch64 run vector supplies this complete frame.
/// No nested entry or other owner may access the live stack.
// SAFETY: Only the lower-EL trampoline owns this complete masked frame.
// It ends the Rust borrow before restoring registers. No safe ABI can
// establish this exception-stack lifetime.
// Audit: UNSAFE-2026-0044.
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_svc_entry(raw: *mut Frame) {
    let here = Local::admitted();
    check_stop();
    let esr: u64;
    // SAFETY: Synchronous EL1 owns the syndrome until the next exception.
    // A safe read is unavailable. Audit: UNSAFE-2026-0044.
    unsafe { asm!("mrs {},esr_el1",out(reg) esr,options(nostack)) };
    if esr >> 26 != 0x15 || esr & 0xffff != 0 {
        // SAFETY: The masked synchronous vector cannot resume a fault.
        // A direct branch records the class without another prologue or
        // revealing the syndrome. Audit: UNSAFE-2026-0044.
        unsafe { asm!("b tyrne_run_fault", options(noreturn, nostack)) }
    }
    require(raw == slot(&here));
    check_high();
    guard(&here);
    // SAFETY: Complete initialization and exact local slot checked above.
    // The reference ends before assembly resumes. Safe Rust cannot produce
    // a hardware exception frame. Audit: UNSAFE-2026-0044.
    let frame = unsafe { &mut *raw };
    let local = Bank::local(&here);
    let state = &mut *local.state();
    let i = local.current(&here, state);
    local.binding(i).validate(frame);
    let effect = syscall(&here, local, i, frame);
    require(local.current(&here, state) == i);
    match effect {
        SyscallEffect::Resume(result) => {
            frame.x[0] = result.status;
            frame.x[1..8].copy_from_slice(&result.payload);
            increment(&here, RESUMES);
        }
        SyscallEffect::Reschedule => {
            frame.x[0] = tyrne_kernel::syscall::OK_STATUS;
            state.saved[i] = *frame;
            #[cfg(feature = "remote-ipc")]
            let transition = remote::yielding(&here, local, state, i);
            #[cfg(not(feature = "remote-ipc"))]
            let transition = Transition::Rotate;
            require(state.ready.finish(i, transition));
            increment(&here, YIELDS);
            select(&here, local, state, frame);
        }
        SyscallEffect::Terminate(code) => {
            // Observe the fixture separately. Every exit word retires
            // its caller under the same ABI.
            #[cfg(feature = "remote-ipc")]
            let completed = remote::retire(&here, local, i);
            #[cfg(not(feature = "remote-ipc"))]
            let completed = true;
            let actor_exit = if cfg!(feature = "remote-ipc") {
                0xc4
            } else {
                0
            };
            let expected = if local.binding(i).actor {
                actor_exit
            } else {
                LIMIT
            };
            if completed && code == expected {
                increment(&here, EXPECTED_EXIT);
            }
            if !local.binding(i).actor {
                increment(&here, if i == 0 { FIRST_DONE } else { SECOND_DONE });
            }
            require(state.ready.finish(i, Transition::Exit));
            increment(&here, EXITS);
            select(&here, local, state, frame);
        }
    }
    guard(&here);
    check_stop();
}

/// # Safety
///
/// The idle vector calls this with IRQs masked on the admitted owner's
/// run stack, with no live frame borrow. Only assembly can establish
/// the stack handoff and consume the returned frame. Audit: UNSAFE-2026-0044.
// SAFETY: The unique masked idle tail has ended its previous borrow and
// owns the run stack until restore. Rust cannot transfer a reference
// across that assembly frame replacement. Audit: UNSAFE-2026-0044.
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_idle_check() -> *mut Frame {
    let here = Local::admitted();
    check_stop();
    guard(&here);
    require(mmu::idle_installed());
    {
        let local = Bank::local(&here);
        let mut state = local.state();
        require(state.active.is_none());
        #[cfg(feature = "remote-ipc")]
        remote::poll(&here, &mut state, false);
        if state.ready.select().is_some() {
            let raw = slot(&here);
            // SAFETY: The idle trampoline reserves the full aligned slot
            // above its masked call. It retains initialized storage from
            // the previous return and is exclusive until ERET. Rust
            // cannot produce the hardware slot. Audit: UNSAFE-2026-0044.
            unsafe {
                raw.write(Frame::EMPTY);
                select(&here, local, &mut state, &mut *raw);
            }
            return raw;
        }
    }
    check_stop();
    #[cfg(feature = "remote-ipc")]
    remote::idle(&here);
    #[cfg(not(feature = "remote-ipc"))]
    terminal_idle(&here);
    core::ptr::null_mut()
}

#[cfg(not(feature = "remote-ipc"))]
fn terminal_idle(here: &Local) {
    let n = TYRNE_SETUP.load(Acquire) as usize;
    TYRNE_OBS[here.id()][IDLE].store(1, Release);
    if here.id() == 0
        && TYRNE_OBS[..n]
            .iter()
            .all(|row| row[IDLE].load(Acquire) == 1)
    {
        // Deliberately publish after the final masked check. The next
        // local tick must still wake CPU 0 and every sleeping peer.
        TYRNE_STOP.store(1, Release);
    }
}
