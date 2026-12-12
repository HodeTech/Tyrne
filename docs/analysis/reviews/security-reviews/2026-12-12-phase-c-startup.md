# Security review 2026-12-12 — C1 secondary startup

- **Change:** [T-079](../../tasks/phase-c/T-079-start-secondary-cores.md), `eb8b932..58cb8d1`.
- **Reviewer:** start_r1_security at `1870b50`, `1044a7f` and `a294bb9`. Fresh start_r2_security at `1e40745` with verification through `58cb8d1`.
- **Separation:** Separate from [ordinary code and evidence review](../code-reviews/2026-12-12-phase-c-startup.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0036 and 0037 plus amendments](../../../audits/unsafe-log.md).

## 1. Capability correctness

OK. CPU 0 exclusively selects a checked physical entry and present target. No new user authority or capability transfer.

## 2. Trust boundaries

OK for the stated QEMU TCG contract. Validate EL, token, full affinity, configured range, GIC target, translation and masked state. A bad token stays stackless. Independent affinity, QMP and trace evidence cover power, park and the absence of dispatch.

## 3. Memory safety

R1 required complete layout assertions. All four field offsets, width, stride, count, size and alignment are pinned. Acquire before indexing and a unique claim precede stack installation. A release tail publishes initialized records and performs no subsequent stack access.

## 4. Kernel-mode discipline

R1 reproduced unbounded store-exclusive retries in both profiles. The corrected [decision](../../../decisions/0050-qemu-secondary-start.md) makes rejection monotone. A final acquire decides admission. Polls and retries have explicit bounds. The independent emulator deadline also covers a firmware hang. Terminal WFE parks intentionally have no return.

R2 independently verified the linked sequence, the assembly ABI clarification and rejection of standalone fault diagnostics. The retained negative and positive runs matched the reviewed executables.

## 5. Cryptography

N/A. No cryptographic operations.

## 6. Secrets and logging

OK for diagnostic QEMU. Only CPU 0 logs boot addresses and fixed diagnostics. No user access to power management or new secret handling.

## 7. Dependencies

N/A. No new library or firmware dependency.

## 8. Threat-model impact

C1 trusts PSCI, emulated coherent RAM and the fixed configuration. Only CPU 0 runs tasks. The checks do not qualify physical cache maintenance, external images or unmasked asynchronous execution.

## Verdict

**Approve** this corrected C1 scope. Maintainer approval remains separate.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#c1-secondary-startup).
