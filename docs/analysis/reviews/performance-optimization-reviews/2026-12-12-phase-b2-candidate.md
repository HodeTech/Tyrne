# Performance review 2026-12-12 — Phase B.2 integration candidate

- **Concern:** Preserve boot and syscall responsiveness across the Phase B.2 correctness, representation and security changes.
- **Scope:** Same-host QEMU boot-to-completion, ordinary console dispatch and the existing perf-bench EL0 SVC loop.
- **Hypothesis:** Boot and SVC costs remain of the same order with same-host variance. Accepted dispatch retains the T-073 improvement for repeated chunk probes. The ordinary UART path also includes serial work.
- **Reviewer:** Implementing agent, with independent Step 9 measurement review and the integrated code and security review.

## Baseline

Pre-bridge source `400dec041a65fea163d4cbefb671f355aaf416ca` and executable candidate `c3b9a194b880f3cebe589ba25ffb0c8917cc1082` built in private archives. The host was native Apple Silicon, Rust nightly pinned 2026-01-15 and QEMU 11.1.1 TCG, with one Cortex-A72 and 128 MiB. Each boot set used the same candidate `tools/perf-harness.sh` and `tools/run-qemu.sh` in an isolated archive, 20 iterations and a one-second per-run limit. The normal pre-bridge debug build and candidate explicit console-enabled debug build both show the greeting. Default release in both revisions rejects console syscall 5. The old and new debug hello file hashes matched. The pre-bridge release hash differed from the reviewed result of the ABI constraint repair.

| Source and profile | Measured ELF SHA-256 |
|---|---|
| Opening debug | `47c5d50d6a70c6898bb42c2e4f151a5f60f90f386124550c53c40a8996c76f4b` |
| Candidate debug | `8c07fe8fd7874e4627cfe0ab9547233d13b9af155351a2fd62c4c2998c4abee0` |
| Opening release | `9c732d1c77a072819b72570f05673f7ed973599ddf160e72ebe85daec9b1f0d7` |
| Candidate release | `e19f4158c8f7a5b0bb56781fd1e6cf5971679626036d406213f271b666e8917f` |

An initial run invoked the candidate harness from the shared checkout with explicit archive ELF paths. Its header identified the harness checkout. The isolated repeat above uses matching harness bytes and separately identifies each built source and ELF digest.

## Hotspot

The observed boot interval includes device initialization and the cooperative demo through its completion line. It starts after high-half migration and timer initialization. Ordinary successful console measurements include PL011 work and host serial I/O. The existing perf-bench hook measures trusted repeated rejected SVCs. Its first timestamp is at the kernel hook, so it measures hook-to-hook work rather than returning to a userspace timer.

T-073 isolated the dispatch and copy work on real backed pages and found redundant console translation probes. Its diagnostic sink makes that cost visible without UART time. [Measured optimization](2026-12-12-phase-b2-user-copy.md)

## Proposal

Compare the opening and candidate ordinary workloads under the same harness, profile, serial behavior and host. Keep the established perf-only SVC loop in a separate boot. To measure a standard hello console call directly, add an identical EL1 timing observer only in the two disposable source copies. In `bsp-qemu-virt/src/syscall.rs`, wrap `dispatch(&mut ctx, args)` for number 5 with two calls to the existing CPU timer. Log the elapsed delta, return status and accepted byte count after dispatch, then pass the same effect back. The observer uses the ordinary task and unchanged production dispatcher and authority paths. It is absent from the source candidate. Alternate the two revisions for 20 ordinary observed calls and ten perf set samples per profile. Use one `-icount shift=0,sleep=off` run as a guest work control for each set.

## Measurement

All four boot sets returned 20 valid samples and zero failed samples.

| Profile | Opening boot p10 / p50 / p90 (ms) | Candidate boot p10 / p50 / p90 (ms) |
|---|---:|---:|
| Debug, console enabled | 3.654 / 3.706 / 3.812 | 3.639 / 3.742 / 3.938 |
| Release, console disabled | 2.430 / 2.491 / 2.589 | 2.491 / 2.533 / 2.591 |

The staged boot medians increased 1.0% in debug and 1.7% in release, with overlapping bands. The values measure the guest's boot-to-completion interval under emulation.

| Workload | Opening min / median / max (ns) | Candidate min / median / max (ns) | Guest instruction-clock control |
|---|---:|---:|---:|
| Debug ordinary accepted console dispatch, UART included | 306,000 / 318,992 / 373,008 | 297,008 / 318,000 / 362,000 | 1,360 → 1,184 |
| Release ordinary rejected console dispatch | 28,000 / 29,008 / 31,008 | 27,008 / 28,992 / 29,008 | 64 → 80 |
| Debug rejected SVC hook-to-hook, perf-only | 761 / 783 / 819 | 813 / 821 / 866 | 363 → 365 |
| Release rejected SVC hook-to-hook, perf-only | 630 / 644.5 / 659 | 635 / 650 / 659 | 216 → 216 |

The observer recorded success status 0 and exactly 21 accepted bytes in both debug builds. Both default release builds returned status 1 and zero accepted bytes. Debug SVC wall medians moved by 4.9%, with an almost unchanged instruction-clock value. The accepted console median remains within the previous wall-time band and guest work decreased in this run. The release rejection workload contains one extra 16 ns timer increment under the instruction clock. These results do not establish physical CPU or UART timing. The separate matched T-073 controlled-sink results carry the page-sized dispatch attribution. The earlier Step 7 IPC wall-clock movement remains informational, with unchanged normalized timed opcodes and instruction-clock counts. [Step 7 code review](../code-reviews/2026-12-12-phase-b2-step7.md)

## Regression check

All four ordinary candidate guests completed with two EL0 SVCs, the feature-appropriate greeting and zero unexpected CPU exceptions. Both normal hello hashes match T-065 in the candidate. The observer variants also completed the ordinary task for all samples. Formatting, debug/release/paired host and BSP tests, the required named boundary and release guards, and Miri passed in the [verification packet](../../reports/2026-12-12-phase-b2-verification.md). The [candidate security review](../security-reviews/2026-12-12-phase-b2-candidate.md) traces the unsafe changes and proof boundaries. The ordinary shipping builds contain no new timing observer.

## Verdict

**Merge**, subject to the ordinary integration and maintainer gates. The boot intervals and ordinary console wall medians overlap their opening bands, and controlled instruction-clock work remains comparable or lower on the accepted path. Retain the source-paired results and the separately scoped generic cache decision. Hosted and first-main verification will identify their actual merged source.
