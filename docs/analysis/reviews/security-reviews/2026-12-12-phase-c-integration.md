# Security review 2026-12-12 — Phase C integration

- **Change:** [T-085](../../tasks/phase-c/T-085-verify-phase-c-integration.md) integrates T-077 through T-084 on `35bd4e610b34194a928a155ecab2bee84c5cc20f`. The tooling recheck at `41d1697` kept that production source unchanged.
- **Reviewer:** integration_r1_security at `4cb5913`, rechecked at `35bd4e6`. Fresh integration_r2_security at `35bd4e6`. [Ordinary review](../code-reviews/2026-12-12-phase-c-integration.md).
- **Risk class:** Security-sensitive. Scope limited to the in-tree, fixed QEMU workloads.
- **Unsafe audit cross-reference:** [UNSAFE-2026-0001 through 0049](../../../audits/unsafe-log.md) and [source reconciliation](../../reports/2026-12-12-phase-c-verification.md#stack-audit-and-design-checks).

## 1. Capability correctness

The [C2 binding](2026-12-12-phase-c-local.md) matches the task generation, installed root, arena and table identity. Missing authority receives an empty fallback only after execution checks. The [C4 pair](2026-12-12-phase-c-remote.md) uses fixed nondelegable channel grants. An endpoint owner includes CPU and task generation. Queue publication and grant transfer commit together under one domain guard. Exit seals inbound authority, cancels waiting and quarantines undrained deliveries. A transferred leaf becomes a new local root. Cross-table clawback, slot churn and unconstrained delegation require a lifecycle and revocation decision before adding those operations.

## 2. Trust boundaries

The PSCI conduit, GIC, fixed BSP, embedded code and host monitor are trusted. EL0 words, pointer windows and grant references are validated. The [T-067 replay](2026-12-12-phase-c-preempt.md) covers a mapped leaf outside the window, partial and non-user buffers and stale authority on a live queue. An instruction or authority change requires renewed boundary tests. Bootstrap kernel RAM still has a privileged writable executable alias. Reassess ADR-0034 before general loading, new privileged writes or deployment.

## 3. Memory safety

[Bootstrap ownership](2026-12-12-phase-c-ownership.md) and the [startup gate](2026-12-12-phase-c-startup.md) separate stack admission, local mask discipline and peer exclusion. No table or guard borrow crosses a switch. PMM serialization covers check, allocation, fill, publication and rollback. A failed unmap retains backing. A task root cannot be recycled on exit. The [isolated C5 protocol](2026-12-12-phase-c-memory.md) drains live access including translated pointers before invalidation, completion, detachment and verified reissue. Finite identities are bounded by this workload. Before general reuse require generation exhaustion handling, ownership and explicit stale-reference tests.

## 4. Kernel-mode discipline

[IRQ qualification](2026-12-12-phase-c-irq.md) checks complete state and local token consumption. Every eligible return validates its owner and regime. The private readback controls exercise the common post-release stop route. Neither the rejected comparison nor a terminal observer can resume the client. Masked service finishes before scheduling. A stop request is distinct from the final access acknowledgement. Abort precludes success even after a release. The measured stack bounds cover specific compiled paths. Recalculate after compiler, handler, stack layout or nesting changes. Ordinary panic and terminal stop provide no per-task fault isolation.

## 5. Cryptography

No cryptographic protocol, randomness or verified-boot claim. Artifact hashes compare local bytes and provide no authority over firmware.

## 6. Secrets and logging

Private isolated registrations omit Debug. Boot UART includes privileged PC, SP and translation addresses in all ordinary profiles. Only the EL0 console syscall requires opt-in. Retain monitor and trace access on trusted hosts. Do not expose these diagnostics as a service. A missed observation fails verification.

## 7. Dependencies

No new production dependency or proprietary binary. The hosted runner and hardware remain independent validation environments.

## 8. Threat-model impact

The [security model](../../../architecture/security-model.md) and [project limits](../../../../SECURITY.md) now cover real concurrent fixed users. Broader physical memory access needs rights and backing provenance beyond today's trusted kind checks. A service boundary requires supervision, quotas, cleanup and a fresh authority review. Pi needs physical translation, trap and coherency evidence under [D8](../../reports/2026-12-12-phase-c-verification.md#hardware-handoff).

## Verdict

**Approve** the local fixed-workload scope. R1 requested changes to registration formatting and the scope of the rollback and console claims. The R1 reviewers withdrew an initial concern about the readback stop path after following `cpu::park` and checking the private guests. Common routing already covered all released run images. The correction removed duplicate dispatch, omitted registration formatting and clarified failed removal, boot diagnostics and the fixed SMP boundary.

Fresh R2 approved the reviewed source and the tooling recheck at `41d1697`. CPU 0 stays masked while the peer issues its reverse probe. Every actual IAR still requires the original full EOIR. The delayed probe has no acknowledgement before park. CPU 1 completes the forward probe, disables its timer and wakes on the exact stop token. Management identities remain relative to one retained store. The owner must bind identities to the issuing domain before supporting multiple stores or domain restart.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#phase-c-integration). Production source is pinned to `35bd4e6` and the focused tooling recheck to `41d1697`.

**PR 51 delta scope (2026-12-12).** The subsequent corrective rounds reached executable source `b95bf3f` and reviewed the pinned CPU and local GIC-bank timer update contract separately. The original integration verdict above remains bound to `35bd4e6`, with the focused tooling recheck at `41d1697`. [Corrective review and scope](../../reports/2026-12-12-pr51-recheck.md#independent-review-record) and [ADR-0056 timer evidence](../../../decisions/0056-pinned-timer-handles.md#verification-mapping)

## Second corrective review, 2026-12-12

The [review history and measurements](../../reports/2026-12-12-pr51-second-review.md) bind the latest local result to `ff81d4f5bcef4ec37104597507031d8abfa8c1ef`. The [source-bound matrix](../../reports/2026-12-12-phase-c-checklist.md#second-corrective-candidate) records 25 OK, seven N/A and K5 flagged. The reviewers checked the declarations introduced by the PR and agreed with the documented caller, ownership and assembly obligations after correction. The raw local evidence stays private under the scoped recovery exception. The workflow-only lint tool is outside guest binaries. K5 requires a new disposition before dynamic admission or recovery.
