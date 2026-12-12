# T-079 — Start secondary cores

- **Phase:** C
- **Milestone:** C1
- **Status:** Done
- **Created:** 2026-12-12
- **date_done:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-078](T-078-establish-bootstrap-ownership.md)
- **Informs:** [T-080](T-080-establish-per-core-task-ownership.md)
- **ADRs required:** [ADR-C1-secondary-core-start](../../../roadmap/phases/phase-c.md#adr-c1-secondary-core-start) filed as [ADR-0050](../../../decisions/0050-qemu-secondary-start.md), requiring Acceptance before dependent implementation

---

## User story

As the boot coordinator, I want configured cores to reach a unique bounded Rust rendezvous, so that later per-core work starts from verified stacks, identities and translation state.

## Context

The primary reset path initializes BSS, tables and the primary stack. Re-entering it on a secondary would violate ownership. The PSCI entry is a physical address with a defined incoming state, not a high virtual Rust function pointer; a returned CPU_ON success does not establish readiness.

The [phase plan](../../../roadmap/phases/phase-c.md) and [preflight review](../../reviews/business-reviews/2026-12-12-phase-c-preflight.md) define the exposure gates. [T-075](../phase-b2/T-075-phase-b2-closure.md) records authorized B.2 closure. [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md) governs local execution. The maintainer retains final review and completion authority.

## Acceptance criteria

- [x] Implement the Accepted C1 entry protocol: preserve the context token, mask DAIF before shared access, select a distinct reserved aligned stack, normalize EL/FP/VBAR/translation state and enter the high continuation without reinitializing primary BSS or tables.
- [x] Validate full affinity, dense index, configured bounds and unique readiness before shared indexing. Publish the ready state with the selected ordering and reject invalid/duplicate identity and start requests.
- [x] Split one-time GIC distributor setup from per-core banked SGI/PPI configuration and CPU-interface setup. Sources remain masked until a valid handler contract exists; all secondaries stop at rendezvous/park.
- [x] Actual QEMU 1/2/4-core runs account for every configured core and record identity, stack range, EL and translation state without relying on atomic multi-byte UART output.
- [x] PSCI unsupported/error/already-on cases and missing/duplicate rendezvous have tested, bounded failure outcomes; failure prevents scheduler dispatch and preserves the specified park state. Distinguish a successful bounded park from launch failure, unrelated early exit or incomplete evidence. Label parser-only and argv-only tests separately.
- [x] One-core debug/release and applicable feature/perf gates pass; source and ELF identities accompany the boot evidence. Update boot/HAL architecture and unsafe audits, and complete the C1 milestone review before C2 starts.

## Out of scope

Interrupt-driven scheduling, secondary capability/IPC access, CPU hotplug, migration or Pi hardware startup.

## Approach

Implement the physical entry stub and high continuation against T-078's ownership boundary. Keep the first observable milestone limited to rendezvous and validated parking; use primary aggregation for per-core results and independent rejection controls.

## Definition of done

- [x] Relative links, task/index/ledger cross-references and `python3 tools/check-docs.py` pass.
- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` and affected userland clippy pass; host tests and the task-specific guest/Miri checks pass.
- [x] Any unsafe/assembly change follows [unsafe-policy.md](../../../standards/unsafe-policy.md), updates the [audit log](../../../audits/unsafe-log.md), and completes ordinary and separate security review before dependency completion.
- [x] The recorded evidence and review are attributable to the actual source; no placeholder results or unapproved Done status.
- [x] Commit follows [commit-style.md](../../../standards/commit-style.md) with applicable ADR/audit/security trailers; task reaches In Review and current.md records the real selected work.

## Design notes

PC-03/06/09/10. Do not infer core entry from --smp cardinality, WFE from PSCI OFF, or ready publication from a successful firmware call.

[ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) governs filing identity; required separate lifecycle/exposure decisions must be Accepted before their implementation.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex (AI agent) | Opened as Draft during the maintainer-requested Phase C preflight; no milestone opened or runtime verification claimed. |
| 2026-12-12 | Codex and two independent rounds | [Implementation, guest evidence and corrections](../../reviews/code-reviews/2026-12-12-phase-c-startup.md), [security](../../reviews/security-reviews/2026-12-12-phase-c-startup.md) and [C1 review](../../reviews/business-reviews/2026-12-12-phase-c1.md). In Review pending maintainer integration. |
| 2026-12-12 | Codex, after maintainer authorization | Done after the [independent approval review](../../reports/2026-12-12-pr51-approval.md) and [PR 51 merge and first-main checks](../../reports/2026-12-12-pr51-merged-source.md) at `c9f97e2`. |

## PR 51 clarification, 2026-12-12

C1 recording and observer commits are indexed under the [dated trailer mapping](../../reports/2026-12-12-pr51-recheck.md#historical-trailers).
