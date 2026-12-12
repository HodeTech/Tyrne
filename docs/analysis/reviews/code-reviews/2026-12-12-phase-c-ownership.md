# Code review 2026-12-12 — C1 bootstrap ownership

- **Change:** `7a67acb..03bad2d`, [T-078](../../tasks/phase-c/T-078-establish-bootstrap-ownership.md).
- **Reviewer:** ownership_r1_code and ownership_r1_evidence on `1849b83`, then ownership_r2_code and ownership_r2_link on `c550148`, with follow-up through `03bad2d`.
- **Risk class:** Security-sensitive. [Separate review](../security-reviews/2026-12-12-phase-c-ownership.md).

## Correctness

R1 found an unbounded exclusive retry in the linked strong compare-exchange. The correction in `c550148` bounds weak acquisition to eight attempts with immediate failure on an observed owner. The concurrency test now forces three live claims from each of four workers and transfers a claim for poison, free and zeroed reuse. The concern about missing topology rejection was withdrawn after verifying the pre-PMM check.
R2 confirmed that Miri can return Busy even on a success-path fixture. The failure remains in the evidence. Test-only `8abd51a` bounds retries outside transactions and keeps direct contention and loss controls. R2 also moved reservation verification before the scratch allocator and extended raw pointer lifetimes through the HAL in `03bad2d`.

## Style

The primary owns local tables and borrows them for one operation. It obtains an affinity witness at pinned task or trap entry. Peer rejection stays silent. Missing primary publication and conflicting switch access now have fixed fatal diagnostics. The old split-borrow comments were corrected after review.

## Test coverage

On `03bad2d`, format, host and kernel Clippy, userland Clippy, both host feature paths and full default workspace Miri excluding the bare-metal BSP passed. Host totals before doctests were 402 default and 414 with console. The 282 default kernel tests include forced wrap, contention, exact nested masks and bounded reservation loss. Two host tests exercise the actual BSP accessors. Miri does not execute the hardware switch.

All four `tools/smoke.sh --smp 1 --int --timeout 2` combinations passed with exactly two CPU 0 SVCs, normal IPC, exit, console gating and completion. The linked FP checker passed each ELF. The MMU range guest rejected both copied roots and protected leaf aliases without a provider call. One-core EL2 normalization and 2/4-core pre-PMM rejection were independently checked. This intermediate rejection is replaced by T-079 in ordinary builds.

| Profile and console | Reserved frames before → after | ELF SHA-256 |
|---|---:|---|
| Debug off | 175 → 189 | `6a908aec2b6b05a21659b7f781305f5afe63b1edddd813b90d23c55ed56f4629` |
| Debug on | 176 → 189 | `23aff4d6a0694033c36137e2bf8eef7cfa3fcfd948436ba54dccd9ee80214671` |
| Release off | 170 → 184 | `8be504955cb0670336c5c9463a60dfdd427cacee2291216013b7fbf12573d7e3` |
| Release on | 171 → 185 | `d871cba30e210a82a6c9374b11c253531731ae9c8c8947ca85bc9173c08ede12` |

The [merged comparison](../../reports/2026-12-12-pr50-merged-source.md) includes the earlier images. Twelve additional frames cover the three boot stacks. Image rounding and growth account for the remaining one or two pages. The fixed non-panic SVC bounds from `tools/reproduce-svc-stack-budget.py --revision 03bad2d` were 2016/2016/2032/2032 bytes in debug and 1360/1712/1536/2016 in release for default, console, perf-only and paired. The minimum margin against the linked stack reservation was 2064 bytes.

## Documentation

[Boot](../../../architecture/boot.md), [HAL](../../../architecture/hal.md), [scheduler](../../../architecture/scheduler.md), [memory management](../../../architecture/memory-management.md), the glossary, ADR riders and audit amendments reflect the new ownership rules. The complete documentation and footprint checks passed at the measured revision.

## Integration

All four perf build combinations ran to completion. Twenty alternating release perf-only pairs on QEMU 11.1.1 TCG compared `ad62fca` and `03bad2d` with 50,000 iterations per sample. Median ns were 846.5 → 872 for rejected SVC, 121 → 124 for switching and 355 → 391.5 for the IPC cycle. The original R1 IPC pair was 352 → 440. Reuse of a checked identity reduced repeated reads. The remaining local cost includes checked ownership and compiler ordering. Keep those guarantees. These are guest timer observations without a physical hardware or throughput claim.

The local [ADR-0044](../../../decisions/0044-review-evidence-retention.md) evidence bundle `../Tyrne-review-evidence/2026-12-12-phase-c/ownership-03bad2d.tar.gz` has SHA-256 `1416094ff665796855736199cfe3e549194b1a3d69bf0671345c006973373095`. A fresh extraction verified all 84 payload digests, including the failing and corrected Miri logs, scripts, linked images and comparison samples.

## Verdict

**Approve** the corrected ownership prerequisite. Peer entry, hardware rendezvous and admission remain outside this review.

**Scope correction, 2026-12-12.** The C2 values are static bounds for the checked paths and compiler. Canary checks sample guard integrity. The separately reviewed C3 workload pairs its own compiled stack bounds with runtime guard and frame checks.
