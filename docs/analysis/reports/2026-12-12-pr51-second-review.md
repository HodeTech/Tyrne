# PR 51 second corrective review

> **Historical checkpoint.** The [PR 51 closure record](2026-12-12-pr51-merged-source.md) resolves the integration and authorization items below. The measurements, limits and verdicts remain specific to the revisions cited here.

On 2026-12-12 the review compared `fbd2ff229b48649e74c4bce7a5756dd43c94409a` with executable and tooling revision `ff81d4f5bcef4ec37104597507031d8abfa8c1ef`, tree `84f1bc4f5e1a56a49fbeee5c72e27ca420eceb6e`. The [PR](https://github.com/HodeTech/Tyrne/pull/51) base is `ad62fcad9c2e32721e55745b757413b25b05d5e3`. The [ARM64 Miri follow-up](#arm64-miri-fixture-follow-up) covers the only subsequent code change, a host test at `791fc79`. [T-085](../tasks/phase-c/T-085-verify-phase-c-integration.md) still requires maintainer integration, the merged revision, its first main CI and explicit closure authorization. All nine tasks remain In Review.

## Review history

The three attached reports and inline review overlap. The register below groups their IDs by decision. The [first correction record](2026-12-12-pr51-recheck.md) and the [historical checkpoint](2026-12-12-phase-c-checklist.md#integrated-candidate-controls) retain their original scope. The [current control review](2026-12-12-phase-c-checklist.md#second-corrective-candidate) supersedes the earlier disposition for this source only.

| Stage | Reviewers | Result |
|---|---|---|
| Ownership decision | `second_design` | Reviewed proposal `1957a68` and clarification `9eab2c1`. [ADR-0057](../../decisions/0057-phase-c-isolated-owner.md) accepted at `097a15a` before implementation. |
| R1 on `8e75cdc` | `pr51_second_r1_code`, `pr51_second_r1_tools`, `pr51_second_r1_assurance` | Changes requested. The reviewers reproduced prepopulated root accounting, the benchmark counter omission, MMU fake disagreement, unchecked return operands and cancellation during QEMU creation. All three approved the scoped fixes at `efefcbe`. |
| Cumulative R2 on `3be30af` | `pr51_second_r2_kernel`, `pr51_second_r2_tools`, `pr51_second_r2_assurance` | Changes requested for assembly declarations and cancellation before shell PID capture. Shared the real notification ordering with the host fixture. All three rechecked and approved their scope at `ff81d4f`. |

These names are orchestration attestations for separate fresh review sessions, without a signed session log or a claim of human approval. The reviewers checked the original actionlint addition at `43a62aa` as well as the correction series. The [two maintainer decisions](../tasks/phase-c/T-085-verify-phase-c-integration.md#pr-51-scope-decisions-2026-12-12) cover workflow lint from this review onward and private same-host storage for PR 51 only.

The first combined run rejected recursive stack edges in four dedicated images at `8e75cdc`. Reading the admission phase directly avoids checked mask arithmetic in the panic path. The `efefcbe` run rejected an unquoted Rust identifier under strict Clippy. The corrected intermediate `3be30af` passed 17 local groups, [push CI](https://github.com/HodeTech/Tyrne/actions/runs/49004449096), [PR CI](https://github.com/HodeTech/Tyrne/actions/runs/49004454726) and [informational performance](https://github.com/HodeTech/Tyrne/actions/runs/49004449125). Read the PR checks for the current head. The runs are revision-specific.

## Decision register

| Supplied items | Action and verification boundary |
|---|---|
| Inline P2, M1, M6–7, M13, M29, M33, PMM lock | [Isolated](../../../kernel/src/mm/address_space/isolated.rs) makes one permanent boot claim across driver types. Sixteen weak attempts distinguish consumed and exhausted claims. The [linked check](../../../tools/test-memory.py) follows forward edges and matching frame saves and restores in the pinned compiler output. It rejects retry edges, indirect returns, and stack or link clobbers. A copied identity cannot mint an empty-root witness. The generation advances only after a committed registration. Live leaves, an incorrect closed command or incomplete detach and sweep prevent retirement. No frame release takes place in the manager. Expected allocator errors leave the PMM guard before stopping. Both mappers reject user device mappings. |
| M2, M4, T1–2, T5, T9–11 | The single cooperative EL0 slot checks the exact stack frame before borrowing, then revalidates task and root after yield. [Compatibility](../../architecture/exceptions.md) requires EL0t, DAIF `0x3c0` and SVC zero. The dedicated run frames require `0x340`. Only compatibility has the root/table cause distinction. Run SVC and IRQ use separate frame and cause rules. Tests exercise resumption mismatch, wrong live pointer, each missing mask, current EL and SVC one. |
| M3, M21–23, T4, T8, T24 | Grant preflights both table slots. [Retirement](../../../kernel/src/ipc/pinned.rs) requires drained queues for success. Two sends and an uncollected reply now fail the qualification even with the expected exit code. A private guest observes EL0 transfer and collection. [Host ordering](../../../kernel/tests/qemu_wake.rs) uses the same commit, unlock and notify helper as the BSP, with fake IRQ transport. The guest checks delivery through the emulated interrupt controller. Cancellation is host-only. The v1 SDK offers no capability drop syscall. |
| M5, M11, M15–17, M24–25, M31, T6–7, T12, T23, T27–28, P2-03, P3-01 | Check the relevant SCTLR regime and exact startup PC, distinguish requested and admitted membership, and separate primary GIC failure. Competing setup expirations have a bounded claim. Independent faults may have independent causes. Check peer terminal acknowledgements and parked PCs before sampling, including deliberate delay. Ordinary startup observes `TYRNE_BOOT`. Dedicated images also expose the run failure word. Both cooperative profiles and each run bank verify counter policy. Guard timer identity before programming. Check saved IRQ state and use DAIF-shaped fakes. Shared stack geometry, vector alignment and phase values are asserted. |
| M8–10, M30, P1-01, unsafe declaration finding | [Audit](../../audits/unsafe-log.md#pr-51-second-corrective-scope-2026-12-12) distinguishes source and recording SHAs, retired helpers and live successors. An active successor retains its tag. The reviewer enumerated 34 changed declarations from the PR base, plus assembly and export attributes. [Metadata checks](../../../tools/docs_audit.py) enforce the named assembly contracts, with separate adjacent justification and caller documentation. The [policy examples](../../standards/unsafe-policy.md#scope) clarify the PR scope without changing global exemptions. Miri's integer-to-pointer diagnostics limit provenance assurance. |
| M12, M14, M18–19 | Both copy passes check direct-map fit before conversion. Noncanonical handle words are rejected. The SDK exit trampoline cannot fall through if the syscall returns. The [D8 handoff](2026-12-12-phase-c-verification.md#corrective-evidence-after-integration-review) retains real cache, translation and code-publication validation. |
| P2-01–02, T21, T25–26 | [IRQ fields](../../../tools/check-irq.py) must belong to the same event. Per-CPU BUSY delivery is reconciled against EL0 origins and real acknowledgements. Check each terminal affinity path and the documented wait PCs. Replay of 72 older SMP traces rejected 216 altered records. The hosted job records QEMU version and checks GIC event availability. [Older trace formats](../../guides/run-under-qemu.md) omit saved SPSR, which is required on QEMU 9 and later. |
| M20, M27–28, M32, T3, T14, T22, T29, P3-03–04 | The builder checks linker profile markers, size and a stable snapshot. Tests compare the exact embedded range across same- and mixed-profile builds. Use locked builds and portable digests. Clean exports record commit and tree. Startup and run controls retain their own selected ELFs, UART and traces. No blanket retention claim covers temporary compiler outputs. Strict perf rustdoc runs separately. |
| M26, T13, T15–16, T19–20, P2-04, P3-02 | The smoke and performance wrappers defer cancellation across PID capture. The SMP observer owns the emulator before acting on cancellation. Test direct termination, early exits, ordering and missing exits. Check upstream pipeline failure and nonempty test counts. Increase the metadata fixture budget. Keep both CI events because push exercises the submitted tree and PR checks the synthetic merge. The workflow-only actionlint archive is version and digest pinned. |
| Inline P3s, D1–7, D9–16, P3-05–12 | Refresh all nine architecture chapters and the boot, memory, HAL, SDK, profile, timeout and build guidance. Historical reviews retain their original revision. The [ADR-0049 rider](../../decisions/0049-phase-c-reviewed-delivery.md#delivery-record-for-pr-51-2026-12-12) records late acceptance of ADR-0055 and ADR-0056. Preserve accepted bodies and published commit subjects. Formatting differences confer no exception to future design review. |
| D8, T17–18, P3-13 | The [historical replay](2026-12-12-pr51-recheck.md#paired-measurements) names the actual binaries, distinguishes literal and observed CPU counts and reports the full percentile bands. The fresh series and the limited storage decision follow below. |

## Final local verification

A clean `development` export at `ff81d4f` passed the 17 verification groups and the separate measurement group. The host was Darwin arm64 with pinned nightly and QEMU 11.1.1 TCG. The [guide](../../guides/run-under-qemu.md) gives the guest commands. Setup, cancellation, parser and altered-trace controls have separate evidence from production runs.

| Check | Observed result |
|---|---|
| Host | 459 native workspace tests excluding the BSP and 453 stable default-member tests, plus eight doctests each. Default and console Miri passed 459 and 471 tests, plus eight doctests each. Coverage summaries reported 96.52% and 96.97% lines for their respective package selections. Host Miri cannot validate target assembly or establish integer-pointer provenance. |
| Boot and IRQ | Debug and release with both console configurations at 1–4 CPUs. EL2 boot and rejected configurations, 24 startup and timer executions, 16 returning IRQ preservation cases. The four single-CPU ordinary traces each show two SVC events. |
| Ownership and workload | 16 binding and loader controls, 20 compatibility boundary guests and four dedicated run rejection guests. 60 preemption, 66 remote IPC and 72 combined memory executions, including 40 normal runs in each of the latter suites. Four additional memory log lines are linked-code checks. |
| Static stack budget | 68 paths across 24 linked text comparisons. Maximum cooperative returning SVC 2,096 of 4,096 bytes. Maximum dedicated path 4,496 of 16,368 usable bytes, at release memory with console enabled. These compiler-specific bounds and guard checks do not measure observed high-water marks. |
| Tooling | 128 metadata and 17 performance fixtures, 77 argument cases, 55 synthetic smoke cases, real guest smoke controls, profile snapshots, six cancellation cases, strict perf rustdoc, lint, release and target checks. Independent cancellation replay also passed six SIGINT cases. |

## Fresh one-CPU measurements

The archived acquisition scripts alternate the order within each pair. These guest times include emulator and host scheduling variation. Run the replay against the verified `benchmark` directory. The control ELFs match the [historical digests](2026-12-12-pr51-recheck.md#paired-measurements). Candidate SHA-256 values are `e69da846806d1362c3016b157bc5166d04c178a132c03636831e2a9d510b01d3` for debug console and `a22c5a1265d5672e795d9f1895ae213620f6ae144f22e8ded2ec21a5d8d39409` for release benchmark.

| Debug high-half entry to completion | B.2 p10 / p50 / p90 ms | Candidate p10 / p50 / p90 ms | Change at p50 |
|---|---:|---:|---:|
| Batch 1 | 4.211 / 4.588 / 5.063 | 6.644 / 6.986 / 7.284 | +52.3% |
| Batch 2 | 4.342 / 4.590 / 4.834 | 6.668 / 6.880 / 6.949 | +49.9% |
| Batch 3 | 4.383 / 4.565 / 4.824 | 6.476 / 6.721 / 6.956 | +47.2% |
| All 60 pairs | 4.342 / 4.590 / 4.864 | 6.553 / 6.841 / 7.233 | +49.0% |

The strict harness separately passed 20/20 with a one-second watchdog, with p10 / p50 / p90 of 6.619 / 7.014 / 8.496 ms. It checks the full interval. The paired runner stops after observing completion. The release table reports nearest-rank p10 / p50 / p90 ns per operation in each 20-pair batch. Each after row uses `ff81d4f`.

| Control | Batch | Side | Rejected SVC | Switch | IPC cycle |
|---|---:|---|---:|---:|---:|
| B.2 | 1 | before | 866/918/1029 | 129/133/147 | 372/386/425 |
| B.2 | 1 | after | 997/1055/1178 | 214/225/250 | 680/700/798 |
| C2 | 1 | before | 1029/1101/1243 | 197/214/244 | 583/630/687 |
| C2 | 1 | after | 1016/1077/1177 | 218/229/253 | 689/705/818 |
| C2 | 2 | before | 1037/1089/1149 | 206/217/227 | 591/630/654 |
| C2 | 2 | after | 1049/1095/1149 | 224/236/241 | 704/739/770 |
| `35bd4e6` | 1 | before | 905/950/965 | 187/194/198 | 569/582/597 |
| `35bd4e6` | 1 | after | 908/926/962 | 195/200/204 | 610/619/634 |
| `35bd4e6` | 2 | before | 896/954/1005 | 186/193/198 | 567/582/590 |
| `35bd4e6` | 2 | after | 916/950/960 | 197/203/206 | 618/631/637 |

Relative to C2, switch medians rose 6.99% and 8.51% in the fresh batches. Median within-pair changes were 6.22% (interval 4.72–10.63%) and 8.86% (5.83–12.38%). IPC cycle medians rose 11.89% and 17.21%. These comparisons average the two central values for each median. The earlier `b95bf3f` batches gave 11.54% and 10.53% by ratio of medians, with paired medians of 10.49% and 9.95% and intervals of 8.24–12.78% and 9.24–12.15%. Each interval uses ordered paired percentage changes 6 through 15 of 20. Under independent continuous samples with a common median the sign-test coverage is 95.86%. Same-host dependence, timer quantization and ties limit that interpretation. The observed cost is material. A stable threshold or attribution to one instruction does not follow from these samples.

Keep the ownership and mask checks. Compare the same workloads at the next handoff. The timing runs exclude general SMP scaling, physical latency and boot phases before high-half entry.

## ARM64 Miri fixture follow-up

At `a1e1418` the ARM64 Miri jobs in [PR CI](https://github.com/HodeTech/Tyrne/actions/runs/49006424147/job/150734981673) and [push CI](https://github.com/HodeTech/Tyrne/actions/runs/49006419411/job/150734967701) both rejected the wake integration test. All eight weak compare-exchange attempts can lose their reservation on a free lock. The test assumed that the first attempt to acquire a free lock always succeeds.

The failure reproduced locally with elevated spurious failures. [The correction](https://github.com/HodeTech/Tyrne/commit/791fc794d069ddb6c671635307022f18a80e677c) changes only `kernel/tests/qemu_wake.rs`. The three expected-success sites allow up to 128 admission attempts each. Persistent failure panics. A `Busy` result precedes the operation and its notification, so retry cannot duplicate either. The held-lock rejection probe still runs once. The test still requires IRQ restoration and peer admission before signal injection. The limit bounds attempts without promising a wall-clock deadline.

Two fresh review rounds (`wake_close_r1_code` and `wake_close_r1_evidence`, then `wake_close_r2_code` and `wake_close_r2_tests`) found no remaining issue in that scope. The four fixture tests passed on native debug and release, stable, Miri with the console off and on, and Miri targeting AArch64 Linux with the console on. All 16 directed Miri seeds passed the corrected ordering test at a weak compare-exchange failure rate of 0.85. They sample a subset of schedules.

A separate Ubuntu 24.04 replay with QEMU 8.2.2 passed 108 checks on the unchanged `ff81d4f` images. It covered 24 startup and timer cases, four run rejection controls and 16 cases each for boot, IRQ, preemption, remote IPC and memory. The replay checked ELF digests against staged symbol maps. The primary QEMU 11.1.1 matrix above has broader coverage.

## Local recovery

The [access and recovery procedure](2026-12-12-pr51-recheck.md#evidence-access-and-recovery) applies with the directory and digest below. The earlier 18 archives and 4,322 entries were rechecked in both copies. The intervening supplement is catalogued separately. The primary root is `../Tyrne-review-evidence/` and the second is `~/Library/Application Support/Tyrne/review-evidence/`. Both are on one host. Machine loss can destroy both copies. A fresh clone provides reproduction instructions and hashes only. No private packet was published. The workflow's separate 14-day diagnostic artifact remains subject to its normal GitHub access and expiry rules.

| Directory and archive | Payloads | SHA-256 |
|---|---:|---|
| `2026-12-12-pr51-final/pr51-fbd2ff2.tar.gz` | 414 | `fe71a7016fc3921406465bd8480364ce6ecf0cf6ae747b3e8c9a78e7023abafc` |
| `2026-12-12-pr51-second/pr51-ff81d4f.tar.gz` | 868 | `2edb7648d87b0a9331e04cbe90c86a27c0b713d04ea85e87d02ca273ce885a0b` |
| `2026-12-12-pr51-wake/pr51-791fc79.tar.gz` | 12 | `b2634b26004c7178b0cdbd9cd3e6651fedb5b8874c54cbbd4720a2fe90058c37` |

Both copies of the 12-file supplement passed independent extraction, manifest, total count and compatibility run count checks. Its `NOTES` file lists the targeted commands.

Both copies of the 868-payload packet were independently extracted into empty directories. Every manifest entry and the total file count matched. The measurement replay on each restored packet matched the archived output. Start with `NOTES`, `source`, `execution-source`, `times`, `count-summary`, `earlier-rejections`, the individual logs and `benchmark/`. With the verified extraction directory in `dest`, run `python3 tools/check-phase-c-samples.py "$dest/benchmark"` and `python3 "$dest/benchmark/intervals.py" "$dest/benchmark"`.
