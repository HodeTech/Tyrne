# PR 50 merged-source verification

[PR 50](https://github.com/HodeTech/Tyrne/pull/50) merged into `main` on 2026-12-12 at 06:57 UTC.
This report binds the local rechecks to the merge. [T-075](../tasks/phase-b2/T-075-phase-b2-closure.md) owns the closure decision.

## Source and attribution

GitHub reports the signed merge `ad62fcad9c2e32721e55745b757413b25b05d5e3` as verified.
Its parents are `52fa323d20d92531add563561376a22ae607a537` and `331186d0c4d96f9c8f92b64444b1bef969ac0e22`.
The merge and the second parent share Git tree `f073fe1416b3e669a96c276f28f5dec7ad27a017`.
The [141-item ledger](2026-12-12-phase-b2-verification.md#opening-plan-reconciliation) retains the kickoff item and the PR 48 and PR 49 deliveries.
PR 50 delivers the remaining items owned by T-038–T-044 and T-057–T-073, plus readiness T-074, candidate T-075 and the T-076 corrections.
The [follow-up](2026-12-12-pr50-review-follow-up.md) qualifies T-067 as partially verified.
The genuine EL0 checks remain due at the [first relevant exposure](../../roadmap/phases/phase-c.md#execution-order-and-exposure-gates).
T-073's generic translation cache decision remains due before a real non-console production buffer syscall.

The actual merge has two parents and no trailers, contrary to the [linear-history convention](../../standards/commit-style.md#merging-strategy).
The anticipated squash message in the follow-up was never used.
Keep the immutable history and record the exceptions on the task records.
For T-038, `52731bf` carries the audit and `34b6019` carries the [Step 1 security approval](../reviews/security-reviews/2026-12-12-phase-b2-step1.md) for UNSAFE-2026-0033.
For T-067 the security line in `ed3b393` is outside the parsed trailer block.
The [Step 9 approval](../reviews/security-reviews/2026-12-12-phase-b2-step9.md) covers `6551167`, and the PR follow-up records the subsequent review at `679e9d6`.
The published PR explicitly discusses caller authority, bounds, range validation and separate security review for T-063.

## Local reproduction

Two independent runs used Git exports of the exact merge, macOS ARM64, Rust nightly 2026-01-15, stable 1.98.0 and QEMU 11.1.1 TCG.
The [independent audit](2026-12-12-pr50-approval.md) records criterion-level evidence.
Formatting, host Clippy, bare-metal BSP and userland Clippy and debug and release builds passed.
Build the matching userland before compiling the BSP.

| Gate | Passing results |
|---|---|
| Host nightly and stable | 396 unit tests and five doctests each |
| Host release | 395 unit tests and five doctests |
| ARM64 workspace Miri excluding only the BSP | 402 default and 414 console-enabled units, five doctests each |
| Default coverage excluding the BSP | 96.59% regions, 94.39% functions, 96.15% lines |
| T-074 console-enabled coverage excluding BSP and userland | 97.11% regions, 95.07% functions, 96.70% lines |

Two existing doctests remain ignored. Miri retains the exposed-provenance warning.
Compared with [T-074](../tasks/phase-b2/T-074-phase-c-readiness-sweep.md#one-core-opening-baseline), the extra test is `fake_user_memory_discharges_the_batch_with_one_full_invalidation`.
The console-enabled coverage recipe with cargo-llvm-cov 0.9.0 misses 465 of 16,108 regions, 43 of 873 functions and 310 of 9,399 lines.
The rounded percentages match the earlier results. The changed source also includes [ADR-0048](../../decisions/0048-svc-fp-state-preservation.md).
The default and enabled Miri runs used `cargo miri test --workspace --exclude tyrne-bsp-qemu-virt` without and with `--features tyrne-kernel/debug-console`.

## One-core guests

Each invocation of `tools/smoke.sh --smp 1 --int --timeout 3` built its matching profiles, adding `--release` or `--debug-console` where indicated.
The table records SHA-256 before the next invocation overwrote the artifact.
The unstripped debug image can differ across build directories.

| Profile | Console | Log PID | ELF SHA-256 |
|---|---|---:|---|
| Debug | off | 8628 | `7a9985c19020201ff91de05c0a71fa0fe1691fcec5ddb3bcc86ece32c2e8c321` |
| Debug | on | 8734 | `810bc71ddcc4c6401b2146dba538cd20a9e04f886f07e64b3f1b429ba77b01f9` |
| Release | off | 8831 | `51e9656188dbd253d51d915ba5a8efc608718c4c14e158d28dffd8f5bc310b53` |
| Release | on | 8940 | `c4539bf5f1a9eb273f8801eb92b039b435e2864e0122135810a2f965a2b7d0fd` |

Each raw log contains exactly two CPU 0 SVC exceptions originating at EL0 and zero other exceptions.
Both enabled guests printed exactly one greeting, both default guests none.
All four reached task exit, IPC reply and completion in order.
The elapsed fields are single observations, unsuitable for a performance comparison.
The following is the verbatim debug console-on guest trace before emulator termination.

```text
tyrne: hello from kernel_main
tyrne: mmu activated
tyrne: high-half active
tyrne: pmm initialized (32592 frames available; 176 reserved)
tyrne: address-space-arena ready (1 / 8 slots used; bootstrap AS root = 0x4009a000)
tyrne: timer ready (62500000 Hz, resolution 16 ns)
tyrne: starting cooperative scheduler
tyrne: task B — waiting for IPC
tyrne: task A -- sending IPC
Exception return from AArch64 EL1 to AArch64 EL0 PC 0x800000
Taking exception 2 [SVC] on CPU 0
...from EL0 to EL1
...with ESR 0x15/0x56000000
...with SPSR 0x3c0
...with ELR 0x800034
...to EL1 PC 0xffffffff40080c00 PSTATE 0x3c5
hello from userspace
Exception return from AArch64 EL1 to AArch64 EL0 PC 0x800034
Taking exception 2 [SVC] on CPU 0
...from EL0 to EL1
...with ESR 0x15/0x56000000
...with SPSR 0x600003c0
...with ELR 0x80005c
...to EL1 PC 0xffffffff40080c00 PSTATE 0x3c5
tyrne: userspace task exited
tyrne: task B — received IPC (label=0xaaaa); replying
tyrne: task A — received reply (label=0xbbbb); done
tyrne: all tasks complete
tyrne: boot-to-end elapsed = 5586000 ns
```

## Archive and hosted checks

The local handoff file `../Tyrne-review-evidence/2026-12-12-phase-c/pr50-merged-ad62fca.tar.gz` has SHA-256 `9b6de3ce2e7247dd0ca4835524dacd08da287bbb70a31f8988920a2479ebef86`.
After checking this digest, extract into an empty directory and run `shasum -a 256 -c SHA256SUMS` there.
All 18 payloads passed independent recovery.
The adjacent `pr50-merged-elf-ad62fca.tar.gz` contains four same-path rebuilds with identical digests to those observed at smoke time and their own SHA256SUMS.
Its outer SHA-256 is `b33d28ded0c012f8adb713ff450c3a117c503aa36d5901e814bcfd9e77948a65`. The independent QMP observation uses its own debug build with the ELF digest in `qmp-observe.log`.

[PR CI at 331186d](https://github.com/HodeTech/Tyrne/actions/runs/48944279625) and [the first main push at ad62fca](https://github.com/HodeTech/Tyrne/actions/runs/48944313658) each completed successfully.
All seven jobs passed on both runs. The job IDs matched GitHub Actions check runs from app 15368.
The six required checks cover formatting, Clippy and host tests, the bare-metal build, stable host tests, Miri, ARM64 host checks including Miri and both QEMU profiles. Coverage is informational.
The merge happened before these results arrived. These are observed outcomes, not evidence that protection blocked integration until the checks completed.

The maintainer explicitly authorized B.2 closure on 2026-12-12 contingent on successful verification.
This completes the remaining evidence in V8 of the independent audit. The historical merge and trailer exceptions in V7 remain recorded.
All 47 task contracts close with their documented dispositions, including the two optional tasks previously completed.
The first Phase C design comparison uses this exact merged tree. The bookkeeping on development does not move main.
