# Run the first userspace task

Build and observe `userland/hello`, Tyrne's first real EL0 program. It runs in its own address space, attempts a capability-gated console syscall, then exits through the real lower-EL exception vector. This guide explains the current reference BSP's path and its limits.

**T-050 completed 2026-10-16.** For current multicore validation see [T-085](../analysis/tasks/phase-c/T-085-verify-phase-c-integration.md). **Original verification:** 2026-10-13, source `75de2ba90e151bae33e14d2db4a8278837e7775d`; [fresh build/trace evidence](../analysis/reports/2026-10-13-t050-entry-document-verification.md).

## Goal

Run the debug and release EL0 smoke, distinguish a returning console syscall from non-returning task exit, and understand the mappings and capability checks exercised by the hello path.

## Prerequisites

- Follow the [QEMU guide prerequisites](run-under-qemu.md#prerequisites): pinned Rust, `aarch64-unknown-none`, `llvm-tools-preview`, and QEMU aarch64.
- Run commands from the repository root. Bounded smoke needs Python 3.
- Build userland before the BSP, matching profiles. The BSP checks the profile tag in the generated, ignored `userland/hello/hello.<profile>.bin` and embeds the validated bytes.

## Steps

1. **Build and run debug.** Smoke builds userland then the kernel and bounds the QEMU run:

   ```sh
   tools/smoke.sh --debug-console --int
   ```

   Or run the same build prerequisites interactively:

   ```sh
   tools/build-userland.sh
   cargo kernel-build-debug
   tools/run-qemu.sh
   ```

   Quit interactive QEMU with **Ctrl-A x** after completion.

2. **Verify release.** Smoke chooses release for both builds and forbids the userspace greeting:

   ```sh
   tools/smoke.sh --release --int
   ```

   For an interactive release run:

   ```sh
   tools/build-userland.sh --release
   cargo kernel-build --release
   tools/run-qemu.sh --release
   ```

   The BSP selects `hello.debug.bin` or `hello.release.bin`. Rebuild matching userland after source changes. Plain kernel build/run aliases do not orchestrate userland.

3. **Inspect the printed raw-log path.** Smoke's `--int` enables QEMU `-d int,unimp` (exception and unimplemented-operation logging), not instruction tracing. Inspect the path printed by that run:

   ```sh
   grep -E 'Exception return|Taking exception|tyrne:|hello from userspace' '<path-printed-by-smoke>'
   ```

## Verifying it worked

Debug serial output includes, in this order, among the full [IPC demo trace](two-task-demo.md#expected-output):

```text
tyrne: task B — waiting for IPC
tyrne: task A -- sending IPC
hello from userspace
tyrne: userspace task exited
tyrne: task B — received IPC (label=0xaaaa); replying
tyrne: task A — received reply (label=0xbbbb); done
tyrne: all tasks complete
```

The default build leaves `debug-console` disabled in either profile. Hello receives `BadSyscallNumber` from syscall 5 and proceeds to exit. The smoke gate always requires exit and completion and rejects panic or CPU-fault markers.

The fresh debug exception log has this sequence; unrelated register records and variable PC values are elided:

```text
Exception return from AArch64 EL1 to AArch64 EL0 PC ...
Taking exception 2 [SVC] on CPU 0
...from EL0 to EL1
hello from userspace
Exception return from AArch64 EL1 to AArch64 EL0 PC ...
Taking exception 2 [SVC] on CPU 0
...from EL0 to EL1
tyrne: userspace task exited
```

The first ERET enters hello; the console SVC returns through the second ERET. The exit SVC **does not ERET back to the exiting task**: its handler frame is abandoned while dispatching the next task. A build with the console feature disabled follows the same two-SVC structure without the greeting. Manual inspection of both fresh raw logs counted exactly two EL0 SVCs and no other exception class; the smoke script itself checks markers/fault patterns rather than counting SVCs. This successful path does not exhaustively prove isolation against hostile inputs.

The host rejection checks can be run with `tools/check-el0-boundary-tests.sh`.
They exercise an out-of-window console buffer, a supervisor-only page, a
later unmapped page and a stale IPC handle. Both console failure classes and
the multi-page boundary check verify rejection before output. Ordinary QEMU
smoke separately verifies the real task binding and syscall path. It requires
exact greeting (when enabled), exit and completion markers in order.

### Program and build pipeline

The bare-metal entry excerpt from [hello's source](../../userland/hello/src/main.rs) is:

```rust
use tyrne_user::{console_write, task_exit, HELLO_CONSOLE_CAP};

static GREETING: &[u8] = b"hello from userspace\n";

#[no_mangle]
#[link_section = ".text._start"]
pub extern "C" fn _start() -> ! {
    let _ = console_write(HELLO_CONSOLE_CAP, GREETING);
    task_exit(0)
}
```

The source also supplies bare-metal conditional attributes, a panic handler and a host-tooling stub; the excerpt is not the complete program. [tyrne-user](../../userland/tyrne-user/src/lib.rs) provides safe wrappers around the audited SVC shim (`x8` number, `x0`–`x5` arguments). `HELLO_CONSOLE_CAP` is the typed `CapWord` for the generation-zero root handle at slot zero. The BSP seeds it when the console feature is enabled. For syscall rejections, `SyscallError::kind()` identifies the error family and variant and `raw()` retrieves the complete status word.

Per [ADR-0039](../decisions/0039-userland-build-pipeline.md), the build script compiles hello for `aarch64-unknown-none`, links with [hello.ld](../../userland/hello/hello.ld) at VA `0x0080_0000`, and runs the pinned toolchain's `rust-objcopy -O binary` to produce the raw-flat image. The image forbids writable `.data`/`.bss`; its greeting is read-only in-image data. The BSP embeds the generated bytes through `include_bytes!`. The two userland crates are workspace members outside the three default host members; plain default host commands skip them, while explicit workspace commands can compile their host stubs.

### Boot wire-up and exit

At boot, the [reference BSP](../../bsp-qemu-virt/src/main.rs):

1. Loads the raw image and stack into a fresh address space through `load_image`, producing `LoadedImage`.
2. Creates a task through `task_create_from_image` and initializes its own table. An enabled console feature seeds the `DebugConsole` capability and its `CONSOLE_WRITE` right at the hello handle.
3. Enqueues the sole cooperative EL0 task through `add_user_task`, binding its address-space handle, capability-table pointer, image/stack window and dedicated `SP_EL1` stack. The trusted caller keeps the table and stack valid and ends mutable borrows before switching.
4. Activates the task's `TTBR0_EL1`, clears `EPD0`, and uses the one-shot `enter_el0` trampoline to ERET with scrubbed EL0-visible registers.
5. Dispatches the console request through the lower-EL synchronous `VBAR_EL1+0x400` vector after checking the frame at the top of the reserved kernel stack. The syscall uses the task's own capability table and address-space translation.
6. Handles exit with the unsafe module-level free function `tyrne_kernel::sched::task_exit_current`, which selects another task and never returns to the exiting one. It is not a `Scheduler` method or resource destructor.

The exit code is currently ignored. Exit marks the scheduling registration `Retired` and withdraws its user-access window. The task slot, address space, capability table, stacks and backing remain reserved. SEC-T024-01 and SEC-T028-01 track reclamation and general task lifecycle.

### Mapping and boundary checks

| Current mechanism | Meaning and limit |
|-------------------|-------------------|
| Per-page user-VA translation and `USER` check | Console input is read through the task's mappings; kernel pointers are not accepted as user buffers. Host tests and [private EL0 rejection runs](run-under-qemu.md#exercise-pinned-preemption) supplement the successful EL0 path. |
| EL0 entry scrub and per-task `SP_EL1` | Initializes the user context and the stack used on a lower-EL trap. The smoke exercises entry/return, not every register-leak or stack-exhaustion scenario. |
| Per-task capability table | Resolves console authority in the calling task's table, with `DebugConsole` kind and `CONSOLE_WRITE` right checks. |

`console_write` accepts up to 4,096 bytes per call. An authorized request above that limit returns `BadArgument` before the kernel reads the buffer. Success reports bytes accepted for best-effort console output. A full UART can drop bytes, and generic user-memory copy rejects device-mapped pages. See [the syscall's request contract](../decisions/0031-initial-syscall-set.md#2026-12-12--debug-console-request-bound).

`AP` controls data-access permission; `UXN` blocks EL0 instruction fetch; `PXN` blocks privileged instruction fetch. They have different roles. Current high-half RAM uses `AP=00`, `UXN=1`, `PXN=0`: EL0 has no data access or execution there, but the privileged RAM window remains executable. Device mappings use `AP=00` and both execute-never bits set. The user image uses `AP=11`, `UXN=0`, `PXN=1`; its writable stack uses `AP=01` with both execute-never bits set. See the [descriptor encoder](../../hal/src/mmu/vmsav8.rs), [ADR-0033](../decisions/0033-kernel-high-half-migration.md) and [memory architecture](../architecture/memory-management.md).

Separate kernel-image/physmap permissions and full per-section W^X are future work (reserved ADR-0034). The original [EL0 security review](../analysis/reviews/security-reviews/2026-06-01-T-028-el0-userspace-wireup.md) retains its historical Approve verdict; this guide's smoke result is not a new adversarial security certification. A non-SVC EL0 fault reaches the BSP panic path in the cooperative image and requests a machine-wide stop in the preemption image. Neither mode provides per-task fault containment.

## Troubleshooting

- **Missing profile image.** run the matching-profile userland build first; the kernel aliases alone do not generate it.
- **No release greeting:** expected. Investigate missing exit/completion instead.
- **QEMU remains running after completion:** Task A spins and never yields; bounded smoke terminates QEMU after its timeout, then judges the captured markers/fault classes. Interactive runs need Ctrl-A x. Idle/timer-IRQ delivery is not exercised by this default path.
- **Silent fault or unexpected exception:** inspect the exact PID-scoped log path printed by the runner, then use the [BSP boot checklist](../standards/bsp-boot-checklist.md). Do not treat host tests as a substitute for EL0 smoke.

## References

- [ADR-0029 — Raw-flat userspace image](../decisions/0029-initial-userspace-image-format.md)
- [ADR-0030 — Syscall ABI](../decisions/0030-syscall-abi.md) and [ADR-0031 — Initial syscall set](../decisions/0031-initial-syscall-set.md)
- [ADR-0033 — Kernel high-half](../decisions/0033-kernel-high-half-migration.md)
- [ADR-0037 — EL0 entry context](../decisions/0037-el0-entry-context.md) (cooperative entry, see [ADR-0052](../decisions/0052-pinned-preemption.md) for preemption)
- [ADR-0039 — Userland build pipeline](../decisions/0039-userland-build-pipeline.md)
- [Task-loader architecture](../architecture/task-loader.md)
- [Two-task IPC demo](two-task-demo.md)
- [Fresh T-050 verification](../analysis/reports/2026-10-13-t050-entry-document-verification.md)
