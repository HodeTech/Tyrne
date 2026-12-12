# Business reviews

Milestone retrospectives and strategic-direction checks. A "business review" in a solo OS-project context is the kind of honest, what-just-happened conversation a team would have at the end of a sprint — compressed into a written artifact because there is nobody else in the room.

## When to conduct

- **End of every milestone.** When all tasks in a milestone reach `Done`, a business review is produced before the next milestone is declared active.
- **Maintainer-initiated.** Anytime the project feels drifted, the maintainer can call a review. Typical trigger: returning to the project after a pause.
- **Phase closure.** The last milestone of a phase triggers both its normal milestone review and, implicitly, a phase-level summary at the top of that review.

## What this review produces

A dated file `YYYY-MM-DD-<scope>.md` in this folder, following the shape in [`master-plan.md`](master-plan.md). Five sections: what landed, what changed in the plan, what we learned, adjustments, next.

## What this review is not

- It is not a **code review**. Code-level concerns go to [`../code-reviews/`](../code-reviews/).
- It is not a **security review**. Security-sensitive changes go to [`../security-reviews/`](../security-reviews/).
- It is not a **performance review**. Perf cycles go to [`../performance-optimization-reviews/`](../performance-optimization-reviews/).

A business review may point at outcomes from those other reviews as part of "what landed" — it does not duplicate their content.

## Index

| Date | Scope | File |
|------|-------|------|
| 2026-12-13 | From service platform to supervised home pilot | [Device readiness](2026-12-13-device-readiness.md) |
| 2026-12-13 | Hardware timing and full roadmap preparation | [Strategic review](2026-12-13-roadmap-preparation.md) |
| 2026-12-12 | Phase C closure after PR 51 | [2026-12-12-phase-c-closure.md](2026-12-12-phase-c-closure.md) |
| 2026-12-12 | Phase C integration before PR | [2026-12-12-phase-c-integration.md](2026-12-12-phase-c-integration.md) |
| 2026-12-12 | Phase C5 | [2026-12-12-phase-c5.md](2026-12-12-phase-c5.md) |
| 2026-12-12 | Phase C4 | [2026-12-12-phase-c4.md](2026-12-12-phase-c4.md) |
| 2026-12-12 | Phase C3 | [2026-12-12-phase-c3.md](2026-12-12-phase-c3.md) |
| 2026-12-12 | Phase C2 | [2026-12-12-phase-c2.md](2026-12-12-phase-c2.md) |
| 2026-12-12 | Phase C1 | [2026-12-12-phase-c1.md](2026-12-12-phase-c1.md) |
| 2026-12-12 | Maintainer-initiated Phase C preflight; thirteen planning findings, no phase opening | [2026-12-12-phase-c-preflight.md](2026-12-12-phase-c-preflight.md) |
| 2026-10-16 | B.2-2 completion after PR49 merge; twelve tasks Done, all161 criteria checked, first-main gates verified;26 tasks remain | [2026-10-16-phase-b2-track2-completion.md](2026-10-16-phase-b2-track2-completion.md) |
| 2026-04-21 | Milestone A2 — Capability table foundation | [2026-04-21-A2-completion.md](2026-04-21-A2-completion.md) |
| 2026-04-21 | A6 completion / Phase A retrospective (A3–A6) — predates the five-section template; its headings differ from `master-plan.md` | [2026-04-21-A6-completion.md](2026-04-21-A6-completion.md) |
| 2026-04-22 | T-006 mini-retro — raw-pointer scheduler API refactor | [2026-04-22-T-006-mini-retro.md](2026-04-22-T-006-mini-retro.md) |
| 2026-04-27 | T-009 mini-retro — Timer impl + lessons-into-rules in ADR-0013 | [2026-04-27-T-009-mini-retro.md](2026-04-27-T-009-mini-retro.md) |
| 2026-04-27 | B0 closure retrospective — Phase A exit hygiene + ADR-0025 + cost-of-arc analysis | [2026-04-27-B0-closure.md](2026-04-27-B0-closure.md) |
| 2026-04-28 | B1 closure retrospective — drop to EL1 + exception infrastructure (T-013 + T-012); **superseded by [2026-05-07-B1-closure.md](2026-05-07-B1-closure.md)** — filed pre-smoke, before the B1 smoke regression re-opened the milestone (see the 2026-05-06 smoke-regression mini-retro) | [2026-04-28-B1-closure.md](2026-04-28-B1-closure.md) |
| 2026-05-06 | B1 smoke-regression mini-retro — first end-to-end smoke surfaced an idle-dispatch hang inherited from T-007 / ADR-0022 Option A; B1 reopened pending T-014 fix | [2026-05-06-B1-smoke-regression.md](2026-05-06-B1-smoke-regression.md) |
| 2026-05-07 | B1 closure retrospective (post-T-014) — fresh closure trio replacing the 2026-04-28 trio's load-bearing role; T-014 + ADR-0026 fixed the smoke regression; α/β/γ closed comprehensive-review Track-E/J/A/B/F/G/I non-blockers | [2026-05-07-B1-closure.md](2026-05-07-B1-closure.md) |
| 2026-05-09 | B2 closure retrospective — MMU activation + kernel-half mapping (T-016); ADR-0027 + `MapperFlush` flush-token discipline; closed cleanly on first attempt (no smoke-regression arc) | [2026-05-09-B2-closure.md](2026-05-09-B2-closure.md) |
| 2026-05-14 | B3 closure retrospective — Address-space abstraction (T-017 PMM + T-018 `AddressSpace` kernel object); ADR-0035 + ADR-0028; five-round PR #28 review arc + cross-cutting `MmuError::BlockMapped` + `.claude/skills/` → `.agents/skills/` migration | [2026-05-14-B3-closure.md](2026-05-14-B3-closure.md) |
| 2026-05-28 | B4 closure retrospective — Task loader (T-019 `load_image` → `LoadedImage`); ADR-0029 + the 2026-05-22 master-review interlude (4 Blocker / 18 Major full-tree audit) + PR #32 remediation closing all 24 verified findings (MR-009's exit-bar half closed in-branch here); ADR-0036 supersession of GICv3/SMMUv3; UNSAFE-2026-0027 + 0028 added, 0025/0026 lifted; HodeTech org migration | [2026-05-28-B4-closure.md](2026-05-28-B4-closure.md) |
| 2026-05-29 | B5 closure retrospective — Syscall boundary (T-020 error taxonomy + T-021 EL0→EL1 SVC dispatch); ADR-0030 + ADR-0031; one-day milestone via the pure-Rust/hardware-boundary split; adversarial pass + Miri corrected a copy-user soundness over-claim; same-host perf control; UNSAFE-2026-0029/0030 (audit log 30 / 29 Active); B6 + Phase B retrospective next | [2026-05-29-B5-closure.md](2026-05-29-B5-closure.md) |
| 2026-10-12 | Track B.2-1 completion after PR48: eight tasks Done, first-main CI and main dispatch verified; 38 B.2 tasks remain, HIGH T-038 Ready next; phase stays Active | [2026-10-12-phase-b2-track1-completion.md](2026-10-12-phase-b2-track1-completion.md) |
| 2026-06-01 | Phase B closure (B0–B6): first EL0 task, closure-trio findings and Phase C carry-forwards | [2026-06-01-phase-b-closure.md](2026-06-01-phase-b-closure.md) |
| 2026-12-12 | Phase B.2 local integration candidate and pre-merge handoff | [2026-12-12-phase-b2-candidate.md](2026-12-12-phase-b2-candidate.md) |
