# Performance review 2026-12-12 — Phase C integrated controls

- **Concern:** What does the existing one-CPU workload pay for Phase C?
- **Scope:** Ordinary debug-console boot, release cooperative measurements and separate C5 guest counters.
- **Hypothesis:** After the opening comparison, but before the second comparison, expect C2 to final changes within 10% for each cooperative median. Later modes use different images. This is a diagnostic threshold for these pairs only.
- **Reviewer and date:** Codex, sequential performance review roles, 2026-12-12.

## Baseline

The [evidence packet](../../reports/2026-12-12-phase-c-verification.md#evidence-recovery) preserves all samples. Run the unchanged `tools/perf-harness.sh --iterations=20 --timeout=1 --debug-console` on the clean opening export and candidate. The opening report has unknown Git metadata because it used `git archive`. The measurement log binds that export to PR 50 merge `ad62fca`, tree `f073fe1416b3e669a96c276f28f5dec7ad27a017`. Its debug ELF SHA-256 is `3c8b8f6ac0f532aa927f975e94b676b827346caf859e95a3c00618a01e9c6fc3`. The [candidate report](../../reports/perf-baseline-2026-12-12-phase-c-ad9b8f6.md) records the identical ELF used for the console-on debug replay.

Both sets returned 20 valid results with no trimming. The sequential boot bands (p10 / p50 / p90, ms) were 5.186 / 6.185 / 7.222 and 7.012 / 8.971 / 10.424. Standard deviations were 0.781 and 1.399 ms. The +45.0% median includes new startup checks and UART output. The workload and order differ, so the data cannot isolate any one cause.

## Hotspot

1. Cooperative switching shows a substantial change. Two switches occur in each measured IPC cycle. Twice the isolated median switch increase is 155 ns compared with a 263.5 ns increase in the IPC median. Different loops and independent medians prevent treating the difference as a measured breakdown.
2. IPC includes endpoint work, scheduler bridges and validated activation. The rejected SVC loop is a separate kernel-side hook-to-hook measure. It does not exercise a successful remote transfer.

## Proposal

Use the archived [C2 image](../code-reviews/2026-12-12-phase-c-local.md) after the dispatch-value optimization in `f6bbb84` as a second control. If any median moves beyond 10% against C2, inspect later shared paths before accepting the attribution. Retain checked generations and the empty root. Dropping those checks would change the contract. No production optimization or unsafe change is proposed by this measurement.

## Measurement

For each comparison use `tools/build-userland.sh --release` and `cargo kernel-build --release --features perf-bench` on the respective source or the retained matching binaries. Run the archived `compare.py` with a directory containing `before.elf` and `after.elf`. Twenty pairs alternate AB and BA on QEMU 11.1.1 TCG virt Cortex-A72, one CPU, 128 MiB, no console feature. Each guest reports 50,000 SVCs, 50,000 switch round trips and 50,000 IPC cycles. No rejected runs or removed outliers. The release ELF digests are below.

| Revision | SHA-256 |
|---|---|
| Opening `ad62fca` | `45248fd5dbb5def5d7c7a3db51a508ac87284decfe316dfdf898bc300fd3be61` |
| C2 `e185b02` | `cb308d5a4bfb6e053ceaf030ea8dfe9c212aa7c17510777f4ab739386b0132c1` |
| Final `ad9b8f6` | `371bcb6b9dc6308ba9cdacb492c3151379330ee00abd1a39161d671994c7a8b3` |

| Comparison | Operation | Before, median (range) ns | After, median (range) ns | Change |
|---|---|---:|---:|---:|
| Opening → final | SVC | 918 (826–1013) | 1032 (930–1155) | +12.4% |
| Opening → final | Switch | 132.5 (121–146) | 210 (193–232) | +58.5% |
| Opening → final | IPC | 379 (353–424) | 642.5 (589–707) | +69.5% |
| C2 → final | SVC | 927 (910–1037) | 961.5 (911–982) | +3.7% |
| C2 → final | Switch | 184.5 (181–192) | 195 (187–199) | +5.7% |
| C2 → final | IPC | 538.5 (525–561) | 587 (568–615) | +9.0% |

The final ELF itself changed speed between batches. Compare within each pair series. The later changes stayed within the predeclared diagnostic band, though the 9% IPC increase merits continued measurement. [C2 results](../business-reviews/2026-12-12-phase-c2.md) already showed measurable switching and IPC costs. These runs cannot separate compiler layout, host activity and the individual implementation changes.

Separate `memory-check` observations from the same integrated source follow. These are medians of virtual ticks pooled across console and profile configurations, with overlapping intervals. They are useful for identifying the workload and do not predict latency or scaling on hardware.

| CPUs | Guests | Entire memory interval | Maintenance | Including synchronization |
|---:|---:|---:|---:|---:|
| 1 | 4 | 305625.0 | 5374.0 | 9498.5 |
| 2 | 12 | 757188.0 | 118062.0 | 160720.5 |
| 4 | 12 | 1230812.5 | 160752.0 | 273845.0 |

## Regression check

The [host and guest gates](../../reports/2026-12-12-phase-c-verification.md#source-and-local-gates) passed. The [security scope](../security-reviews/2026-12-12-phase-c-integration.md) includes the retained ownership and publication checks. The preparation of this review added no unsafe sites.

## Verdict

**Reject** the assumption of performance neutrality against B.2. Keep the measured, checked path as the local baseline. No correctness trade for the benchmark is justified. At D8 repeat with matching profiles and independent hardware timing before making latency claims. A future change to the handoff or lock path should repeat the paired controls.
