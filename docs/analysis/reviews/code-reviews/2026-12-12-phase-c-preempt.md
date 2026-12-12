# Code review 2026-12-12 — C3 pinned preemption

- **Change:** [T-082](../../tasks/phase-c/T-082-enable-preemptive-scheduling.md) under [ADR-0052](../../../decisions/0052-pinned-preemption.md). R1 reviewed `8ee2ed6` and verified `02e4a64`. Independent R2 reviewed the cumulative change from `f14d789` through `02e4a64`. Verified through `0ee8c72`.
- **Reviewer:** preempt_r1_code and fresh preempt_r2_code, supported by preempt_r1_evidence and preempt_r2_evidence.
- **Risk class:** Security-sensitive. [Separate security review](../security-reviews/2026-12-12-phase-c-preempt.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0043 and 0044 plus amended 0023, 0030, 0036, 0038, 0041 and 0042](../../../audits/unsafe-log.md).

## Correctness

The pinned ready set rotates CPU-bound EL0 tasks, excludes retired slots and keeps its cursor on exit. Only the admitted owner mutates the active registration, table and retained frame. The SVC and IRQ returns drop application references before restoring a full context. Only the masked idle continuation can poll from EL1. R1 required a no-ack return check, distinct thread sentinels, empty fallback independently of execution identity and ordinary termination for all exit words. The retaining table slot is distinct even when no value is available. The mixed task now enters yield with a nonzero argument.

R2 required present-window validation even for an empty table, precise per-owner diagnostics, a real cross-profile fault matrix and both indirect console targets. The correction in `beb1b99` records a bounded cause, matches complete trap lines and counts authorized user returns even when peers stop inside IRQ. Replay rejects a longer PC with the same prefix and an extra ERET. R2 follow-up identified an observer misattribution during setup. At `0ee8c72` the coordinator publishes failure before Aborted and an observing preemption owner acknowledges without claiming the cause. Independent reviewers verified the corrected paths. The QMP sleep witness remains sampling-sensitive under heavy host contention. Private test development caught a synthetic extended compare overwriting a pending tick. Extending before the private delay preserves the full level and EOI sequence. Hosted duration remains to be observed on the PR.

## Style

Qualification data stays in owner-written observation words. Stop requires the full admitted set. The negative timer and missing acknowledgement are separately observable. No UART coordination, heap or task migration. Private fixtures alter only disposable source exports and leave the normal image unchanged.

## Test coverage

At `0ee8c72` under QEMU 11.1.1 Cortex-A72 TCG, 12 normal runs covered 1/2/4 CPUs, both profiles and both console states. They required repeated alternating turns and actual counter changes, peer overlap, verified full frames, yield and bad-number results, exit, empty-root idle and terminal acknowledgement. IAR, level, EOI and EL origins were independently counted. Panic and exception rejection covered the same twelve configurations each. Eight other private controls ran in both profiles. The cutoff case verifies the initiating peer separately from an observing primary. R1 added ordered masked WFI observations before and after remote publication, duplicate wake rejection and real returns from three blocked yields. The last action exits with 42. Disabling the final timer leaves CPU 0 asleep. A withheld report leaves the set incomplete. The panic probe spans injection and handler. The EL0 fault has its own PC and ESR. Multi-core cases require every peer to progress. Missing table and window return NoCurrentTask. The simulated no-ack path rejects a damaged frame. A conflicting window without a table stops before first entry. A real empty IAR is separately observed during setup.

| Tested image | ELF SHA-256 |
|---|---|
| debug-preempt | `6b02ad6399e1250d918338d08e2c7d4aa074b35d220fb429297b4742849f022f` |
| debug-preempt-console | `372203556b14ec2b6492acf4b53090b2faaafdd2772b01e8a8fba5039f2acfba` |
| release-preempt | `222415266c87448e9fe60b9ff78f3a2cd35685837a665c17e38386cc3e4821b6` |
| release-preempt-console | `7f5c261d407d2e8da395d27ae65cfdecf5d6077189abbd773997c3ccbbd65128` |

All four .text sections matched stock and stack-metadata builds. Maximum bytes including the reservation on each path were run_ready 4,304, timer_entry 2,624, svc_entry 2,992, idle_check 2,528. Minimum margin after the guard was 12,064 bytes. These bounds apply to the tested build inputs.

T-067 ran separately through the actual cooperative loader, table, walker and SVC. In both profiles, a readable USER page outside the window, an unmapped second page after a printable 256-byte prefix and a supervisor-only page returned FaultAddress with no UART bytes. Disabled calls returned BadSyscallNumber. The dropped send handle returned StaleHandle. All rejection payloads were zero. The identical transfer through a live handle then enqueued and both cooperative labels survived. Host direct dispatcher tests verified notification, QueueFull, retained ownership, delivery and retry. Host and Miri tests covered both feature states. Cooperative, perf, private binding and interrupt controls, synthetic smoke mutations, lint, links and footprint checks passed.

## Documentation

Updated scheduler, boot, exception, IPC, memory and security contracts plus CI and QEMU reproduction guides. T-067 is a dated follow-up to approved B.2 history. The setup function name correction is append-only.

## Integration

[ADR-0044](../../../decisions/0044-review-evidence-retention.md) archive `../Tyrne-review-evidence/2026-12-12-phase-c/preempt-0ee8c72.tar.gz` has SHA-256 `4ffaeee82863fe960c7f9c6bc54b87d4df7baf03a518b13f53fc353c14dd45fd`. Fresh extraction checked 264 payloads. The exact source, images, stack evidence, traces and commands are retained. Shared IPC requires a separate C4 decision.

## Verdict

**Approve** this corrected T-082 scope. Maintainer integration review remains separate.
