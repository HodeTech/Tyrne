# Security review 2026-12-12 — Phase C preflight

- **Change:** existing Phase C plan at `72875ee87adfa262c99b01e46934fdaf5f97c24d`; source corroboration through `82333e60db4f3ca21ca4707476f5db54e735ee3d` on development.
- **Reviewer:** Codex, a single agent; no maintainer or independent approval represented.
- **Separation from code review:** no ordinary code change is proposed. After the planning/source consistency pass, this pass restarted from the security checklist and traced authority, backing and failure interleavings separately.
- **Unsafe audit cross-reference:** no unsafe code changed. Read the contracts for UNSAFE-2026-0008/0010/0013/0014/0019–0021/0023–0027/0029–0032 and ADR-0047/0048; their single-core verification is not an SMP proof.

This is an advisory design-readiness review, separate from B.2's implementation reviews and the maintainer's PR decision. Finding details and source links are in the [preflight business review](../business-reviews/2026-12-12-phase-c-preflight.md#what-we-learned).

## 1. Capability correctness

- **OK — required/narrowest authority:** retain the v1 object/right checks and bound self-control; concurrency creates no new ambient grant.
- **Flagged — check before effects:** PC-08 requires authorization, capacity and endpoint/scheduler commit to share a protected linearization boundary.
- **Flagged — move-only transfer:** PC-08's old QueueFull replacement can discard a taken capability; require preserved authority on every failed commit and retry.
- **OK — duplication:** existing explicit DUPLICATE policy remains; no new duplication API is proposed.
- **Flagged — atomic revocation:** shared-table access needs exclusion before concurrent use; cross-table revocation remains Deferred ADR-0023 and must reopen at its actual delegation trigger, not merely because C begins.

## 2. Trust boundaries

- **Flagged — userspace input validation:** PC-08 requires a stable Task-generation/table/window/AS binding throughout dispatch; one tuple read alone is insufficient.
- **Flagged — user pointers:** PC-05 requires live initialized backing, compatible borrows and stable mappings across the entire access, including direct-map copies.
- **OK — lengths:** retain full-range and normal USER/WRITE checks, DEVICE rejection and the 4,096-byte authorized console cap from B.2.
- **OK — message interpretation:** keep typed ABI register decoding; payload label/words remain opaque and unauthenticated. No badge or parser change is implied.
- **Flagged — cross-task authority:** PC-08/11 require identity-bound wait/cancel/wake and retirement before reuse. A co-holder's RECV right is not proof of waiter identity.

## 3. Memory safety

- **N/A — new unsafe annotations:** this review edits no runtime operation; future implementation still needs justified unsafe, audit amendments and ordinary/separate security review.
- **Flagged — all caller contracts:** PC-01/02 require full StaticCell replacement and PMM/AS/loader ownership, including perf and fallback configurations. An atomic bit is not exclusive frame ownership.
- **Flagged — initialization:** PC-03/07 require secondary stack/state publication, full register initialization and initialized IRQ storage before complete Rust frame borrows.
- **Flagged — use-after-free:** PC-05/11 require pending copies, suspended contexts, queue entries and invalidation to finish before frame/root/slot reuse.
- **Flagged — aliasing:** PC-01/07/08 require guards/references to end before switching and exclude IRQ reentry while a conflicting interrupted borrow is live. Moving a guard to another core must be impossible.

## 4. Kernel-mode discipline

- **OK — ISR allocation:** preserve the no-allocation constraint; a future test harness does not authorize a kernel heap or dependency.
- **Flagged — bounded waits:** PC-03/09/10 require bounded rendezvous, missing-core timeout, explicit panic quiescence and WFI wake evidence. Local DAIF masking does not stop peers.
- **Flagged — critical sections:** PC-01/02 require lock ordering, IRQ-safe acquisition and no lock/borrow held across a switch; bounded user copies still need a latency budget.
- **Flagged — panic:** PC-08 replaces the unsafe IPC suggestion with transaction semantics. PC-09 must define stopping shared mutation before C4's IPI exists.
- **OK — exhaustion errors:** retain typed capacity/allocation errors and original failure; PC-02/11 add concurrency and lifecycle failure verification rather than suppressing errors.

## 5. Cryptography

- **N/A — primitives, keys, comparisons, randomness and nonce handling:** no cryptographic implementation or protocol is introduced. Evidence digests identify bytes; they do not authenticate boot.

## 6. Secrets and logging

- **Flagged — diagnostics:** PC-09/10 require per-core attribution with no capability bits or transient register disclosure; panic diagnostics cannot require a lock possibly held by the failed path.
- **OK — Debug policy:** existing redaction requirements remain. No new Debug implementation or secret-bearing type is proposed.

## 7. Dependencies

- **N/A — addition/audit category/cargo-vet changes:** documentation and Draft task creation add no external crate, model checker or toolchain. Any future loom-like approach needs add-dependency and the existing supply-chain gates before adoption.

## 8. Threat-model impact

- **Flagged — current model:** PC-03/05/07/08/09/11 replace single-core assumptions at their first exposure, rather than claiming the existing trusted hello proves safe SMP.
- **OK — scope:** full fault supervision stays in E, Pi hardware evidence in D, and kernel section permissions in reserved ADR-0034. C must make an explicit exposure decision and implement sufficient safeguards earlier if its workload crosses those boundaries.
- **Flagged — evidence:** PC-10/12 distinguish exact guest behavior from host models, parser controls, old coverage and PR publication. T-067's missing combined real-EL0 rejection coverage remains owned and visible; planning cannot waive B.2 closure.

## Verdict

**Changes requested — planning baseline.** Resolve PC-01–PC-13 in the phase/task instructions before implementation. The findings do not reopen B.2's runtime review or approve a particular synchronization, boot or MMU implementation. No PR review comment was posted: this maintainer request concerns local planning, and no publication action was requested.


## Correction verification — 2026-12-12

The initial planning findings are addressed by the corrected [phase exposure gates](../../../roadmap/phases/phase-c.md#execution-order-and-exposure-gates), [historical-action dispositions](../../../roadmap/phases/phase-c.md#current-dispositions-of-historical-actions--2026-12-12) and [nine Draft task contracts](../../tasks/phase-c/README.md). The [business disposition table](../business-reviews/2026-12-12-phase-c-preflight.md#correction-disposition--2026-12-12) maps every PC finding to its owner. Rechecking authority, backing lifetime, first-IRQ context and failure ordering found no remaining instruction in the current contracts to bypass those gates.

**Final advisory disposition: planning findings corrected; implementation security approval remains future work.** This is a single-agent consistency/security pass. Actual C implementation still requires Accepted decisions, unsafe audit reconciliation, ordinary review and separate security review at each exposure. No additional runtime evidence, independent approval or maintainer acceptance is claimed. B.2 and T-067 retain their actual authorized evidence/closure conditions.

**Checklist recheck (2026-12-12).** See the [itemized scope and dispositions](../../reports/2026-12-12-phase-c-checklist.md#advisory-preflight). The original preflight was a single-agent advisory pass.
