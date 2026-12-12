# Code review 2026-12-12 — C1 startup design and B.2 handoff

- **Change:** `2c4e5ed..349a92e` on development
- **Reviewer:** c1design_r1_code and c1design_r1_evidence at `f696be1`, then c1design_r2_code and c1design_r2_evidence at `3505247` with targeted checks of `40d93b8` and `349a92e`
- **Risk class:** Security-sensitive boot design
- **Security-review cross-reference:** [Design assurance](../security-reviews/2026-12-12-phase-c-start-design.md)

## Correctness

Round one requested an explicit dual-live TCR, a primary admission point before IRQ unmask, a private power interface, and an allocator acquisition result distinct from exhaustion.
The [proposal](../../../decisions/0050-qemu-secondary-start.md) now places primary initialization before requests and forbids stack writes until the peer owns its slot.
Round two found a race in which a duplicate could park silently and leave another Ready visible. The correction at `349a92e` serializes failure with primary admission on the same phase word, and ends publication with a straight-line park. The reviewer verified the committed correction.

## Style

The proposal separates board-specific facts from the CPU trait and describes the existing single-core contract separately from future peer execution. The trade-off is 48 KiB of stack reservations and serialized boot latency.

## Test coverage

The first evidence review independently recovered 18 payloads and counted the exception, greeting, IPC and exit sequence in four logs.
The first archive did not include ELF bytes. `b9b2345` records four same-path matching rebuilds. The second evidence reviewer verified both outer digests, all inner digests and ELF identities.
[Local verification and hosted results](../../reports/2026-12-12-pr50-merged-source.md) identify the sources. The evidence reviewers did not rerun hosted jobs.
QMP observed the reset state. PSCI success, terminal peer PCs, deadline failures and the linked transitions require implementation evidence in T-078 and T-079.

## Documentation

Round two confirmed all 47 B.2 task records and identified a stale guide index. The reviewer verified the correction at `40d93b8`.
The two-parent merge and historical trailer exceptions remain visible in the [approval audit](../../reports/2026-12-12-pr50-approval.md).
The independent reviews distinguish the archival interpretation of prior criteria from the subsequent closure update.

## Integration

T-075 completed after the seven successful jobs in each hosted run, local reproduction and authorization. The review included the live handoff, the ordered prerequisites and the distinction between a fixed physical firmware argument and a high virtual Rust entry.
The complete documentation check at `7732f9d` found no issues across 460 Markdown files.

## Verdict

**Approve** the corrected design and handoff. This review covers the proposed contract and measured baseline. The BSP implementation needs its own review.
