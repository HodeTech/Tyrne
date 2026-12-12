# Performance review 2026-12-12 — Phase B.2 integration candidate

- **Concern:** Keep boot and syscall overhead measurable through the Phase B.2 correctness and FP/SIMD preservation changes.
- **Scope:** Ordinary boot, console dispatch observation and the existing trusted rejected-SVC loop on one host.
- **Reviewer:** Implementing agent, with independent Step 9 measurement review and integrated candidate review.

## Baseline

The same Apple Silicon host ran QEMU 11.1.1 TCG with a Cortex-A72, 128 MiB and one core, using Rust nightly pinned to 2026-01-15. Separate archives held the opening source `400dec041a65fea163d4cbefb671f355aaf416ca`, the candidate before the FP spill `c3b9a194b880f3cebe589ba25ffb0c8917cc1082`, and the candidate with the spill `24b3a74b99276d485b191fcd90781b3663709d9c`. All boot runs used the same candidate harness and QEMU runner. The standard debug images show the greeting via the opening profile default or explicit candidate feature. The standard release images reject console syscall 5. The opening debug perf-only build retains its legacy implicit console decode, whereas later perf-only builds omit the console feature. All loops measure reserved number 0, rejected in every image.

The three ELF columns identify the actual compiled input for each workload by SHA-256.

| Source | Profile | Ordinary boot | Console observer | Perf-only loop |
|---|---|---|---|---|
| Opening | debug | `166bdaea0db831aeaa7e95aab18c3d9132f6b44d0cf8071c161c46cf437a96c1` | `ffed32c30836c3ebeed4a985d57478fa16c89973ca1109490a9c6b40f6e8bf04` | `e3575d3e5e30f18929c1afc27f7b1e00bef86df3d6613e4d09afa7aca622a673` |
| Opening | release | `19c2a0f13711130d45081a3f41dd3a2ae7c83e43a2648cf83ebea2731d2c35dc` | `e86eef098568dcbf85382b637d551156bd8405554b71b179d9c70d80165374ab` | `025e24e7111003b04a3176e2a6617f7e258cbffbb30f6bd3c5f34e90fafed0a3` |
| Before FP spill | debug | `837c30354fea0f674ed6bdadd6672fce8310c9ff18dd7e2b0f890033d8a073a0` | `a3163e07065bc459219b2fa5d8f31e12808b19ab3d83c019950a8e9d7c89f996` | `50e41709f59528bf80ac119080e01fa0c187106493ba7ddcad6d2945711db037` |
| Before FP spill | release | `2610fdee0ab007c6eaa5e1bb306e1c6149e2d8867630b1ce25d9b6282b528130` | `56ec8a1b27e3346b915fad1baeb120d7c5fbc7a0f3ea790d418310ef540a205a` | `3123f1517b3688c3eeb3f7ea0508451a4dd929f8c3e476ef2ccc2862eec95b68` |
| Candidate | debug | `aa84f72ba44c248b5fed71a1c7da739e892d356fedd073ee46c117df868f7f35` | `29919876089454d37d49a99eae7830074373d82c54ff9b61e0867b054855ba03` | `5322ce7826b476ac09afd667f66e0773fe36a9cabf53bf79befe992a593730e6` |
| Candidate | release | `c2498f105e089cae434f56fe097f034e7998ae1dc28f85c1c6456bd41207cbdf` | `c925de27fd0ccd2af8da5db91c3f57206f6b9931bd7bb3acab17b484c6788a07` | `0249543c6f7145226d456f32d36f0b1895be01e306b661e09afc36613078258a` |

## Hotspot

The boot timer starts after high-half and timer initialization and finishes at cooperative demo completion. Successful console observation includes UART and host serial work. The two timer reads around dispatch exclude trap entry and return. The repeated rejected-SVC hook-to-hook interval includes the previous exit and next entry and captures the FP spill cost. T-073 isolates the console copy path with a diagnostic sink and measures removal of duplicate per-chunk page probes. [T-073 controlled comparison](2026-12-12-phase-b2-user-copy.md)

## Method

Each normal boot set used `tools/perf-harness.sh --iterations=20 --timeout=1 --quiet` in its source archive. The private console observer measured stock hello calls with identical timer reads around the normal dispatcher. It reported elapsed time, status and accepted bytes, then returned the unchanged effect. Twenty observed calls and ten perf-only loop samples per profile used alternating source order. An additional `-icount shift=0,sleep=off` run for each measured variant recorded the guest instruction-clock control.

## Measurement

Each of the six boot sets returned 20 valid samples and zero failed samples.

| Profile | Opening p10 / p50 / p90 (ms) | Before FP spill p10 / p50 / p90 (ms) | Candidate p10 / p50 / p90 (ms) |
|---|---:|---:|---:|
| Debug with console | 3.866 / 4.016 / 4.200 | 3.772 / 3.885 / 4.249 | 3.827 / 3.937 / 4.077 |
| Release without console | 2.440 / 2.524 / 2.634 | 2.420 / 2.461 / 2.511 | 2.481 / 2.539 / 2.631 |

| Workload | Opening min / median / max (ns) | Before FP spill min / median / max (ns) | Candidate min / median / max (ns) | Instruction-clock control in source order |
|---|---:|---:|---:|---:|
| Debug accepted console dispatch with UART | 330,000 / 340,000 / 358,992 | 316,000 / 333,008 / 522,000 | 318,992 / 328,000 / 374,000 | 1,360 → 1,184 → 1,168 |
| Release rejected console dispatch | 26,992 / 28,000 / 32,000 | 27,008 / 28,000 / 34,992 | 26,992 / 30,992 / 34,992 | 64 → 80 → 80 |
| Debug rejected SVC hook-to-hook | 777 / 818 / 910 | 830 / 865 / 903 | 922 / 946 / 1,039 | 363 → 365 → 408 |
| Release rejected SVC hook-to-hook | 633 / 649 / 665 | 633 / 659 / 668 | 763 / 791 / 863 | 216 → 216 → 259 |

Debug console returned status 0 and 21 accepted bytes throughout. Release returned status 1 and zero accepted bytes. The candidate compared with its pre-spill source adds 43 guest instruction-clock quanta and 81 ns debug / 132 ns release to the measured SVC medians. The fixed synchronous state cost buys preservation of all vector registers and FP control/status. Boot measurements overlap the opening bands. The dispatcher-only measurements include timer granularity and, for successful output, serial work. They do not measure the new save and restore. These intervals are emulator observations. The earlier Step 7 IPC wall-time movement remains informational, with unchanged timed opcodes and instruction-clock counts. [Step 7 record](../code-reviews/2026-12-12-phase-b2-step7.md)

## Regression check

All four ordinary candidate guests completed with the correct greeting, two EL0 SVCs and zero unexpected CPU exceptions. The ordinary hello hashes are unchanged from T-065. All eight candidate BSP combinations pass the linked SVC state check. The private observers are measurement artifacts. The [verification packet](../../reports/2026-12-12-phase-b2-verification.md) identifies the matrix, linked stack bounds, and raw log archive.

## Verdict

**Merge**, subject to maintainer and hosted integration gates. The synchronous fix has a measured fixed SVC cost, with ordinary boot and console measurements in the opening bands. Phase C owns asynchronous state and richer IRQ stack validation. Phase D owns physical timing and hardware verification.
