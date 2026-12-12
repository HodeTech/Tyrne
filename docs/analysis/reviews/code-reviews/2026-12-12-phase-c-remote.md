# Code review 2026-12-12 — C4 pinned cross-core IPC

- **Change:** [T-083](../../tasks/phase-c/T-083-implement-cross-core-ipc.md) under [ADR-0053](../../../decisions/0053-cross-core-ipc.md). R1 reviewed `9f90c5d` and rechecked `cae5940`. Independent R2 reviewed the cumulative change from `2c2c93f` through `cae5940`. Verification through `984c5d4`.
- **Reviewer:** remote_r1_code and fresh remote_r2_code, supported by remote_r1_evidence and remote_r2_evidence.
- **Risk class:** Security-sensitive. [Separate security review](../security-reviews/2026-12-12-phase-c-remote.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0045 and 0046 plus amended 0019, 0021, 0035 and 0040 through 0044](../../../audits/unsafe-log.md).

## Correctness

R1 separated unconditional receiver sealing from workload success, checked sticky stop at the last Busy and strengthened real contention and first-wake evidence. The initial exact-tree run stopped an active negative-control sender between timer IAR and EOI. Its replacement samples after four completed sender timer interrupts under masks. The required full pairing is unchanged. The late control injects only after observing stop. Both profiles passed three repetitions of nine private cases on staged code. The exact-source suite below is the release evidence.

R2 required notify-dependent polling in the deterministic model, restricted QMP deadline output, clear audit attribution and a distinct empty-IAR result. The corrected test includes both withheld and stale SGIs after the final recheck. Timeout messages retain only CPU ID, PC, SP when available and PSTATE. Work and probe during setup fail after exact EOI. An authenticated stop still takes the observer path. Separate rechecks approved these corrections. Private WFI capture remains sensitive to host sampling latency.

## Style

Unchanged EL0 wire format. A transfer-only Task root moves in a closed pair of boot grants. Voluntary yield can defer only a waiting owner and keeps a one-tick fallback. A checked version describes work independently of coalesced signals. The endpoint lock covers only local authority and bounded commits. It excludes IPI sends, switches, logging and peer waits. Private handshakes are confined to disposable exported sources. No production branch depends on the proof selector.

## Test coverage

At `984c5d4` QEMU 11.1.1 TCG Cortex-A72 exercised 28 normal cases. One local, three two-CPU and three four-CPU runs in debug and release with each console setting required actual user messages in both directions and a busy EL0 work IRQ in each repeated group. Each accepted run checks typed channel rejection, ticket movement to fresh roots, returned payloads and no-transfer replies. Bank traces retain complete SGI source bits including repeated probe IDs. The transport check compares the SGIR writes, IAR reads and EOI tokens including a spurious empty read. Mutated EOI and terminal observations must be rejected.

Ten private cases ran in each profile with the console off. WFI before publication, first work EOI and binding-specific resume are separate observations. A synthetic timer-first ordering fails. Suppressing work after the same commit leaves the receiver asleep. Healthy contention forces the real SVC to retry Busy and commit once. Early retirement during Pending returns StaleHandle to a subsequent sender and preserves its offer. Four-CPU panic holds the domain and forces an observer through the cutoff. A breakpoint after commit precedes the work write. Both require a timer-independent stop on CPU 1. Withholding the stop write leaves it asleep. A late failure defeats a complete acknowledgement set. Suppressing one acknowledgement independently prevents success. A real work SGI before the first peer IAR is completed and rejected with both owners stopped before EL0.

| Tested image | ELF SHA-256 |
|---|---|
| debug-remote | `0e85688096f69ed601513c17f5b9a5dcfb8c6c5fe92f843a53171e31fe726d4f` |
| debug-remote-console | `8f2251602f2cdf4688a3c571d6c0ea2bd242cf015027b8cf2ec20ea263f94d5a` |
| release-remote | `71f9deb62ea4e4362d3718b9ab0fcdb54ba4aee62127893b62831c5d5928bf1f` |
| release-remote-console | `dd9c685b9895327cdfcc3c27bdffc49cb9fb6b6b00f4c493c0e73e65b683d283` |

Tested, stock and stack-metadata text matched. Maximum path sizes in bytes including reservation were run_ready 4,304, timer_entry 2,640, svc_entry 3,520, idle_check 2,560. Minimum margin after the guard was 12,064 bytes. Host and Miri covered queue, version and ready-set interleavings, retirement against send, receiver capacity, transfer errors, stale identity and target validation. Cooperative, perf, preemptive, EL0 boundary, asynchronous qualification, private binding, negative, lint, docs and footprint gates passed.

## Documentation

Updated IPC, HAL, scheduler, exception and security contracts, guest and CI guides, queue exclusion comments, GIC constructor and audit records. The trusted grant assessment preserves the ADR-0023 and ADR-0034 triggers.

## Integration

[ADR-0044](../../../decisions/0044-review-evidence-retention.md) archive `../Tyrne-review-evidence/2026-12-12-phase-c/remote-984c5d4.tar.gz` has SHA-256 `64e9a408965a6007a137f71a1510cf6687f5c17873d58c3f63b48416c54d4a70`. Fresh extraction checked 293 payloads. The result is limited to these QEMU inputs. The external deadline and successful guest observations do not guarantee hosted runner latency.

## Verdict

**Approve** this corrected T-083 scope. Maintainer integration review remains separate.
