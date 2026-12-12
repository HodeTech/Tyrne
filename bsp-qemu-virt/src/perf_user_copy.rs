//! Measure successful reads from the EL0 benchmark's live QEMU mappings.

use core::fmt::Write;
use core::hint::black_box;

use tyrne_hal::{Console, FmtWriter, Timer, VirtAddr, PAGE_SIZE};
use tyrne_kernel::cap::{CapObject, CapRights, Capability, CapabilityTable};
use tyrne_kernel::ipc::IpcQueues;
use tyrne_kernel::mm::AddressSpace;
use tyrne_kernel::obj::endpoint::EndpointArena;
use tyrne_kernel::obj::LoadedImage;
use tyrne_kernel::syscall::{
    copy_from_user, dispatch, encode_cap_handle, SyscallArgs, SyscallCaller, SyscallContext,
    SyscallEffect, SyscallError, SyscallNumber, UserAccessWindow, OK_STATUS,
};

use crate::cpu::QemuVirtCpu;
use crate::mmu::{QemuVirtAddressSpace, QemuVirtMmu};

const WARM_UP: u32 = 128;
const SAMPLES: u64 = 2_048;
const WINDOW_LEN: usize = 2 * PAGE_SIZE;

// The same production dispatcher submits its copied slices to this sink.
// The sink absorbs them without measuring PL011 or host serial throughput.
struct MeasurementSink;

impl Console for MeasurementSink {
    fn write_bytes(&self, bytes: &[u8]) {
        let _ = black_box(bytes);
    }
}

fn measure<T>(cpu: &QemuVirtCpu, mut operation: impl FnMut() -> T) -> u64 {
    for _ in 0..WARM_UP {
        let _ = black_box(operation());
    }
    let start = cpu.now_ns();
    for _ in 0..SAMPLES {
        let _ = black_box(operation());
    }
    cpu.now_ns().saturating_sub(start) / SAMPLES
}

// Keep the full checked operation inside the sample, with the same call
// boundary in both binaries. Whole-program optimization can otherwise
// specialize the inlined warmup and timed loops differently.
/// Measure one ordinary, fully checked copy.
///
/// # Safety
///
/// The caller upholds the live backing and disjointness contract of
/// `copy_from_user` for this destination and the supplied address space.
// SAFETY: this wrapper keeps the normal copy checks and inherits its backing
// proof from the trusted startup workload. Audit: UNSAFE-2026-0030.
#[inline(never)]
unsafe fn measured_copy(
    mmu: QemuVirtMmu,
    space: QemuVirtAddressSpace,
    window: &UserAccessWindow,
    start: VirtAddr,
    buffer: &mut [u8],
) -> Result<(), SyscallError> {
    // SAFETY: all pointer and backing requirements are carried by this
    // wrapper's caller. The full checks still execute. Audit: UNSAFE-2026-0030.
    let result = unsafe { copy_from_user(&mmu, &space, window, start, buffer) };
    let _ = black_box(buffer);
    result
}

/// Time the checked copy and accepted console paths separately.
///
/// # Safety
///
/// `space` must own the image and stack named by `loaded`, with
/// initialized ordinary USER backing in PMM frames. Its two adjacent pages
/// remain readable, disjoint from live kernel buffers and stable until
/// the measurement ends. Run before the first task starts.
// SAFETY: the caller resolves the freshly loaded image's own address space
// while dispatch is quiescent. Numeric VAs alone cannot supply that proof.
// Audit: UNSAFE-2026-0030.
#[allow(
    clippy::expect_used,
    reason = "one-shot diagnostic setup requires a full accepted copy and a fresh console slot"
)]
pub(super) unsafe fn run(
    cpu: &QemuVirtCpu,
    console: &dyn Console,
    mmu: QemuVirtMmu,
    space: &AddressSpace<QemuVirtMmu>,
    loaded: &LoadedImage,
) {
    let mmu = &mmu;
    let space = space.inner();
    let mut table = CapabilityTable::new();
    let cap = table
        .insert_root(Capability::new(
            CapRights::CONSOLE_WRITE,
            CapObject::DebugConsole,
        ))
        .expect("perf user copy: fresh table has a console slot");
    assert_eq!(
        loaded.entry_va.checked_add(WINDOW_LEN),
        Some(loaded.stack_top_va),
        "perf user copy: expected adjacent image and stack pages",
    );
    let window = UserAccessWindow::new(loaded.entry_va, WINDOW_LEN);
    let mut endpoints = EndpointArena::default();
    let mut queues = IpcQueues::new();
    let sink = MeasurementSink;
    // SAFETY: the table is dedicated to this workload. The trusted boot
    // caller supplies the image/stack window and live backing for every
    // authorized read. The diagnostic has no running-task identity and
    // keeps its console grant private. Audit: UNSAFE-2026-0030.
    let caller = unsafe { SyscallCaller::diagnostic_console(&mut table, window, space) };
    let mut context = SyscallContext {
        ep_arena: &mut endpoints,
        queues: &mut queues,
        caller,
        console: &sink,
        mmu,
    };
    let mut buffer = [0; PAGE_SIZE];
    let mut writer = FmtWriter(console);

    for (name, offset, len) in [
        ("byte", 0, 1),
        ("page", 0, PAGE_SIZE),
        ("crossing", PAGE_SIZE - 1, 257),
        ("limit", 1, PAGE_SIZE),
    ] {
        let start = loaded
            .entry_va
            .checked_add(offset)
            .expect("perf user copy: in-range offset");
        let mut copy = || {
            // SAFETY: the range stays in the two dedicated, initialized
            // pages. The boot stack buffer is outside PMM's allocation
            // pool, and the run starts before tasks can mutate the mapping.
            // Numeric bounds alone cannot prove this. Audit: UNSAFE-2026-0030.
            unsafe { measured_copy(*mmu, *space, &window, start, &mut buffer[..len]) }
        };
        copy().expect("perf user copy: valid input must copy successfully");
        let copy_ns = measure(cpu, copy);

        let args = SyscallArgs {
            number: SyscallNumber::ConsoleWrite.as_u64(),
            args: [
                encode_cap_handle(Some(cap)),
                start.0 as u64,
                len as u64,
                0,
                0,
                0,
            ],
        };
        assert!(
            matches!(
                dispatch(&mut context, args),
                SyscallEffect::Resume(result)
                    if result.status == OK_STATUS && result.payload[0] == len as u64
            ),
            "perf user copy: valid input must be fully accepted"
        );
        let dispatch_ns = measure(cpu, || dispatch(&mut context, args));

        let _ = writeln!(
            writer,
            "tyrne: perf user-copy {name} bytes={len} copy={copy_ns} dispatch={dispatch_ns} ns/call (N={SAMPLES})"
        );
    }
    let _ = writeln!(writer, "tyrne: perf user-copy complete");
}
