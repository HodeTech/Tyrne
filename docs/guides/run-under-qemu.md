# Run Tyrne under QEMU

Build and boot Tyrne on QEMU's `virt` AArch64 machine. This guide is for contributors verifying the kernel and its embedded EL0 hello task from a checkout.

## Goal

Boot the single-core diagnostic kernel, observe the userspace greeting, task exit and scheduler completion, then return to the shell.

## Prerequisites

- A checkout of this repository and a Unix-like host; run the commands below from the repository root.
- Rustup with network access for the pinned toolchain and components in [`rust-toolchain.toml`](../../rust-toolchain.toml). The first Cargo invocation installs them, including the bare-metal target and LLVM tools used by the userland build.
- QEMU with AArch64 system support. On macOS:

  ```sh
  brew install qemu
  ```

  On Debian / Ubuntu:

  ```sh
  sudo apt install qemu-system-arm
  ```

  Verify:

  ```sh
  qemu-system-aarch64 --version
  ```

- For automated smoke runs, Python 3 for the process deadline and the pinned Rust LLVM tools for linked witnesses.

## Steps

1. **Install the pinned toolchain** by running Cargo from the checkout.

   ```sh
   cargo --version
   ```

2. **Build userland, then the kernel.** The BSP embeds `userland/hello/hello.<profile>.bin`; it must exist before the kernel build. Always rebuild userland for the matching profile before rebuilding the kernel, including when switching profiles.

   ```sh
   tools/build-userland.sh
   cargo kernel-build-debug
   ```

   The ELF is `target/aarch64-unknown-none/debug/tyrne-bsp-qemu-virt`.

3. **Boot interactively** with the shell helper or Cargo alias.

   ```sh
   tools/run-qemu.sh
   ```

   ```sh
   cargo kernel-run --features debug-console
   ```

   Both default to one core. The equivalent manual command keeps that supported default:

   ```sh
   qemu-system-aarch64 \
       -accel tcg -M virt,gic-version=2,virtualization=off,secure=off -no-reboot \
       -cpu cortex-a72 \
       -m 128M \
       -smp 1 \
       -nographic \
       -serial mon:stdio \
       -kernel target/aarch64-unknown-none/debug/tyrne-bsp-qemu-virt
   ```

4. **Exit QEMU** after the completion marker: press `Ctrl-A`, then `x`. Alternatively, press `Ctrl-A`, then `c` to enter the monitor and type `quit`. The completed demo continues spinning in task A and does not exit QEMU itself.

### Automated smoke and release builds

To build and run the optimized profile through Cargo, build its matching userland first:

```sh
tools/build-userland.sh --release
cargo kernel-build-release
cargo kernel-run-release
```

The repository scripts use `CARGO_TARGET_DIR`, then
`CARGO_BUILD_TARGET_DIR`, then the checkout's `target/` directory. Smoke
builds and boots from that same location. For an ELF built with a custom
Cargo configuration, pass its path to either runner.

The release ELF is `target/aarch64-unknown-none/release/tyrne-bsp-qemu-virt`. The debug and release userland files coexist. Rebuild the matching profile when its file is missing or the userland source changes.

For a bounded run that builds both images first, captures the trace and checks the debug EL0 markers and fault classes:

```sh
tools/smoke.sh --debug-console --int --timeout 5
```

The single-core guest must stay up until the harness ends the observation. An early process exit, including status zero, fails even after every marker. A reset exits QEMU under `-no-reboot`. The SMP observer instead pauses the guest and checks its state over QMP. An explicit ELF path skips both builds. Add `--expect-sha256 HEX` to verify a private copy against a known digest. The BSP selects `hello.debug.bin` or `hello.release.bin`, checks its profile tag and embeds the validated bytes. The legacy `hello.bin` is an inspection copy of the most recent conversion. Increase the budget on a slower host.

For an interactive release build, use matching userland and kernel profiles:

```sh
tools/build-userland.sh --release
cargo kernel-build --release
tools/run-qemu.sh --release
```

Both ordinary profiles disable syscall 5 by default and reach task exit and completion without the greeting. `--debug-console` enables and verifies the console independently of `--release`. Pass the matching flags when giving smoke a prebuilt ELF.

### Core count

The boot performance harness pins one CPU and records this in its report, even when `QEMU_SMP` is set. For direct runs and smoke tests, both shell helpers accept `--smp N` and the `QEMU_SMP` environment default. Precedence is the last `--smp N`, then `QEMU_SMP`, then `1`. Use a single digit from 1 through 4. Other values exit 2 with usage. A valid flag overrides even an invalid environment default. Missing `--smp` or `--timeout` values also exit 2 with a flag-specific message.

```sh
QEMU_SMP=1 tools/run-qemu.sh --smp 1
tools/smoke.sh --smp 1 --timeout 5
```

For a four-core verification run use `tools/smoke.sh --smp 4 --timeout 10`. The SMP helper selects TCG, GICv2, secure off and virtualization off, enables exception tracing, and checks a stopped QMP snapshot against the linked ELF. It needs Python 3 and the pinned LLVM tools. Use `--int` to include unimplemented operations. The observer gives a silent guest the specified execution budget, then allows up to two seconds for stopped register diagnostics. A timeout always fails. The primary prints one ready record per CPU, then runs the ordinary workload. A parked peer remains powered on. The range and measurement images require one CPU.

A failure before admission may print `tyrne: unsupported CPU topology`, `tyrne: primary GIC startup failed` or `tyrne: secondary startup failed`. A trap can park before UART output. The scheduler marker requires completed admission. Inspect the retained smoke log and the reported PC, stack and EL against the matching ELF. [Secondary startup](../architecture/boot.md#secondary-startup)

Cargo's static runner in [`.cargo/config.toml`](../../.cargo/config.toml) remains at one core. Override it explicitly to use the shell helper, which receives Cargo's ELF path:

```sh
CARGO_TARGET_AARCH64_UNKNOWN_NONE_RUNNER="tools/run-qemu.sh --smp 1" cargo kernel-run
```

To verify the override without launching QEMU:

```sh
CARGO_TARGET_AARCH64_UNKNOWN_NONE_RUNNER=echo cargo kernel-run
```

This prints the kernel ELF path. Use a relative path starting with `./` if an ELF filename begins with `--`.

## Verifying it worked

Among the debug boot messages, expect these markers in order:

```text
hello from userspace
tyrne: userspace task exited
tyrne: all tasks complete
```

The real EL0 task makes two expected SVC exceptions (console and exit); these are not CPU faults. No panic, translation/permission fault, data/prefetch abort or unallocated instruction should appear. The smoke script checks exact exit and completion markers and rejects panic or fault patterns. Pass `--debug-console` for an ELF built with the feature. The `--release` flag selects the profile independently. The `QEMU debug + release smoke (nightly)` CI job runs both profiles with `--int` and uploads traces, including failures; see [CI guide](ci.md#guest-smoke-and-diagnostic-artifacts). The one-core marker script does not assert an exact SVC count or guest exit code. The separate linked observer requires exactly two SVCs from EL0 on CPU 0 in the ordinary boot lanes.

Run the argument regression checks without QEMU or a build:

```sh
tools/test-qemu-tooling.sh
```

They use a stub to verify argument handling, not guest runtime or SMP support. Run `tools/test-smoke-gates.sh` for profile/fault trace fixtures, or add `--real` for three private kernel rejection probes; see the [CI guide](ci.md#guest-smoke-and-diagnostic-artifacts) for prerequisites and retained evidence.

## Troubleshooting

**The BSP reports a missing userland image.** Run the matching-profile userland build before the kernel build, as in step 2.

**LLVM tools or the bare-metal target are missing.** Restore the components on the repository's pinned nightly:

```sh
rustup component add llvm-tools-preview
rustup target add aarch64-unknown-none
```

**The kernel hangs silently.** Capture exception details with the interactive helper, or use the bounded smoke run:

```sh
tools/run-qemu.sh --int-log
tools/smoke.sh --int --timeout 20
```

The helper prints the exception-log path. Inspect it for unexpected fault classes; use one core and verify that the userland and kernel profiles match.

**The kernel ELF is missing.** Run the two builds in step 2. The interactive helper runs an existing ELF; it does not build one.

## References

- [Boot architecture](../architecture/boot.md) and [HAL architecture](../architecture/hal.md).
- [ADR-0012: QEMU boot flow](../decisions/0012-boot-flow-qemu-virt.md).
- [ADR-0039: Userland build pipeline](../decisions/0039-userland-build-pipeline.md).
- [Phase C: SMP and preemption](../roadmap/phases/phase-c.md).
- [QEMU `virt` machine documentation](https://qemu.readthedocs.io/en/latest/system/arm/virt.html).

## Verify asynchronous timer entry

From a clean checkout set `dest=$(mktemp -d)` and run `tools/test-irq.sh "$dest"`. Use a QEMU build with GIC CPU interface and PPI trace events enabled. [QEMU 8.2](https://github.com/qemu/qemu/blob/v8.2.2/target/arm/helper.c#L10677-L10683) relies on guest SPSR checks. [QEMU 9](https://github.com/qemu/qemu/blob/v9.0.0/target/arm/helper.c) and later must also expose the exact saved flags in the trace. The script builds debug and release images both with and without `debug-console`, checks linked registers and executes 1, 2, 3 and 4 CPUs under TCG. Inspect each log for the ELF digest, QMP park snapshot and precise IRQ counts. Private copies exercise privileged timer and DAIF writes. Synthetic rejection and the intentional missing-completion timeout are labeled separately. Use `python3 tools/reproduce-svc-stack-budget.py --revision HEAD --irq --tested "$dest"` for committed source stack bounds and `python3 tools/reproduce-svc-stack-budget.py --revision HEAD` for the separate cooperative SVC budget. The second command takes neither run-mode flags nor a tested-guest directory.

## Exercise pinned preemption

Private exports require a clean HEAD, including the index and all non-ignored untracked files. The tools print the commit and tree they archive. From the repository root run the following commands against committed source.

```sh
dest=$(mktemp -d)
python3 tools/test-el0-boundaries.py --artifacts "$dest/boundaries"
python3 tools/test-preempt.py --artifacts "$dest/preempt"
python3 tools/reproduce-svc-stack-budget.py --revision HEAD --preempt --tested "$dest/preempt"
```

Each image runs under an independent deadline. The harness reports exact input identities, GIC lifecycle, exception origins and per-owner observations. A private panic or non-SVC fault must stop every participant. With the final timer disabled the one-CPU negative must remain asleep without an acknowledgement. Suppressing a peer acknowledgement separately verifies that a parked PC cannot establish quiescence. No fault image is included in a normal build.

Use `--case readback` to change the expected TTBR0 value after a verified first switch in a disposable build. The actual register stays unchanged. The guest must publish invariant failure and acknowledge stop before first EL0 entry.

Use `--case sleep` on the preemption harness for three explicit yielding suspensions. The private fixture publishes work before the poll, after the poll and while CPU 0 sleeps. It extends two local compares so QMP can capture masked sleep on both sides of the work and stop publications. The final resume exits with 42. Ordinary yielding remains runnable. Separate cases check missing table and window, a damaged return with a simulated absent acknowledgement, and actual panic entry. The compatibility boundary guest maps an otherwise readable user page just outside the window, leaves a hole after a full printable chunk and retains a supervisor-only page. After a rejected stale send and a successful send to the same private endpoint, a private receiver collects the exact message and capability and the guest verifies that the sender's old handle is stale. Separate compatibility controls reject each missing saved DAIF mask, lower-EL `SVC #1` and current-EL `SVC #0`.

The normal image covers 1/2/3/4 CPUs. Panic and exception controls cover 1/2/4 CPUs. Both profiles and both console settings exercise these runs. Private controls also verify a conflicting window with no table, exact faulting PC and syndrome, per-owner cause, and the number of authorized returns. A private counter separates returning IRQs from peers that saw failure in the service path. The sleep fixture requires prompt QMP polling during its extended compares. A missed observation fails the test even on a slow host.

## Verify cross-core IPC

Use the same clean commit for guest export and stack comparison. The command requires the C3 trace events and `gic_dist_write`.

```sh
dest=$(mktemp -d)
python3 tools/test-remote-ipc.py --artifacts "$dest/remote"
python3 tools/reproduce-svc-stack-budget.py --revision HEAD --remote --tested "$dest/remote"
```

The first command builds the opt-in `remote-ipc` image and checks one local pair plus repeated two-, three- and four-CPU runs. Filter with `--case normal` for these runs only. Disposable exports use [private hooks](../../tools/remote-proof.rs) with one linked mode byte. The `sleep` and `no-work` controls require QMP to witness CPU 1 asleep before the same delivery. The first interrupt on resume must complete the CPU 0 work token before any tick. Suppressing it leaves the peer there while the sender completes four timer interrupts and holds under masks for a stable observation. The `retry` case holds the domain over a rejected offer and forces the valid offer through Busy before one commit. In `early`, a waiting receiver exits and the sender retains its offered ticket after StaleHandle. The workload must be rejected after retirement. The `panic` control requires actual contention on CPU 2 while CPU 1 sleeps. It forces CPU 2 through the retry cutoff after the owner fails. The `fault` control stops after committing and unlocking. `no-stop`, `late` and `missing` distinguish a lost wake, a new failure despite full acknowledgement and a missing acknowledgement despite a parked PC. The `readback` case delays CPU 1’s startup probe until CPU 0 has masked interrupts for the first client root switch. That probe must remain pending. CPU 1 consumes the opposite probe and sleeps with its timer disabled. The client root check then uses the mismatched expectation. CPU 0 must publish failure before the client can make a syscall. A directed stop must wake CPU 1 and both owners must acknowledge. The `setup` case requires completion and rejection of a premature work token before entry. Each control prints the tested ELF digest, terminal state and raw GIC events. Deadline diagnostics restrict the QMP capture to CPU number, PC, SP when present and PSTATE. A missed sleep sample is a failed run.

## Verify shared translation completion

Start from a clean checkout of the revision under review. The guest builder exports the verified HEAD commit. The stack comparison rebuilds HEAD and requires matching executable bytes.

```sh
dest=$(mktemp -d)
python3 tools/test-memory.py --artifacts "$dest/memory"
python3 tools/reproduce-svc-stack-budget.py --revision HEAD --memory --tested "$dest/memory"
```

Use `--case normal` on the first command for the 16 debug/release, console off/on and 1/2/3/4 CPU combinations. The command repeats each SMP configuration three times and requires a work interrupt during active EL0 execution in the group. Each `memory-check` image performs the [C5 protocol](../architecture/memory-management.md#shared-translation-completion) and then the C4 IPC workload. The log includes the tree, ELF digest, CPU reports, three counter samples and the terminal verdict. The samples are elapsed virtual ticks for the entire memory interval, the summed maintenance sections and those sections including the synchronization rounds. They overlap. Do not add them.

The [private cases](../../tools/memory-proof.rs) run from a separate export in both profiles. Compare `cached` and `break` for the same primed load. Both issue the same synchronization command and barriers. Only the former withholds the writer’s invalidation. The verifier accounts for TLBI and TTBR0 writers in both normal and control builds. Require retained old data in the former and a level-three translation fault in the latter. The `permission` store must fault on the same physical backing after downgrade. The observer checks the exception PC, address, syndrome and originating CPU. The `data`, `backing` and `rights` controls distinguish a wrong word, an unexpected PA carrying identical bytes and a still-writable descriptor. The `stale` control invokes ordinary activation with an expired identity after PA reuse and requires rejection while still on the empty root. The `mismatch` control supplies the wrong live root after both break and make, requiring full recovery and the normal data and IPC results. Four independent QMP pauses in `races` verify a closing admission before and after the entry check, a departing owner and a copy after its second lookup. No command separates this copy from removal. In `delay` and `missing`, QMP must catch CPU 0 waiting for CPU 1 before any reuse. Only the delayed case may resume normally. The `before` and `after` controls order abort on either side of application release. The latter fails only after real application completion. In `writer`, the controller observes a peer abort at its final edit authorization check. Only the peer may report a cause and send a stop signal. All three require a terminal failure and complete stop reports. A missed intermediate observation is inconclusive and fails the command.

Run `python3 tools/test-core-bindings.py` to check unpublished boot failures separately. The `partial-load` guest retains four table pages after successful leaf rollback. The `quarantine` guest additionally retains the still-mapped image page when removal fails. Each must withdraw the capability and stop before admission.
