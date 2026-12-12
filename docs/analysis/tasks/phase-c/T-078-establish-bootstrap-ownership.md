# T-078 — Establish bootstrap ownership

- **Phase:** C
- **Milestone:** C1
- **Status:** Draft
- **Created:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-077](T-077-decide-secondary-start-contract.md)
- **Informs:** [T-079](T-079-start-secondary-cores.md)
- **ADRs required:** [ADR-C1-secondary-core-start](../../../roadmap/phases/phase-c.md#adr-c1-secondary-core-start) (stable planned identity; file and obtain Acceptance before dependent implementation)

---

## User story

As the secondary-start path, I want initialized shared boot objects to have enforced owners, so that bringing a peer online cannot create concurrent exclusive references or duplicate frame ownership.

## Context

The current StaticCell and PMM proofs rely on a masked, single-core environment. C1 needs a minimal ownership foundation before CPU_ON; C2 will extend it to tasks and syscalls. Atomic bitmap updates alone do not protect allocation metadata, initialization or publication.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. This is a planning draft: [ADR-0040](../../../decisions/0040-phase-b2-consolidation-bridge.md) keeps C gated until T-075's authorized closure. After B.2, ordinary dependency completion applies unless [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) is Accepted. ADR-0045 covers B.2 only.

## Acceptance criteria

- [ ] The C1 ADR is Accepted before implementation; implement its complete bootstrap inventory and initialization order, including ordinary, fallback, panic and perf paths, with no unchecked cross-core mutable StaticCell access.
- [ ] Serialize or prove the full PMM claim/free protocol: unique claims, scan/hint/counters, reserved ranges, zeroing and publication, exhaustion and lifetime before reuse. Host concurrent tests verify no duplicate live frame and metadata consistency, including wrap-around.
- [ ] Share bootstrap page tables immutably or serialize edits by physical root, including copies of a BSP address-space handle. Check shared child tables across distinct roots. Ensure publication and compiler/hardware ordering are explicit. Core stacks and bootstrap tables cannot be returned by PMM allocation.
- [ ] Reusable ownership/lock/accessor logic is host-testable and exercised under Miri. Define IRQ-safe acquisition and core-affine mask restoration without breaking Cpu object safety or allowing guards/shared exclusive references to span a task switch.
- [ ] A one-core regression checks ordinary boot, SVC behavior and applicable debug/release/feature/perf builds against T-077's baseline; no peer dispatch is enabled by this task.
- [ ] Update safety contracts, architecture references and affected audit entries with the implemented access rules, supported failure paths and remaining C2 work.

## Out of scope

CPU_ON, remote task/syscall access, a general scheduler lock design, lock-free optimization without a complete proof, or new external dependencies.

## Approach

Implement the smallest C1 ownership foundation selected by the ADR, keeping primary initialization separate from publication. Exercise the reusable algorithm under controlled host interleavings before hardware consumers. Leave later object access disabled until T-080.

## Definition of done

- [ ] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [ ] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [ ] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [ ] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [ ] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-01/02/05/09. A host interleaving test does not verify architectural barriers or context-switch assembly; guest and linked checks remain with the relevant consumers.

No numeric ADR is reserved by this draft. [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
