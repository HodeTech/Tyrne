# T-076 — Correct v1 boot audit tags and IRQ comments

- **Phase:** B.2
- **Milestone:** Track B.2-5
- **Status:** Done
- **date_done:** 2026-12-12
- **Created:** 2026-12-12
- **Author:** Codex (AI agent), under the maintainer's Phase B.2 delegation
- **Dependencies:** [T-069](T-069-unsafe-log-corrections.md), [T-072](T-072-doc-comment-hygiene.md)
- **Informs:** [T-074](T-074-phase-c-readiness-sweep.md), [T-075](T-075-phase-b2-closure.md)
- **ADRs required:** none

## User story

As the maintainer auditing the BSP before Phase C, I want boot storage accesses and IRQ vector comments to use their actual v1 contracts so the concurrency review starts from the correct sources.

## Context

The [Phase C review-derived inventory](../../../roadmap/phases/phase-c.md#review-derived-work-items-2026-07-15-full-repository-review) identifies stale boot publication audit tags and a vector comment that predates B6 EL0 execution. T-069 records the two PL011 constructors and the live bootstrap root accurately. This bounded follow-up corrects the remaining v1 source references while keeping the Phase C synchronization and IRQ design in their existing milestones.

## Acceptance criteria

- [x] Normal and benchmark BSP `StaticCell` accesses that cite the PL011 constructor tag use UNSAFE-2026-0010 instead. Preserve the legitimate early and persistent UART constructor citations and the separate GIC audit reference.
- [x] Vector comments describe the active AArch64 EL0 path and the v1 unhandled IRQ slots. State the Phase C routing dependency where relevant.
- [x] Runtime code and assembly directives remain byte-for-byte identical in source. Verify matching useful load sections for both profiles, prescribed ordinary single-core smoke, and the docs/audit checks.
- [x] The readiness index names this completed v1 documentation work and preserves the separate C1/C2 synchronization and C3 IRQ gates.

## Out of scope

- Static storage or task ownership refactors.
- IRQ routing or delivery changes, new EL0 behavior, and SMP bring-up.

## Approach

Correct each owner tag against the surrounding operation and append the covered boot coordinates to UNSAFE-2026-0010. The same single-core initialization ordering and exclusive startup lifetime justify both boot modes. Update only the affected assembly comments.

## Definition of done

- [x] Formatting, kernel Clippy, docs consistency and bidirectional audit checks pass.
- [x] Ordinary QEMU smoke passes with the expected serial markers and two manually inspected EL0 SVCs.
- [x] Both independent review rounds and corrections are recorded with T-074. Task and live roadmap record In Review.

## Design notes

This pull-forward consumes two v1 documentation findings from the Phase C review inventory. The original 141 Phase B.2 plan items retain their owners and counts.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Delegated readiness decision | Opened under Track B.2-5. Both prerequisite steps have reviewed evidence under ADR-0045. |
| 2026-12-12 | Implementing agent | `eea7369` corrects ten `kernel_main_high` and three `perf_bench::run` tags and updates the AArch32 and unhandled IRQ comments. No executable token or assembly directive changes. The two legitimate PL011 coordinates remain. |
| 2026-12-12 | Independent code and security reviewers | [Both code rounds](../../reviews/code-reviews/2026-12-12-phase-b2-step11.md) and [both security rounds](../../reviews/security-reviews/2026-12-12-phase-b2-step11.md) complete through `f8e8abb`. |

Both archives, `e86aec9` and `eea7369`, built with the same profile and matching hello image. The flat load bytes extracted with `llvm-objcopy -O binary` were identical for all six profile and feature combinations.

| Profile | Feature intent | Shared SHA-256 |
|---|---|---|
| Debug | Default | `5a9b61ff009c9c536f1c68db1c98b5a9c5be5149ad722237c1043d0ddfc4e56a` |
| Debug | Console | `d61c7706e88a1d63dbaaa234a2a4bad1f15b7a00a196edac02269d4311c3a317` |
| Debug | Paired perf and console | `fcbf8e9a9587beab2d67d40df04d5c7da5dd04cac6d87ad167582632d3f238be` |
| Release | Default | `30b49837648a145b7ac5a534d046a140105508596dda6db594bd1ebd0ba70505` |
| Release | Console | `039588bfc9f591f6e2ad8fe55dd7f05491f9232a6bda6cfce83299cf481c2bee` |
| Release | Paired perf and console | `60175087bfcce3aad928600d08efc7fbbc08671bd180549606285436855c0b5b` |

The four ordinary images passed the readiness baseline smoke. The [unsafe log](../../../audits/unsafe-log.md#unsafe-2026-0010--unsafe-impl-sync-for-staticcellt) records the corrected source extent. The [readiness index](../../../roadmap/phases/phase-c.md#phase-c-readiness-index) places the remaining cross-core sharing and interrupt obligations with their Phase C owners.

Round 1 also reconciled the vector-table prologue and its two live sync slots in `8e58061`. ADR-0037 explains the existing EL0 interrupt mask. The source still routes the only handled IRQ class to the current-EL SPx vector.

### Completion — 2026-12-12

The maintainer authorized completion after [PR 50 integration and verification](../../reports/2026-12-12-pr50-merged-source.md) at `ad62fca`.
