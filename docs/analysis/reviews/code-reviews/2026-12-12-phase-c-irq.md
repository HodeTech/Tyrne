# Code review 2026-12-12 — C3 interrupt qualification

- **Change:** [T-081](../../tasks/phase-c/T-081-verify-asynchronous-interrupt-context.md) under [ADR-0052](../../../decisions/0052-pinned-preemption.md). R1 reviewed `69605fb` and verified `d8b9fd2`. R2 independently reviewed the cumulative changes from `a70d0f8` through `d8b9fd2` and verified `e89fba5`.
- **Reviewer:** irq_r1_code and fresh irq_r2_code, supported by irq_r1_evidence and irq_r2_evidence.
- **Risk class:** Security-sensitive. [Separate security review](../security-reviews/2026-12-12-phase-c-irq.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0040 through 0042 plus the amended legacy sites](../../../audits/unsafe-log.md).

## Correctness

The previous partial IRQ trampoline was retired. The separate high vectors preserve 832 initialized bytes, including untouched GPRs, FP state and user thread IDs. The privileged thread ID is verified and never restored from the frame. The masked entry tail installs a private SP before publishing setup readiness. Each CPU samples EL1 four times. CPU 0 also takes four EL0 interrupts using an actual sealed task root. The stackless pulse must make progress across each interval. A host scheduling gap can allow consecutive expirations without an intervening instruction.

R1 caught readiness on the bootstrap stack, hard-coded loader geometry, address-only issuer checks, a false fake acknowledgement and incomplete evidence of banked completion. Corrections use loader results and distinct RX/RW backing, a typed nonzero-sized borrowed controller and the same service branch for an actual empty IAR read. R2 required an expiry observation after collecting the last report and after observing Execute, without moving the sticky cutoff. The deterministic failure injection immediately before that cutoff selects Aborted. The injection after it preserves Execute and prevents entry. The terminal report now branches straight to park.

## Style

The linked checker verifies entry, complete save/restore, SP installation and the two-instruction terminal report. Setup and exit stay outside the IRQ service path. No output or allocation occurs in service. A fixed terminal diagnostic avoids bringing formatted output onto the exception stack.

## Test coverage

At `e89fba5`, 1/2/4 CPUs passed under QEMU 11.1.1 TCG Cortex-A72, debug and release, console off and on. Each run used independent QMP observations, an external deadline and exact per-bank GIC read, source-level and EOIR traces. The initial special acknowledgement exercises service directly with no EOI. No claim of a hardware-injected spurious vector. Four private one-CPU copies trapped on EL0 timer and DAIF writes at the expected PC with the expected syndrome. The checker rejected altered register restores, extra or missing events and EOI, source, mask and canary corruption. An intentional withheld completion trigger reached the guest deadline.

| Tested image | ELF SHA-256 |
|---|---|
| debug-irq | `b7198b4aa97c12db05eea214b44653f001189ca61db2db8bcdc95c9ed27d11a8` |
| debug-irq-console | `de6c2bad52982ed69327ee6920b8316fef166eff486a2b143ca99b7bcd71ca0d` |
| release-irq | `11dd3f3a96b31012879d23b32e9d6c87e38d57b377de019f614f03809aa805bf` |
| release-irq-console | `0ffd0a1471999391cb06d09f4c650a2148417f394e3d2ce43e8661c99bd80f46` |

The four observed text sections matched both stock and stack-metadata rebuilds. Each 16 KiB private stack reserves 16 guard bytes. The largest setup, IRQ and terminal bounds were 1,104, 2,864 and 224 bytes respectively, including reachable post-release panic paths. Minimum IRQ margin was 13,504 bytes. The eight mutually exclusive returning cooperative SVC builds include the 272 + 528 byte spill, with at least 2,032 bytes remaining. R2 added the panic traversal and machine-code comparison, and verified the alternate Cargo target directory with spaces while a stale default artifact existed.

The 16 cooperative 1–4 CPU controls, two EL2 boots, ten negative startups, eight private C2 guests, range and four performance controls also passed. Host tests and Miri ran in both feature configurations. The synthetic smoke cases, real malformed guests, linked SVC checks, format, clippy, documentation and footprint checks passed. ShellCheck and actionlint passed separately. No measured hardware timing claim.

## Documentation

Exception, HAL, security, boot and scheduler documents now identify the two modes and their different stop policies. The QEMU guide records the stronger trace requirement from QEMU 9. Earlier QEMU behavior was checked in upstream source, not by running a second emulator version.

## Integration

[ADR-0044](../../../decisions/0044-review-evidence-retention.md) archive `../Tyrne-review-evidence/2026-12-12-phase-c/irq-e89fba5.tar.gz` has SHA-256 `86e293f5050cd28a2df95c8a264a75a01e8b019aebbdda4eebed6bafbdf6e302`. Fresh extraction verified 227 payloads. It includes the executable source identity, raw traces and images, stack budgets and commands. CI now pairs the IRQ stack analysis with the exercised images. T-082 remains gated on its own authority, idle and stop checks.

## Verdict

**Approve** the corrected isolated T-081 QEMU workload. Maintainer integration review remains separate.
