# Code review 2026-12-12 — C2 core-local ownership

- **Change:** [T-080](../../tasks/phase-c/T-080-establish-per-core-task-ownership.md) under [ADR-0051](../../../decisions/0051-pinned-core-state.md). R1 at `2a4af80` with verification of `4c5f922`. R2 at `f6bbb84` with corrections verified through `e185b02`. The base is `6be306f`.
- **Reviewer:** local_r1_code and fresh local_r2_code, supported by local_r1_evidence and local_r2_evidence.
- **Risk class:** Security-sensitive. [Separate security review](../security-reviews/2026-12-12-phase-c-local.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0038 and 0039 plus revised existing sites](../../../audits/unsafe-log.md).

## Correctness

R1 found that valid-looking stale registrations could reach IPC and that same-AS handoffs could miss live arena checks. Both bridges now validate before mutation. The BSP checks live Task and AS generations on every handoff. Boot and perf reject physical root aliases even through distinct wrappers, retain mapped VA zero as a valid entry and enforce exclusive user table ownership. Perf reports its checked one-core membership.

R2 requested corrected activation and DAIF descriptions, a complete writer inventory and source-specific unsafe amendments. The linked checker accounts for every decoded TTBR0 write, including the optional range teardown. Separate controls reject extra writers, wrong operands and missing order. A recycled Task generation on a retained slot cannot replace the old identity or enter the FIFO.

## Style

The selected slot supplies a copied `DispatchTarget` to a one-shot callback. The BSP keeps independent live arena and hardware checks without reacquiring the scheduler. The checker archives the exact Git tree for private builds. A staged tree differing from HEAD is identified separately.

## Test coverage

Clean `e185b02` passed format, host, kernel and userland Clippy, range and perf Clippy, both console configurations of host tests and Miri excluding the BSP, and all eight synchronous stack analyses with at least 2,032 bytes margin. QEMU 11.1.1 TCG ran four one-core smokes, 16 ordinary 1/2/3/4 CPU guests with both console settings and both profiles, two one-core EL2 boots and ten negative admission cases. The linked SVC checks, same-VA A/B/A range control, empty-root denial and four perf variants passed. Parser, CLI and smoke controls comprise nine observer tests, 75 argument cases, 52 synthetic smoke cases and three real smoke mutations.

Eight private guests cover both profiles. A yielding task resumes after a kernel handoff. The fixture checks the defined status register only. An early harness version assumed a second defined output and timed out. A wrong root and conflicting table borrow each reach a masked park with no exception return. The conflict control holds the endpoint and queue read borrows so premature mutation would panic. The failed stack map verifies an installed image leaf, both leaves absent after rollback, one reclaimed leaf, removed capability, retained AS and four retained table frames before terminal panic. No later task dispatch follows.

## Documentation

[Boot](../../../architecture/boot.md), [scheduler](../../../architecture/scheduler.md), [memory](../../../architecture/memory-management.md) and [security](../../../architecture/security-model.md) describe the C2 boundary. Documentation and footprint checks passed.

## Integration

Alternating 20 paired release TCG runs against the C1 measurement image produced medians of SVC 872.5 → 912.5 ns (+4.6%), cooperative switch 120 → 182 ns (+51.7%), IPC cycle 381 → 531 ns (+39.4%). The independent checks add work on every IPC handoff. A previous implementation reborrowed the scheduler and reread affinity, measuring 212 ns per switch in the `4c5f922` run. Keep the checked path. These figures measure an emulated one-core cooperative image only. They establish no hardware or SMP latency bound.

[ADR-0044](../../../decisions/0044-review-evidence-retention.md) evidence under `../Tyrne-review-evidence/2026-12-12-phase-c/` includes `local-e185b02.tar.gz`, SHA-256 `2ac40683473032383ebb07c31fa9a747649a3b633b0419b970e82f0b2269f89c`, with 243 verified payloads after fresh extraction. The manifest binds the guest logs to ELF hashes, tool versions and commands. Earlier runs are separate. `local-4c5f922.tar.gz` has SHA-256 `56aba6bb1186cf6a41648e5316b4b3600d8aff4e0b5174628cac9e136eca6d90` and `local-f6bbb84.tar.gz` has SHA-256 `cb5093c24c5e50a9a0f12c9c7fa8768359086d4c28070847f10fc77af6054e73`. Hosted CI remains an integration gate.

## Verdict

**Approve** this corrected C2 ownership scope. Maintainer integration review remains separate.
