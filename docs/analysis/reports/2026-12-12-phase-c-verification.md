# Phase C integration and hardware handoff

**Local result on 2026-12-12.** The C1–C5 candidate passed all 14 local gate groups on `development`. [T-085](../tasks/phase-c/T-085-verify-phase-c-integration.md) remains In Review. This is the pre-PR evidence under [ADR-0049](../../decisions/0049-phase-c-reviewed-delivery.md). It grants neither phase closure nor hardware parity.

## Review map

Compare the [B.2 merge](2026-12-12-pr50-merged-source.md) `ad62fcad9c2e32721e55745b757413b25b05d5e3` to `ad9b8f630fedd63fbb4d43252e69a5e3d5e4dd03`, tree `ad139ff7481636e3a4ed330710f70cc3b472e093`. Only the latter was used for the integrated runs. The [task index](../tasks/phase-c/README.md) carries the full acceptance checklists and simulation mappings. The [phase ledger](../../roadmap/phases/phase-c.md#adr-ledger-for-phase-c) resolves the five decisions accepted before implementation. ADR-0053 and ADR-0054 later superseded only the admitted SGIR and isolated shared-tree clauses of ADR-0051. The [59 dispositions](../../roadmap/phases/phase-c.md#phase-c-readiness-index) preserve the differences from historical proposals.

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
| Integration | T-085 | Documentation following `ad9b8f6` | [Business](../reviews/business-reviews/2026-12-12-phase-c-integration.md), [security](../reviews/security-reviews/2026-12-12-phase-c-integration.md) and [performance](../reviews/performance-optimization-reviews/2026-12-12-phase-c-integration.md) on the same candidate. |

## Source and local gates

Clean start at 11:33:31 UTC, finished 11:38:16 UTC on Darwin 27 arm64. Rust nightly-2026-01-15 (`86a49fd71`), stable 1.98.0, LLVM 21.1.8 on nightly, ShellCheck 0.11.0, actionlint 1.7.12, QEMU 11.1.1 TCG virt Cortex-A72, 128 MiB. No hosted runner, timeout or QEMU 8.2 compatibility claim. The clean tracked tree at measurement time is recorded in the [boot baseline](perf-baseline-2026-12-12-phase-c-ad9b8f6.md). The untracked report in the final archive status is the generated output. `paired/boot-after.md` preserves the original before its append-only counter clarification.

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

The BSP is exercised separately in guests. Hosted coverage uses its own pinned tool. Format, host and kernel Clippy, stable build, native workspace checks, target userland Clippy, BSP debug/release builds, range, feature and perf checks passed. The intentionally mismatched console pair failed at compile time as expected. Six offline Python suites and six CI rejection groups, workflow and shell lint, docs and footprint passed. The smoke tooling passed 75 argument cases, 52 synthetic trace cases, three real rejection variants and ten SMP observer tests. These counts do not measure guest execution.

## Bounded guest evidence

The [QEMU guide](../../guides/run-under-qemu.md#core-count) gives the commands. Run from a clean checkout with a matching index. Ordinary one-CPU `tools/smoke.sh --int` and separate direct replays used the four ELFs below. Each replay recorded **two SVCs from EL0 on CPU 0, zero other exceptions and one existing disabled-PL011 diagnostic** under `-d int,unimp,guest_errors`. The [verbatim UART](../reviews/business-reviews/2026-12-12-phase-c-integration.md#what-landed) includes the new Ready line. The debug-console image reserves 197 frames against 176 at opening. This includes fixed peer capacity even on one CPU. The guest still exits hello and completes both IPC labels. Only console-on prints the greeting.

| Image | ELF SHA-256 |
|---|---|
| debug-on | `51d297b8edb38bca6dfef0ef852c48227665e479a06c1370c1515f8635d1e7bc` |
| debug-off | `812e1ddc94cb3752d0aa81ae1b4c1e204ea7d80276b9fb39da4a02c6fcf93183` |
| release-on | `1e0f067711a9547d6302e0f4cffcbc54170b8692ca00005e11e7cd6b89c17814` |
| release-off | `634314c91a9f140eba8b5938a03354f16da02b79977d122026604d0a1a4aacd9` |

The following checks compose on the same source with separate feature ELFs. Normal paths passed their exception and completion checks with no reported unexpected faults. Deliberate fault, control and timeout cases require their own outcome. A timed-out observer cannot validate a successful guest.

| Evidence | Matrix and distinction |
|---|---|
| Admission | 16 ordinary 1/2/3/4 CPU runs over both profiles and console settings. Linked Ready and QMP observations cover every requested CPU. Two one-CPU EL2 successes. Each profile rejects two-CPU EL2, five CPUs, a bad token, SMP range and SMP perf. The one-CPU range and four perf variants ran separately. |
| Binding | Ten private runs, both profiles. Yield restores the caller. Wrong root and conflicting table stop. Partial and failed rollback withdraw the capability, with additional quarantine on failed removal. |
| Interrupt | Twelve normal 1/2/4 runs across both profiles and console states. Four EL1h samples per CPU and four EL0t samples on CPU 0. PPI 27, asserted level, local IAR, deassertion and EOI checked. Separate timer, DAIF, trace and timeout controls. |
| Preemption | 52 runs. Twelve ordinary configurations and the fault/panic matrix plus absent authority, wrong window, spurious, sleep, missing timer and terminal controls. CPU 0 rotates two non-yielding EL0 tasks, peers make independent progress. Four additional EL0 boundary guests distinguish feature absence from invalid memory and verify stale IPC authority without output or transfer. |
| Remote IPC | 48 runs, 28 normal and 20 private. One CPU tests local delivery. On two and four, the same pair moves a capability then repeats without it. Every SMP group must see a work interrupt in EL0. Timer-disabled wake and stop, contention, retirement, configuration and terminal controls test independent failure paths. |
| Shared memory followed by IPC | 56 runs, 28 normal and 28 private. Each of four profile/console combinations has one UP run and three each on two and four CPUs. UP uses 30 commands and 16 local maintenance operations. SMP uses 34 commands and 16 broadcasts. Final accounting, exact backing return and subsequent IPC are required together. |

At VA `0x800000` the primed control retains old data with maintenance withheld. The matched break and permission controls require CPU 1, the labelled PC and exact ESR `0x96000007` and `0x9600004f` respectively. Additional controls distinguish PA from contents, wrong rights, wrong-root recovery, stale activation, four paused lifetime races, delay, missing acknowledgement and abort on either side of release. The private writer case preserves the originating cause. See the [procedure](../../guides/run-under-qemu.md#verify-shared-translation-completion).

## Stack, audit and design checks

The [stack tool](../../../tools/reproduce-svc-stack-budget.py) compared executable text across builds, including `--tested` for IRQ, preempt, remote and memory. The largest synchronous result was 2,096 of 4,096 bytes across eight variants. IRQ qualification reported at most 2,896 bytes with 13,472 bytes remaining after the probe reservation. The largest pinned bound was 4,304 of 16,384 bytes. These are linked path bounds for selected entries. A new handler or nesting point requires fresh analysis. Representative final combined images follow.

| Tested image | ELF SHA-256 |
|---|---|
| debug-memory | `39bdb8ede5024dafe43f50e22d5fe3e3b810c79ed7bc0e40509903d69aee3718` |
| debug-memory-console | `a28aa570b40cd179997c233b6ab560c460be53821d400e77a9f4682cb9a4ec56` |
| release-memory | `01bccbfd931b3053ab627105f0c53983fdcd219d28d242a671ebb3d48bdfed72` |
| release-memory-console | `f467e84a81e76e460add72f48fdc86832fa6bd1bcd7d0f4d0263348904b3e3b4` |

The [nine chapters](../../architecture/README.md) were rechecked together against startup and linker reservations, caller authority, context assembly and IRQ ownership, pinned scheduler and IPC, MMU retirement and loader cleanup. The [unsafe log](../../audits/unsafe-log.md) contains 49 identifiers. `audit-report.py` matched 458 source references in both directions with no unmatched ID across Rust, assembly, linker, shell and Python sources. It excludes documentation and the deliberately invalid metadata fixture. Occurrences include tests and comments. The separate docs checker reconciles active annotations with 48 Active entries and rejects live references to the single Removed entry (0012). The [security assessment](../reviews/security-reviews/2026-12-12-phase-c-integration.md) and milestone reviews supply the invariant checks beyond this inventory.

## Evidence recovery

Local evidence lives beside the repository under `../Tyrne-review-evidence/2026-12-12-phase-c/` in accordance with [ADR-0044](../../decisions/0044-review-evidence-retention.md). No raw payload is in Git or published. Fresh extraction verified both manifests.

| Archive | Payload files | SHA-256 |
|---|---:|---|
| `integration-ad9b8f6.tar.gz` | 434 | `177cf99adf4737ec0137ae5b04e63c18e538803847b13921213fc6d202604d60` |
| `integration-c2-ad9b8f6.tar.gz` | 48 | `cf3a47e9fd3ba71e5c38f98b04e55a76357e2265c948f2a43db41c7ba8c7c54f` |

From the repository root, check the archive digest above before extracting each into a fresh directory.

```sh
archive=../Tyrne-review-evidence/2026-12-12-phase-c/integration-ad9b8f6.tar.gz
shasum -a 256 "$archive"
dest=$(mktemp -d)
tar -xzf "$archive" -C "$dest"
(cd "$dest" && shasum -a 256 -c SHA256SUMS)
```

Read `git-candidate`, `execution-source`, `ci/local`, `phase85`, `phase84` through `phase82`, `gates79`, `gates` (command log), `extra`, `morebare` and `weak84` for local inputs. The supplemental archive preserves the original `gates-driver` script. Use `event-*`, `*-run`, `irq-suite`, the corresponding ELF directories, `*stack`, `audit-map.tsv`, `ci/` and `paired/` for outputs. Scripts record commands and working-directory assumptions. Rebuild from the exact revision using the repository tools, keeping raw output outside the worktree. The supplemental run used already archived ELFs after documentation edits began.

## Hardware handoff

[D8](../../roadmap/phases/phase-d.md#milestone-d8--qemu-parity-on-pi-4) starts from the exact C comparison above and must name the finally integrated revision, hardware revision, firmware contract, features and ELF digests. If C is complete, include all five contracts. During overlap list any exclusions, their owner and a physical rerun before claiming full parity.

1. Validate physical reset and EL transition, traps, FP access, CPU identities, startup conduit, cache visibility, per-core stack separation, release and rejection on Pi 4.
2. Verify TTBR and attribute programming, empty transitions and privileges, returning SVCs and asynchronous register preservation under real multi-task loads. Repeat stack analysis with the hardware binaries.
3. Exercise each timer, GIC source and full acknowledgement, non-yielding rotation, idle wake without timer rescue, remote transfer and stop while a peer owns shared state. Record deadlines and failures from independent observation.
4. Prove physical shareability, barriers, access drain, permission downgrade, stale-root rejection, delayed completion and backing reuse. Reassess any DMA-capable observer before sharing or recycling memory.

## Integration still required

Review the actual PR, rerun affected checks for every material change, compare the merged source and verify the first main run. Preserve actual links, verdicts and explicit maintainer completion authorization in T-085 before closure. Reconcile all nine tasks and refresh the architecture and review indexes against any source delta. No Phase D implementation was started.
