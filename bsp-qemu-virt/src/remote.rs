//! ADR-0053. Only endpoint state and immutable routes share a transaction.
//! Each task, table, deferred sample and ready set stays with its owner.
use super::{
    check_stop, fail, increment, require, Access, AtomicU32, Bank, CapabilityTable, Console, Local,
    Owner, PinnedIpc, QemuVirtAddressSpace, QemuVirtMmu, Running, SyscallArgs, SyscallCaller,
    SyscallEffect, Transition, BANKS, CPU, EXITS, EXPECTED_EXIT, IDLE, SLOTS, TYRNE_OBS,
    TYRNE_SETUP, TYRNE_STOP,
};
use crate::{
    wake::{Signal, Version},
    GIC,
};
use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use tyrne_kernel::{
    cap::{CapHandle, CapObject, CapRights, Capability},
    sync::IrqLock,
    syscall::{
        dispatch::{dispatch_pinned, preflight_pinned},
        SyscallReturn,
    },
};

// SAFETY: Fixed, position-independent register-only programs occupy
// exactly 512 bytes each in retained read-only image storage. Assembly
// is needed to exercise actual SVC and the user register ABI. Neither
// symbol is executed in place. Audit: UNSAFE-2026-0046.
core::arch::global_asm!(include_str!("ipc_users.s"));

// SAFETY: The assembler pads each image to its declared size. No mutable
// access, relocations or runtime patching. Safe Rust cannot name linked
// A64 image symbols. Audit: UNSAFE-2026-0046.
unsafe extern "C" {
    static tyrne_ipc_client: [u8; 512];
    static tyrne_ipc_server: [u8; 512];
}

// SAFETY: Lifetime and extent established above. These shared slices
// remain within the image and are copied by the normal loader. No safe
// reference to a foreign static is available. Audit: UNSAFE-2026-0046.
pub(super) const CLIENT: &[u8] = unsafe { &tyrne_ipc_client };
// SAFETY: Same immutable linked extent as the client, in a disjoint
// symbol. No safe static accessor exists. Audit: UNSAFE-2026-0046.
pub(super) const SERVER: &[u8] = unsafe { &tyrne_ipc_server };

const CLIENT_SLOT: usize = 2;
pub(super) const fn server(n: usize) -> (usize, usize) {
    if n == 1 {
        (0, 1)
    } else {
        (1, 0)
    }
}

struct Domain {
    ipc: PinnedIpc,
    owners: [Owner; 2],
}

static DOMAIN: IrqLock<Option<Domain>> = IrqLock::new(None);
static VERSIONS: [Version; 2] = [const { Version::new() }; 2];
// SAFETY: The unique TYRNE_COMPLETE export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0045.
#[unsafe(no_mangle)]
static TYRNE_COMPLETE: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
// SAFETY: The unique TYRNE_REMOTE export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0045.
#[unsafe(no_mangle)]
static TYRNE_REMOTE: [[AtomicU32; 8]; 4] = [const { [const { AtomicU32::new(0) }; 8] }; 4];

// SAFETY: The unique TYRNE_BUSY export names stable atomic storage.
// Assembly or the stopped guest observer needs its exact unmangled
// address, unavailable through a Rust API. Audit: UNSAFE-2026-0045.
#[unsafe(no_mangle)]
static TYRNE_BUSY: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

pub(crate) fn delivered(here: &Local) -> u32 {
    TYRNE_REMOTE[here.id()][5].load(Relaxed)
}

pub(crate) fn record_delivery(here: &Local, before: u32, status: u64) {
    if delivered(here) != before && status & !0xf000_0000 == super::EL0T {
        let word = &TYRNE_BUSY[here.id()];
        word.store(word.load(Relaxed).wrapping_add(1), Release);
    }
}

fn mark(cpu: usize, field: usize) {
    let word = &TYRNE_REMOTE[cpu][field];
    word.store(word.load(Relaxed).wrapping_add(1), Release);
}

fn route(cpu: usize, slot: usize) -> Option<usize> {
    if (cpu, slot) == (0, CLIENT_SLOT) {
        Some(0)
    } else if (cpu, slot) == server(TYRNE_SETUP.load(Acquire) as usize) {
        Some(1)
    } else {
        None
    }
}

fn owns_ticket(table: &CapabilityTable, cap: CapHandle, owner: Owner) -> bool {
    table.lookup(cap).is_ok_and(|ticket| {
        ticket.object() == CapObject::Task(owner.task) && ticket.rights() == CapRights::TRANSFER
    })
}

pub(super) fn prepare(here: &Access, count: usize) {
    let (cpu, index) = server(count);
    let owners = [
        BANKS[0].binding(CLIENT_SLOT).root.owner,
        BANKS[cpu].binding(index).root.owner,
    ];
    require(owners[0].cpu == 0 && owners[1].cpu == cpu && owners[0].task != owners[1].task);
    let table = |cpu: usize, slot: usize| {
        BANKS[cpu].tables[slot]
            .get()
            .unwrap_or_else(|| fail())
            .try_borrow_mut()
            .unwrap_or_else(|_| fail())
    };
    let client = &mut *table(0, CLIENT_SLOT);
    let server = &mut *table(cpu, index);
    let mut ipc = PinnedIpc::default();
    let request = ipc
        .grant(client, server, owners[1])
        .unwrap_or_else(|| fail());
    let reply = ipc
        .grant(server, client, owners[0])
        .unwrap_or_else(|| fail());
    for (endpoint, pair, tx, rx) in [
        (0, request, &*client, &*server),
        (1, reply, &*server, &*client),
    ] {
        let cap = CapHandle::from_raw(endpoint, 0);
        require(pair == (cap, cap));
        let send = tx.lookup(cap).unwrap_or_else(|_| fail());
        let recv = rx.lookup(cap).unwrap_or_else(|_| fail());
        require(
            matches!(send.object(), CapObject::Endpoint(_))
                && send.object() == recv.object()
                && send.rights() == CapRights::SEND
                && recv.rights() == CapRights::RECV,
        );
    }
    let ticket = client
        .insert_root(Capability::new(
            CapRights::TRANSFER,
            CapObject::Task(owners[0].task),
        ))
        .unwrap_or_else(|_| fail());
    require(ticket == CapHandle::from_raw(2, 0));
    require(owns_ticket(client, ticket, owners[0]));
    DOMAIN
        .try_with(CPU.get(here), |storage| {
            require(storage.is_none());
            *storage = Some(Domain { ipc, owners });
        })
        .unwrap_or_else(|_| fail());
}

// Retry contention, never an operation. Only the winning callback can
// take the caller and it never waits, switches or sends an interrupt.
fn transaction<R>(here: &Local, f: impl FnOnce(&mut Domain) -> R) -> R {
    routed_transaction(here, |domain| (f(domain), None))
}

fn routed_transaction<R>(here: &Local, f: impl FnOnce(&mut Domain) -> (R, Option<Owner>)) -> R {
    let cpu = CPU.get(here);
    let mut within = super::super::budget(cpu.frequency_hz());
    let mut op = Some(f);
    while within() {
        check_stop();
        let commit = |storage: &mut Option<Domain>| {
            let domain = storage.as_mut().unwrap_or_else(|| fail());
            op.take().unwrap_or_else(|| fail())(domain)
        };
        if let Ok(result) = crate::wake::try_commit(&DOMAIN, cpu, commit, |target| {
            mark(here.id(), 1);
            if target.cpu != here.id() {
                GIC.get(here).send(here, target.cpu, Signal::Work);
            }
        }) {
            return result;
        }
        core::hint::spin_loop();
    }
    // A competing owner may have failed on our final Busy attempt.
    check_stop();
    fail()
}

pub(super) fn invoke(
    here: &Local,
    private: &mut PinnedIpc,
    owner: Owner,
    caller: SyscallCaller<'_, QemuVirtAddressSpace>,
    console: &dyn Console,
    args: SyscallArgs,
) -> SyscallEffect {
    let mmu = QemuVirtMmu::new();
    match preflight_pinned(&caller, args) {
        Err(error) => {
            mark(here.id(), 0);
            return SyscallEffect::Resume(SyscallReturn::error(error));
        }
        Ok(false) => return dispatch_pinned(private, owner, caller, console, &mmu, args).0,
        Ok(true) => {}
    }
    routed_transaction(here, |domain| {
        let (effect, target) = dispatch_pinned(&mut domain.ipc, owner, caller, console, &mmu, args);
        if let Some(receiver) = target {
            let r = domain
                .owners
                .iter()
                .position(|who| *who == receiver)
                .unwrap_or_else(|| fail());
            VERSIONS[r].publish().unwrap_or_else(|| fail());
        }
        (effect, target)
    })
}

pub(super) fn yielding(here: &Local, local: &Bank, state: &mut Running, slot: usize) -> Transition {
    let Some(r) = route(here.id(), slot) else {
        return Transition::Rotate;
    };
    let owner = local.binding(slot).root.owner;
    state.deferred[slot] = transaction(here, |domain| {
        require(domain.owners[r] == owner);
        domain.ipc.can_defer(owner).then(|| VERSIONS[r].sample())
    });
    if state.deferred[slot].is_some() {
        mark(here.id(), 2);
        Transition::Block
    } else {
        Transition::Rotate
    }
}

pub(super) fn poll(here: &Local, state: &mut Running, tick: bool) {
    for slot in 0..SLOTS {
        if state.deferred[slot].is_none() {
            continue;
        }
        let r = route(here.id(), slot).unwrap_or_else(|| fail());
        if VERSIONS[r].take(&mut state.deferred[slot], tick) {
            require(state.ready.wake(slot));
            mark(here.id(), 3);
        }
    }
}

// Retirement never depends on the fixture outcome. The return value
// qualifies only the observer's later workload-completion report.
pub(super) fn retire(here: &Local, local: &Bank, slot: usize) -> bool {
    let Some(r) = route(here.id(), slot) else {
        return true;
    };
    let owner = local.binding(slot).root.owner;
    let table = local.tables[slot]
        .get()
        .unwrap_or_else(|| fail())
        .try_borrow()
        .unwrap_or_else(|_| fail());
    let (sends, drained) = transaction(here, |domain| {
        require(domain.owners[r] == owner);
        let drained = domain.ipc.retire(owner);
        (VERSIONS[r].sample(), drained)
    });
    mark(here.id(), 4);
    drained
        && sends == 2
        && if r == 0 {
            // The first send vacates client slot 2 and advances generation
            // zero. The reply moves the ticket back into that slot at one.
            owns_ticket(&table, CapHandle::from_raw(2, 1), owner)
        } else {
            table.lookup(CapHandle::from_raw(2, 0)).is_err()
        }
}

pub(super) fn start(here: &Local) {
    let n = TYRNE_SETUP.load(Acquire) as usize;
    if here.id() != 0 {
        GIC.get(here).send(here, 0, Signal::Probe);
    } else {
        for target in 1..n {
            GIC.get(here).send(here, target, Signal::Probe);
        }
    }
}

pub(crate) fn signal(here: &Local, id: u32, source: usize) {
    let n = TYRNE_SETUP.load(Acquire) as usize;
    match Signal::receive(id, source, here.id(), n) {
        Some(Signal::Work) => mark(here.id(), 5),
        Some(Signal::Probe) => mark(here.id(), 6),
        Some(Signal::Stop) => {
            mark(here.id(), 7);
            check_stop();
            fail();
        }
        None => fail(),
    }
}

pub(super) fn idle(here: &Local) {
    let id = here.id();
    let n = TYRNE_SETUP.load(Acquire) as usize;
    let row = &TYRNE_OBS[id];
    if row[IDLE].load(Relaxed) == 0 {
        increment(here, IDLE);
    }
    let expected = if id == 0 { 3 } else { 1 };
    if row[EXITS].load(Relaxed) != expected {
        return;
    }
    if row[EXPECTED_EXIT].load(Relaxed) == expected {
        TYRNE_COMPLETE[id].store(1, Release);
    }
    // First let every peer retire, including a sender observing a sealed
    // endpoint. Only the controller rejects an incomplete workload.
    if id == 0
        && TYRNE_OBS[1..n]
            .iter()
            .all(|peer| peer[EXITS].load(Acquire) == 1)
    {
        require(
            row[EXPECTED_EXIT].load(Relaxed) == expected
                && TYRNE_OBS[1..n]
                    .iter()
                    .all(|peer| peer[EXPECTED_EXIT].load(Acquire) == 1),
        );
    }
    if id == 0 && TYRNE_COMPLETE[..n].iter().all(|v| v.load(Acquire) == 1) {
        check_stop();
        TYRNE_STOP.store(1, Release);
        // SAFETY: All permanently retired. One immutable admission set.
        // The terminal branch must never return or wait on itself. No
        // Rust call can guarantee that tail. Audit: UNSAFE-2026-0045.
        unsafe { core::arch::asm!("b tyrne_notify_stop", options(nostack, noreturn)) }
    }
}
