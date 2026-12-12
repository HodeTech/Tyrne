# Performance review 2026-12-12 — Phase C integrated controls

- **Concern:** What does the existing one-CPU workload pay for Phase C?
- **Scope:** Ordinary debug-console boot, release cooperative measurements and separate C5 guest counters.
- **Hypothesis:** After the opening comparison, but before the second comparison, expect C2 to final changes within 10% for each cooperative median. Later modes use different images. This is a diagnostic threshold for these pairs only.
- **Reviewer and date:** Codex, sequential performance review roles, 2026-12-12.

## Baseline

The [evidence packet](../../reports/2026-12-12-phase-c-verification.md#evidence-recovery) preserves all samples. Run the `tools/perf-harness.sh --iterations=20 --timeout=1 --debug-console` on the clean opening export and candidate. The opening report has unknown Git metadata because it used `git archive`. The measurement log binds that export to PR 50 merge `ad62fca`, tree `f073fe1416b3e669a96c276f28f5dec7ad27a017`. Its debug ELF SHA-256 is `3c8b8f6ac0f532aa927f975e94b676b827346caf859e95a3c00618a01e9c6fc3`. The [initial candidate report](../../reports/perf-baseline-2026-12-12-phase-c-ad9b8f6.md) records the first candidate. The current repeat below uses the same measurement code. Only the report explanation changed.

The initial sets on PR 50 and `ad9b8f6` returned 20 valid results with no trimming. The sequential boot bands (p10 / p50 / p90, ms) were 5.186 / 6.185 / 7.222 and 7.012 / 8.971 / 10.424. Standard deviations were 0.781 and 1.399 ms. The +45.0% median includes new startup checks and UART output. The workload and order differ, so the data cannot isolate any one cause.

## Hotspot

1. In the initial comparison, cooperative switching shows a substantial change. Two switches occur in each measured IPC cycle. Twice the isolated median switch increase is 155 ns compared with a 263.5 ns increase in the IPC median. Different loops and independent medians prevent treating the difference as a measured breakdown.
2. IPC includes endpoint work, scheduler bridges and validated activation. The rejected SVC loop is a separate kernel-side hook-to-hook measure. It does not exercise a successful remote transfer.

## Proposal

Use the archived [C2 image](../code-reviews/2026-12-12-phase-c-local.md) after the dispatch-value optimization in `f6bbb84` as a second control. If any median moves beyond 10% against C2, inspect later shared paths before accepting the attribution. Retain checked generations and the empty root. Dropping those checks would change the contract. No production optimization or unsafe change is proposed by this measurement.

## Measurement

For each comparison use `tools/build-userland.sh --release` and `cargo kernel-build --release --features perf-bench` on the respective source or the retained matching binaries. Run the archived `compare.py` with a directory containing `before.elf` and `after.elf`. Twenty pairs alternate AB and BA on QEMU 11.1.1 TCG virt Cortex-A72, one CPU, 128 MiB, no console feature. Each guest reports 50,000 SVCs, 50,000 switch round trips and 50,000 IPC cycles. No rejected runs or removed outliers. The release ELF digests are below.

| Revision | SHA-256 |
|---|---|
| Opening `ad62fca` | `45248fd5dbb5def5d7c7a3db51a508ac87284decfe316dfdf898bc300fd3be61` |
| C2 `e185b02` | `cb308d5a4bfb6e053ceaf030ea8dfe9c212aa7c17510777f4ab739386b0132c1` |
| First candidate `ad9b8f6` | `371bcb6b9dc6308ba9cdacb492c3151379330ee00abd1a39161d671994c7a8b3` |

| Comparison | Operation | Before, median (range) ns | After, median (range) ns | Change |
|---|---|---:|---:|---:|
| Opening → first candidate | SVC | 918 (826–1013) | 1032 (930–1155) | +12.4% |
| Opening → first candidate | Switch | 132.5 (121–146) | 210 (193–232) | +58.5% |
| Opening → first candidate | IPC | 379 (353–424) | 642.5 (589–707) | +69.5% |
| C2 → first candidate | SVC | 927 (910–1037) | 961.5 (911–982) | +3.7% |
| C2 → first candidate | Switch | 184.5 (181–192) | 195 (187–199) | +5.7% |
| C2 → first candidate | IPC | 538.5 (525–561) | 587 (568–615) | +9.0% |

Measurements of the same first-candidate ELF varied between batches. Compare within each pair series. The later changes stayed within the predeclared diagnostic band, though the 9% IPC increase merits continued measurement. [C2 results](../business-reviews/2026-12-12-phase-c2.md) already showed measurable switching and IPC costs. These runs cannot separate compiler layout, host activity and the individual implementation changes.

Separate `memory-check` observations from the first integrated source follow. These are medians of virtual ticks pooled across console and profile configurations, with overlapping intervals. They are useful for identifying the workload and do not predict latency or scaling on hardware.

| CPUs | Guests | Entire memory interval | Maintenance | Including synchronization |
|---:|---:|---:|---:|---:|
| 1 | 4 | 305625.0 | 5374.0 | 9498.5 |
| 2 | 12 | 757188.0 | 118062.0 | 160720.5 |
| 4 | 12 | 1230812.5 | 160752.0 | 273845.0 |

### Rerun on `35bd4e6` after the first review

The [corrected baseline](../../reports/perf-baseline-2026-12-12-phase-c-35bd4e6.md) uses the archived `paired/boot-after.elf`. Both 20-run debug-console samples passed. Opening and current p10 / p50 / p90 bands in ms were **5.815 / 6.903 / 7.472** and **9.141 / 10.210 / 16.742**, with standard deviations 0.744 and 3.324 ms. Median change was +47.9%. The opening debug ELF digest is `b2bafb5fec61a5f66cd1a8677693080970a1475cac2b0738a2ca954429b7a02d`. The original control template's timer commentary is superseded by the [counter clarification](../../../standards/infrastructure.md#counter-caveat).

The release control SHA-256 is `928458429313458e388486d215df5e15c5a3e0d4f2bac50e9756a04319e8f764` and the current ELF SHA-256 is `0ca61663619feb63b8a4c6efbf66a9e6e2e98050ac22645925aa4d9c183b66bb`. The second series reuses the C2 image identified above. The same alternating protocol ran 20 pairs per control. See `paired/dispatch-results` and `c2/dispatch-results` in the latest archive.

| Control | Operation | Control median (range) ns | Current median (range) ns | Change |
|---|---|---:|---:|---:|
| Opening | SVC | 1255.5 (1095–1637) | 1440.5 (1218–1871) | +14.7% |
| Opening | Switch | 187.5 (159–384) | 306.5 (274–500) | +63.5% |
| Opening | IPC | 547 (474–2726) | 900.5 (837–2448) | +64.6% |
| C2 | SVC | 1331.5 (1237–1730) | 1363.5 (1264–2066) | +2.4% |
| C2 | Switch | 284.5 (261–406) | 297 (266–1358) | +4.4% |
| C2 | IPC | 808 (736–992) | 879.5 (798–2564) | +8.8% |

All C2 comparisons remained within 10%. This series overlapped an independent host check retry. To check its influence, the same ELF pairs ran again after those checks, without trimming. Opening → current medians (ns) were SVC 1,160 → 1,346, switch 174.5 → 284 and IPC 512.5 → 847.5. C2 → current was 1,450 → 1,430.5, 294.5 → 302.5 and 825.5 → 886.5 respectively. Raw ranges and samples are in `paired-repeat/` and `c2-repeat/`. The sign of the small SVC difference from C2 changed. The larger increases over opening persisted. Compare matched pairs only.

The corresponding 28 combined guests produced these overlapping counter medians.

| CPUs | Guests | Entire memory interval | Maintenance | Including synchronization |
|---:|---:|---:|---:|---:|
| 1 | 4 | 257531.0 | 4750.5 | 8218.5 |
| 2 | 12 | 881250.0 | 152811.0 | 260437.0 |
| 4 | 12 | 1752718.5 | 212063.5 | 493592.5 |

### Explicit one-CPU comparison on `41d1697`

The earlier harness inherited `QEMU_SMP` and recorded no core count. Use this repeat for boot comparison. The [updated harness](../../../../tools/perf-harness.sh) passes `--smp 1` and records the count. Both runs deliberately set `QEMU_SMP=2` to exercise precedence. [The current report](../../reports/perf-baseline-2026-12-12-phase-c-41d1697.md) identifies the clean revision and the exact same debug-console ELF as `35bd4e6`. The opening export used the corrected harness with its original runner and the archived PR 50 debug-console ELF from the second comparison. See `boot-run`, `opening.md` and `candidate.md` in the R2 archive.

Both sets of 20 passed with no trimming. Opening and candidate p10 / p50 / p90 in ms were **4.435 / 4.792 / 5.425** and **6.984 / 7.616 / 8.818**, with population standard deviations of 0.435 and 0.883 ms. Median change was +58.9%. The elapsed interval begins after high-half entry and includes the additional startup checks and UART work. Release microbenchmarks already passed `-smp 1` explicitly. The reporting fix has no effect on them.

## Regression check

The [host and guest gates](../../reports/2026-12-12-phase-c-verification.md#source-and-local-gates) passed. The [security scope](../security-reviews/2026-12-12-phase-c-integration.md) includes the retained ownership and publication checks. The preparation of this review added no unsafe sites.

## Verdict

**Reject** the assumption of performance neutrality against B.2. Keep the measured, checked path as the local baseline. No correctness trade for the benchmark is justified. At D8 repeat with matching profiles and independent hardware timing before making latency claims. A future change to the handoff or lock path should repeat the paired controls.

**Measurement qualification, 2026-12-12.** The supplied review found roughly 45–59% higher debug boot medians over the B.2 baseline in several runs. Only the controlled historical comparison at `41d1697` supports the recorded +58.9% with an explicit one-CPU configuration. Earlier attempts cannot establish topology. Do not pool those percentages into an estimated median or project TCG nanoseconds onto hardware.

**Corrective series recheck, 2026-12-12.** The [new paired series](../../reports/2026-12-12-pr51-recheck.md#paired-measurements) supersedes the preliminary C2-neutrality hypothesis for the new candidate. Both switch and IPC medians crossed the 10% diagnostic threshold. The report records the inspection, cost decision, scope limits and [grouped C5 counters](../../reports/2026-12-12-pr51-recheck.md#c5-grouped-counters).

## Second corrective review, 2026-12-12

The [review history and measurements](../../reports/2026-12-12-pr51-second-review.md) bind the latest local result to `ff81d4f5bcef4ec37104597507031d8abfa8c1ef`. The [historical replay](../../reports/2026-12-12-pr51-recheck.md#paired-measurements) identifies the former initial-PR control as the `35bd4e6` image. Its C2 comparisons remain material. The corrected release benchmark checks local counters before dispatch and outside the timed loops. Compare only equal profiles and topologies. Retain the fixed-workload checks and repeat on physical hardware before drawing latency conclusions.
