# T-079 — Start secondary cores

- **Phase:** C
- **Milestone:** C1
- **Status:** Draft
- **Created:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-078](T-078-establish-bootstrap-ownership.md)
- **Informs:** [T-080](T-080-establish-per-core-task-ownership.md)
- **ADRs required:** [ADR-C1-secondary-core-start](../../../roadmap/phases/phase-c.md#adr-c1-secondary-core-start) (stable planned identity; file and obtain Acceptance before dependent implementation)

---

## User story

As the boot coordinator, I want configured cores to reach a unique bounded Rust rendezvous, so that later per-core work starts from verified stacks, identities and translation state.

## Context

The primary reset path initializes BSS, tables and the primary stack. Re-entering it on a secondary would violate ownership. The PSCI entry is a physical address with a defined incoming state, not a high virtual Rust function pointer; a returned CPU_ON success does not establish readiness.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. This is a planning draft: [ADR-0040](../../../decisions/0040-phase-b2-consolidation-bridge.md) keeps C gated until T-075's authorized closure. After B.2, ordinary dependency completion applies unless [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) is Accepted. ADR-0045 covers B.2 only.

## Acceptance criteria

- [ ] Implement the Accepted C1 entry protocol: preserve the context token, mask DAIF before shared access, select a distinct reserved aligned stack, normalize EL/FP/VBAR/translation state and enter the high continuation without reinitializing primary BSS or tables.
- [ ] Validate full affinity, dense index, configured bounds and unique readiness before shared indexing. Publish the ready state with the selected ordering and reject invalid/duplicate identity and start requests.
- [ ] Split one-time GIC distributor setup from per-core banked SGI/PPI configuration and CPU-interface setup. Sources remain masked until a valid handler contract exists; all secondaries stop at rendezvous/park.
- [ ] Actual QEMU 1/2/4-core runs account for every configured core and record identity, stack range, EL and translation state without relying on atomic multi-byte UART output.
- [ ] PSCI unsupported/error/already-on cases and missing/duplicate rendezvous have tested, bounded failure outcomes; failure prevents scheduler dispatch and preserves the specified park state. Distinguish a successful bounded park from launch failure, unrelated early exit or incomplete evidence. Label parser-only and argv-only tests separately.
- [ ] One-core debug/release and applicable feature/perf gates pass; source and ELF identities accompany the boot evidence. Update boot/HAL architecture and unsafe audits, and complete the C1 milestone review before C2 starts.

## Out of scope

Interrupt-driven scheduling, secondary capability/IPC access, CPU hotplug, migration or Pi hardware startup.

## Approach

Implement the physical entry stub and high continuation against T-078's ownership boundary. Keep the first observable milestone limited to rendezvous and validated parking; use primary aggregation for per-core results and independent rejection controls.

## Definition of done

- [ ] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [ ] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [ ] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [ ] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [ ] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-03/06/09/10. Do not infer core entry from --smp cardinality, WFE from PSCI OFF, or ready publication from a successful firmware call.

No numeric ADR is reserved by this draft. [ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
