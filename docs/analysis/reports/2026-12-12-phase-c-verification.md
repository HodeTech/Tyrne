# Phase C integration and hardware handoff

> **Historical checkpoint.** The [PR 51 closure record](2026-12-12-pr51-merged-source.md) resolves the integration and authorization items below. The measurements, limits and verdicts remain specific to the revisions cited here.

**Local result on 2026-12-12.** The C1–C5 candidate passed all 14 local gate groups on `development`. [T-085](../tasks/phase-c/T-085-verify-phase-c-integration.md) remains In Review. This is the pre-PR evidence under [ADR-0049](../../decisions/0049-phase-c-reviewed-delivery.md). It grants neither phase closure nor hardware parity.

## Review map

The [delivery record](../reviews/business-reviews/2026-12-12-phase-c-integration.md#delivery-record) also identifies the preparatory revisions. See the [PR recheck](2026-12-12-pr51-recheck.md) for later corrections, control coverage and evidence recovery.

Compare the [B.2 merge](2026-12-12-pr50-merged-source.md) `ad62fcad9c2e32721e55745b757413b25b05d5e3` to `35bd4e610b34194a928a155ecab2bee84c5cc20f`, tree `6079a8d417cec096a32a2d25154f7d1b180065da`. The 14 local groups cover the clean candidate at that revision, including the host retry below. A [tooling-only follow-up](#second-round-recheck) binds the final observer and timing reports to their own revision. The first pass on `ad9b8f6` remains separately archived. The [task index](../tasks/phase-c/README.md) carries the full acceptance checklists and simulation mappings. The [phase ledger](../../roadmap/phases/phase-c.md#adr-ledger-for-phase-c) resolves the five decisions accepted before implementation. ADR-0053 and ADR-0054 later superseded only the admitted SGIR and isolated shared-tree clauses of ADR-0051. The [59 dispositions](../../roadmap/phases/phase-c.md#phase-c-readiness-index) preserve the differences from historical proposals.

| Milestone and review | Task | Decision or implementation commits, inclusive | Integrated disposition |
|---|---|---|---|
| [C1](../reviews/business-reviews/2026-12-12-phase-c1.md) | T-077 | `1e7aa8f`, `f696be1` → `7a67acb` | PR 50 baseline and ADR-0050, after [preflight](../reviews/business-reviews/2026-12-12-phase-c-preflight.md) and B.2 closure at `9e6088d`. |
| C1 | T-078 | `1849b83` → `eb8b932` | Scoped IRQ guards, exclusive storage, bounded PMM transaction, raw switch contract, reserved stacks. |
| C1 | T-079 | `1870b50` → `5a688c5` | PSCI HVC admission, full affinity, unique Ready and terminal peer parking. |
| [C2](../reviews/business-reviews/2026-12-12-phase-c2.md) | T-080 | `b7cd13a` → `6be306f`, `2a4af80` → `8e649d5` | ADR-0051, sealed bindings, verified task generation and empty-root transition. |
| [C3](../reviews/business-reviews/2026-12-12-phase-c3.md) | T-081 | `dfa195d` → `a70d0f8`, `69605fb` → `f14d789` | ADR-0052, complete exception frame, CPU-local timer token and qualification. |
| C3 | T-082 | `8ee2ed6` → `efd31a3` | Pinned EL0 rotation, yield, exit, idle, abort and real T-067 rejection evidence. |
| [C4](../reviews/business-reviews/2026-12-12-phase-c4.md) | T-083 | `7db3e38` → `2c2c93f`, `9f90c5d` → `9d6c69e` | ADR-0053, owner-bound IPC, directed work and stop, sealed receiver retirement. |
| [C5](../reviews/business-reviews/2026-12-12-phase-c5.md) | T-084 | `244334e` → `20b6471`, `501bdfc` → `ad9b8f6` | ADR-0054, complete membership, access drain, translation completion, retirement and reuse. |
| Integration | T-085 | `4cb5913` → `35bd4e6`, `94ac20d`, `41d1697` and review records | [Code and evidence](../reviews/code-reviews/2026-12-12-phase-c-integration.md), [business](../reviews/business-reviews/2026-12-12-phase-c-integration.md), [security](../reviews/security-reviews/2026-12-12-phase-c-integration.md) and [performance](../reviews/performance-optimization-reviews/2026-12-12-phase-c-integration.md) on the same candidate. |

## Source and local gates

Main orchestrator started on a clean tree at 11:59:57 UTC, ended 12:05:31 UTC on Darwin 27 arm64. Rust nightly-2026-01-15 (`86a49fd71`), stable 1.98.0, LLVM 21.1.8 on nightly, ShellCheck 0.11.0, actionlint 1.7.12, QEMU 11.1.1 TCG virt Cortex-A72, 128 MiB. No hosted runner, timeout or QEMU 8.2 compatibility claim. The clean tracked tree at measurement time is recorded in the [boot baseline](perf-baseline-2026-12-12-phase-c-35bd4e6.md). The untracked report in the final archive status is the generated output. `paired/boot-after.md` is byte-identical to the generated report before its appended input clarification. The opening and corrected harnesses differ only in the explanation of the default clock. See `harness-delta`.

| Local check | Passed, excluding doctests | Passed doctests | Opening result where comparable |
|---|---:|---:|---|
| Default host on nightly and stable, each | 438 | 8 | 396 + 5 |
| Default release | 437 | 8 | 395 + 5 |
| Debug console / console plus perf | 450 / 451 | 8 each | Additional feature controls |
| Release kernel with console | 311 | 2 | Includes two explicit console test names |
| Workspace native excluding BSP | 444 | 8 | Includes userland |
| ARM64 Miri excluding BSP, default / console | 444 / 456 | 8 each | 402 / 414 + 5 each |

Totals include integration tests. HAL retains two ignored doctests where included. Miri reports exposed-provenance warnings for integer-to-pointer casts. Its passing host checks cannot establish physical pointer provenance. The extra 42 tests in the default set and three passing doctests extend coverage of ownership, admission, IRQ state, wake and memory contracts. The two pinned contention fixtures also passed eight Miri seeds at a 0.85 weak reservation failure rate. See the [C5 record](../reviews/code-reviews/2026-12-12-phase-c-memory.md) for the earlier test-only failure and correction.

| Local cargo-llvm-cov 0.9.0 | Regions | Functions | Lines | B.2 regions / functions / lines |
|---|---:|---:|---:|---|
| Workspace except BSP | 96.69% | 95.08% | 96.42% | 96.59 / 94.39 / 96.15% |
| Console, also exclude userland | 97.13% | 95.68% | 96.90% | 97.11 / 95.07 / 96.70% |

The BSP is exercised separately in guests. Hosted coverage uses its own pinned tool. Format, host and kernel Clippy, stable build, native workspace checks, target userland Clippy, BSP debug/release builds, range, feature and perf checks passed. The intentionally mismatched console pair failed at compile time as expected. Six offline Python suites and six CI rejection groups, workflow and shell lint, docs and footprint passed. One metadata fixture timed out at its unchanged ten-second limit during the parallel run. It checks 384,000 intentionally invalid references. The full additional host group was repeated independently on the same source. All 126 metadata tests and subsequent checks passed. The first orchestrator retained a nonzero exit. See `first-host/`, `retry-host`, `host-retry-time` and `ci/local` for both outcomes. The 14 passing group results include this retry.

The smoke tooling passed 75 argument cases, 52 synthetic trace cases, three real rejection variants and ten SMP observer tests. These counts do not measure guest execution.

## Bounded guest evidence

The [QEMU guide](../../guides/run-under-qemu.md#core-count) gives the commands. Run from a clean checkout with a matching index. Ordinary one-CPU `tools/smoke.sh --int` and separate direct replays used the four ELFs below. Each replay recorded **two SVCs from EL0 on CPU 0, zero other exceptions and one existing disabled-PL011 diagnostic** under `-d int,unimp,guest_errors`. The [verbatim UART](../reviews/business-reviews/2026-12-12-phase-c-integration.md#what-landed) includes the new Ready line. The debug-console image reserves 197 frames against 176 at opening. This includes fixed peer capacity even on one CPU. The guest still exits hello and completes both IPC labels. Only console-on prints the greeting.

| Image | ELF SHA-256 |
|---|---|
| debug-on | `65772906dc289179ecea26e0bcb43a4c779ecb212d8636f5385eda8317192b24` |
| debug-off | `62b3bb9a3d9f5e526e4bc83c34273b935475837b232dfc4f292a2710f8dc477f` |
| release-on | `4944f46d3ea5a8848c58d3a703574778d45ef0ddaa2d3250f6aeba429f1990ad` |
| release-off | `5b127ca7115992ca9ad2b67c6b0412dd3f6ad3c867d13ab99b54266c85e7885e` |

The following checks compose on the same source with separate feature ELFs. Normal paths passed their exception and completion checks with no reported unexpected faults. Deliberate fault, control and timeout cases require their own outcome. A timed-out observer cannot validate a successful guest.

| Evidence | Matrix and distinction |
|---|---|
| Admission | 16 ordinary 1/2/3/4 CPU runs over both profiles and console settings. Linked Ready and QMP observations cover every requested CPU. Two one-CPU EL2 successes. Each profile rejects two-CPU EL2, five CPUs, a bad token, SMP range and SMP perf. The one-CPU range and four perf variants ran separately. |
| Binding | Ten private runs, both profiles. Yield restores the caller. Wrong root and conflicting table stop. Partial and failed rollback withdraw the capability, with additional quarantine on failed removal. |
| Interrupt | Twelve normal 1/2/4 runs across both profiles and console states. Four EL1h samples per CPU and four EL0t samples on CPU 0. PPI 27, asserted level, local IAR, deassertion and EOI checked. Separate timer, DAIF, trace and timeout controls. |
| Preemption | 54 runs. Twelve ordinary configurations and the fault/panic matrix plus absent authority, wrong window, spurious, sleep, missing timer and terminal controls. CPU 0 rotates two non-yielding EL0 tasks, peers make independent progress. Four additional EL0 boundary guests distinguish feature absence from invalid memory and verify stale IPC authority without output or transfer. |
| Remote IPC | 50 runs, 28 normal and 22 private. One CPU tests local delivery. On two and four, the same pair moves a capability then repeats without it. Every SMP group must see a work interrupt in EL0. Timer-disabled wake and stop, contention, retirement, configuration and terminal controls test independent failure paths. |
| Shared memory followed by IPC | 56 runs, 28 normal and 28 private. Each of four profile/console combinations has one UP run and three each on two and four CPUs. UP uses 30 commands and 16 local maintenance operations. SMP uses 34 commands and 16 broadcasts. Final accounting, exact backing return and subsequent IPC are required together. |

The new `readback` cases run in both profiles. A private image first observes the correct installed root, then changes the expected value without changing the actual TTBR0. Preemption must stop before the first EL0 return. With IPC enabled CPU 1 is already asleep without a timer. CPU 0 must report the invariant, send a directed stop before any client SVC and obtain both acknowledgements. The failure route was present through `cpu::park` before R1. The dedicated tests pin the behavior.

At VA `0x800000` the primed control retains old data with maintenance withheld. The matched break and permission controls require CPU 1, the labelled PC and exact ESR `0x96000007` and `0x9600004f` respectively. Additional controls distinguish PA from contents, wrong rights, wrong-root recovery, stale activation, four paused lifetime races, delay, missing acknowledgement and abort on either side of release. The private writer case preserves the originating cause. See the [procedure](../../guides/run-under-qemu.md#verify-shared-translation-completion).

## Stack, audit and design checks

The [stack tool](../../../tools/reproduce-svc-stack-budget.py) compared executable text across builds, including `--tested` for IRQ, preempt, remote and memory. The largest synchronous result was 2,096 of 4,096 bytes across eight variants. IRQ qualification reported at most 2,896 bytes with 13,472 bytes remaining after the probe reservation. The largest pinned bound was 4,304 of 16,384 bytes. These are linked path bounds for selected entries. A new handler or nesting point requires fresh analysis. Representative final combined images follow.

| Tested image | ELF SHA-256 |
|---|---|
| debug-memory | `a38162df2e29599fdd287fd5232dce44f47ea5113d1af8e53d800a5638801c33` |
| debug-memory-console | `2f1196c34899b62d8488913cbbd65cf4f0e045b0d803946835834ee645573843` |
| release-memory | `44fc1bb9473352dfe27af1063ab282fde70dfeac5d5f7d8278a4f0f647b4c635` |
| release-memory-console | `bb7ad9eb343d4abddaf3ad3eddaa8dabbc8eb43e03198309eb1c3ae365fa3d9a` |

The [nine chapters](../../architecture/README.md) were rechecked against startup and linker reservations, caller authority, context assembly and IRQ ownership, pinned scheduler and IPC, MMU retirement and loader cleanup. At `35bd4e6`, the local `audit-report.py` inventory matched 458 textual references against 49 audit identifiers across Rust, assembly, linker, shell and Python sources. It included tests and comments and excluded documentation and the deliberately invalid metadata fixture. The script and `audit-map.tsv` are retained in the [integration archive](#evidence-recovery). Run `python3 tools/check-docs.py --checks unsafe` for current workspace annotation reconciliation using the [tracked checker](../../../tools/docs_audit.py). The [security assessment](../reviews/security-reviews/2026-12-12-phase-c-integration.md) and milestone reviews supply the invariant checks beyond the inventory.

## Second round recheck

On `41d169702da847d1c632463d3f839a626b9e1a46`, tree `3ee686a8b4e486781f9cf917b7ed77e53bf2b6ba`, only documentation, the remote private fixture and observer, the performance harness and its test differ from `35bd4e6`. Production source is identical. The original verifier rejected a legal stopped state when the reverse probe had been sent but CPU 0 was masked. The disposable image now forces that order. The old verdict fails on this schedule (`prior/delay.patch` on `94ac20d`, `prior/85-race.log`). The corrected test requires both sends, zero reverse acknowledgements on CPU 0, a completed forward probe, the sleeping CPU 1 and its exact stop acknowledgement, the single initiating cause and the full terminal set. The pending condition follows from send and acknowledgement evidence under masks.

Replayed 50 remote IPC and 56 combined memory guests with the corrected tooling and matched all eight profile/console text comparisons. Both retained a maximum compiled bound of 4,304 bytes. A simultaneous local invocation of two `git write-tree` commands initially prevented memory export. No guest ran on that failed invocation. The unchanged command passed separately on the same index. See `memory-concurrent-index`, `retry` and `retry-log`. The CI job runs the suites sequentially.

Twelve performance harness fixtures, 75 QEMU argument cases, ShellCheck and the docs check passed. The [one-CPU baseline](perf-baseline-2026-12-12-phase-c-41d1697.md) overrides a conflicting environment setting and records the effective topology. Use the [R2 comparison](../reviews/performance-optimization-reviews/2026-12-12-phase-c-integration.md) for boot timings.

## Evidence recovery

Local evidence lives beside the repository under `../Tyrne-review-evidence/2026-12-12-phase-c/` in accordance with [ADR-0044](../../decisions/0044-review-evidence-retention.md). No raw payload is in Git or published. Fresh extraction verified each manifest. Use the first archive for all 14 groups, including both release comparisons. Use the second for the R2 fixture, focused reruns and explicit boot topology. The older two integration archives retain the original run and C2 comparison.

The historical serial replay at `4cb5913` demonstrated the command order. Its separate wall-clock reading was not retained with the raw evidence. Use the hosted job duration to assess the current 20-minute limit.

| Archive | Payload files | SHA-256 |
|---|---:|---|
| `integration-35bd4e6.tar.gz` | 575 | `a54944911005257d8be02072f1ced55030c6bdbbb22190525f0f9e58f4ff4984` |
| `integration-41d1697.tar.gz` | 91 | `642fa6d2962b8f9af4b67bc7c60258c6ae8b23a7b749cca63ac4b1d5be82ac75` |
| `serial-4cb5913.tar.gz` | 277 | `f7b5f2cd4de84b10b5f17ad3edd05631a7b974aaf3545c6df7188e9cd1f25bee` |
| `integration-ad9b8f6.tar.gz` | 434 | `177cf99adf4737ec0137ae5b04e63c18e538803847b13921213fc6d202604d60` |
| `integration-c2-ad9b8f6.tar.gz` | 48 | `cf3a47e9fd3ba71e5c38f98b04e55a76357e2265c948f2a43db41c7ba8c7c54f` |

From the repository root, check the archive digest above before extracting each into a fresh directory.

```sh
archive=../Tyrne-review-evidence/2026-12-12-phase-c/integration-35bd4e6.tar.gz
shasum -a 256 "$archive"
dest=$(mktemp -d)
tar -xzf "$archive" -C "$dest"
(cd "$dest" && shasum -a 256 -c SHA256SUMS)
```

Read `git-candidate`, `execution-source`, `ci/local`, `phase85`, `phase84` through `phase82`, `gates79`, `gates` (command log), `extra`, `morebare` and `weak84` for local inputs. The original smoke driver is `gates-driver`. Use `event-*`, `*-run`, `irq-suite`, the corresponding ELF directories, `*stack`, `audit-map.tsv`, `ci/` `paired/` and `c2/` for outputs. Scripts record commands and working-directory assumptions. Rebuild from the exact revision using the repository tools, keeping raw output outside the worktree. The final C2 comparison reuses the archived C2 ELF after a digest check.

## Hardware handoff

[D8](../../roadmap/phases/phase-d.md#milestone-d8--qemu-parity-on-pi-4) starts from the exact C comparison above and must name the finally integrated revision, hardware revision, firmware contract, features and ELF digests. If C is complete, include all five contracts. During overlap list any exclusions, their owner and a physical rerun before claiming full parity.

1. Validate physical reset and EL transition, traps, FP access, CPU identities, startup conduit, cache visibility, per-core stack separation, release and rejection on Pi 4.
2. Verify TTBR and attribute programming, empty transitions and privileges, returning SVCs and asynchronous register preservation under real multi-task loads. Repeat stack analysis with the hardware binaries.
3. Exercise each timer, GIC source and full acknowledgement, non-yielding rotation, idle wake without timer rescue, remote transfer and stop while a peer owns shared state. Record deadlines and failures from independent observation.
4. Prove physical shareability, barriers, access drain, permission downgrade, stale-root rejection, delayed completion and backing reuse. Reassess any DMA-capable observer before sharing or recycling memory.

## Integration still required

Review the actual PR, rerun affected checks for every material change, compare the merged source and verify the first main run. Preserve actual links, verdicts and explicit maintainer completion authorization in T-085 before closure. Reconcile all nine tasks and refresh the architecture and review indexes against any source delta. No Phase D implementation was started.

## Corrective evidence after integration review

The [first correction record](2026-12-12-pr51-recheck.md) and [second correction record](2026-12-12-pr51-second-review.md) supersede the pre-PR results only for their respective source revisions. D8 must check data-cache cleaning to the point of unification and instruction-cache invalidation and synchronization on each relevant CPU before executing newly copied code on real hardware. A QEMU instruction fetch cannot establish that property.
