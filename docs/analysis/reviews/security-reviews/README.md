# Security reviews

Deep security pass on changes that touch capabilities, IPC, syscalls, memory, scheduler, boot, cryptography, `unsafe`, or security-sensitive dependencies. The code review ([`../code-reviews/`](../code-reviews/)) covers ordinary quality concerns; this folder covers the adversarial pass.

## When to conduct

A security review is **mandatory** for any change that falls under the trigger list in [`../../../standards/security-review.md`](../../../standards/security-review.md) — reproduced here for convenience:

- Capabilities (types, table, transfer, derivation, revocation).
- IPC (message format, endpoint objects, send/receive entry points, buffer handling).
- Syscalls (addition, signature change, authority change).
- Memory management (page tables, MMU, allocators, TLB invalidation).
- Scheduler (priority, preemption, critical sections).
- Boot (reset vector through first userspace task creation).
- Cryptography.
- Authentication / authorization boundaries.
- `unsafe` (introduction, modification, broadening).
- Security-sensitive dependencies.

## What this review produces

A dated file `YYYY-MM-DD-<context>.md` in this folder, following the shape in [`master-plan.md`](master-plan.md). Sections correspond to the security checklist: capability correctness, trust boundaries, memory safety, kernel discipline, cryptography (when applicable), secrets handling, dependencies, threat-model impact.

## Relationship to the `perform-security-review` skill

[`perform-security-review`](../../../../.agents/skills/perform-security-review/SKILL.md) describes how to **conduct** the review during development. This folder holds the resulting artifact.

A security review is a **separate pass** from the code review — it is performed with fresh eyes, after a deliberate context switch. See [`../../../standards/security-review.md`](../../../standards/security-review.md).

## Index

| Date | Scope | Verdict | File |
|------|-------|---------|------|
| 2026-12-12 | Phase C integration, both independent rounds | Approve | [2026-12-12-phase-c-integration.md](2026-12-12-phase-c-integration.md) |
| 2026-12-12 | Phase C memory, both independent rounds | Approve | [2026-12-12-phase-c-memory.md](2026-12-12-phase-c-memory.md) |
| 2026-12-12 | Phase C memory design, both independent rounds | Approve | [2026-12-12-phase-c-memory-design.md](2026-12-12-phase-c-memory-design.md) |
| 2026-12-12 | Phase C remote, both independent rounds | Approve | [2026-12-12-phase-c-remote.md](2026-12-12-phase-c-remote.md) |
| 2026-12-12 | Phase C wake design, both independent rounds | Approve | [2026-12-12-phase-c-wake-design.md](2026-12-12-phase-c-wake-design.md) |
| 2026-12-12 | Phase C preempt, both independent rounds | Approve | [2026-12-12-phase-c-preempt.md](2026-12-12-phase-c-preempt.md) |
| 2026-12-12 | Phase C irq, both independent rounds | Approve | [2026-12-12-phase-c-irq.md](2026-12-12-phase-c-irq.md) |
| 2026-12-12 | Phase C scheduler design, both independent rounds | Approve | [2026-12-12-phase-c-scheduler-design.md](2026-12-12-phase-c-scheduler-design.md) |
| 2026-12-12 | Phase C local, both independent rounds | Approve | [2026-12-12-phase-c-local.md](2026-12-12-phase-c-local.md) |
| 2026-12-12 | Phase C local design, both independent rounds | Approve | [2026-12-12-phase-c-local-design.md](2026-12-12-phase-c-local-design.md) |
| 2026-12-12 | Phase C startup, both independent rounds | Approve | [2026-12-12-phase-c-startup.md](2026-12-12-phase-c-startup.md) |
| 2026-12-12 | Phase C ownership, both independent rounds | Approve | [2026-12-12-phase-c-ownership.md](2026-12-12-phase-c-ownership.md) |
| 2026-12-12 | Phase C start design, both independent rounds | Approve | [2026-12-12-phase-c-start-design.md](2026-12-12-phase-c-start-design.md) |
| 2026-12-12 | Phase C planning preflight, sequential advisory security pass | Changes requested for planning; no runtime approval | [2026-12-12-phase-c-preflight.md](2026-12-12-phase-c-preflight.md) |
| 2026-10-15 | B.2-2 integrated Step13 ab847ee..7d1eca0; both fresh rounds, one Low fixed/verified, zero new R2 or unresolved findings; final-tip/human gates separate | Approve | [2026-10-15-phase-b2-track2-integration.md](2026-10-15-phase-b2-track2-integration.md) |
| 2026-10-15 | T056 integration91a64b5..4044b79, both fresh rounds and committed-fix reconciliations; nine groups closed, Step13/final-tip/maintainer gates pending | Approve | [2026-10-15-t056-integration.md](2026-10-15-t056-integration.md) |
| 2026-04-21 | Tyrne project → Phase A exit (Phase 1–4c bootstrap + A1–A6 kernel core) | Changes requested (3 Phase-B blockers; no Phase-A exit blocker) | [2026-04-21-tyrne-to-phase-a.md](2026-04-21-tyrne-to-phase-a.md) |
| 2026-04-27 | B0 closure consolidated pass (T-006/T-007/T-008/T-009/T-011/T-013 + ADR-0021/0022/0024/0025 + UNSAFE-2026-0013..0018) | Clean — no High findings; pre-existing items (cross-table revocation, generation overflow) tracked at original severity | [2026-04-27-B0-closure.md](2026-04-27-B0-closure.md) |
| 2026-04-28 | B1 closure consolidated pass (T-012 — GIC v2 + EL1 vector table + IRQ-handler dispatch + idle WFI; ADR-0021 2026-04-28 Amendment; UNSAFE-2026-0019/0020/0021 + UNSAFE-2026-0014 commit-`28c5ce9` Amendment) | Approve — no high-severity findings; two forward-flagged non-blocking items (`arm_deadline` CVAL+CTL race + `cancel_deadline` CTL+GIC race), both only relevant when a future caller exists; pre-closure work-items (QEMU smoke + Miri) maintainer-side | [2026-04-28-B1-closure.md](2026-04-28-B1-closure.md) |
| 2026-05-07 | B1 closure post-T-014 consolidated pass (T-014 + ADR-0026 idle-dispatch supersession of ADR-0022 §Decision-outcome Option A; UNSAFE-2026-0014 third Amendment for `register_idle`; UNSAFE-2026-0019/0020 partial-verification + post-T-014-smoke Amendments; UNSAFE-2026-0021 no-verification Amendment) | Approve — eight axes pass; no new attack surface; smoke trace clean for full ~6 ms boot-to-end run; pre-existing forward-flagged items unchanged | [2026-05-07-B1-closure.md](2026-05-07-B1-closure.md) |
| 2026-05-09 | B2 closure consolidated pass (T-016 MMU activation + identity-mapped kernel + `MapperFlush` flush-token discipline; ADR-0027 + ADR-0009 §Revision rider; UNSAFE-2026-0022/0023/0024/0025 introduced + 0023/0024 bootstrap-Amendments + 0022/0023/0024 smoke-verification Amendments) | Approve — eight axes pass; MMU on with identity-only layout; one new forward-flagged item (UNSAFE-2026-0025 per-call `Mmu::map`/`unmap` smoke verification — gates on first B3+ post-bootstrap caller) | [2026-05-09-B2-closure.md](2026-05-09-B2-closure.md) |
| 2026-05-14 | B3 closure consolidated pass (T-017 PMM + T-018 `AddressSpace` kernel object + cap-gated wrappers + activation-on-context-switch; ADR-0035 + ADR-0028; UNSAFE-2026-0026 introduced; UNSAFE-2026-0014 5th Amendment for activation hook + BSP closure; UNSAFE-2026-0025 body-correction Amendment for `MmuError::BlockMapped` variant split) | Approve — eight axes pass; AS kernel-object scaffold lands without widening attack surface; PR #28 five-round arc closed three load-bearing memory-safety items pre-merge; one forward-flagged item (`cap_map`/`cap_unmap` per-op rights gap — deferred to B5+ ADR pairing `CapRights::{MAP,UNMAP,ACTIVATE}` with `CapKind::MemoryRegion`) | [2026-05-14-B3-closure.md](2026-05-14-B3-closure.md) |
| 2026-05-28 | B4 closure consolidated pass (T-019 task loader + ADR-0029; master-review PR #32 remediation; UNSAFE-2026-0027 introduced + 4 boundary-hardening Amendments; UNSAFE-2026-0028 introduced via MR-011 / X3-001 audit-trail completion; UNSAFE-2026-0025/0026 `Pending QEMU smoke verification` notes lifted — T-019 first runtime exerciser; MR-005 d8–d15 `ContextSwitch` contract + ADR-0020 rider) | Approve — eight axes pass; capability-gated `load_image` produces a `LoadedImage` but mints no runnable task / opens no EL0 boundary (B5/B6); reconciles with master-review security PASS + audit-log-in-sync; MR-009 (Miri-as-Phase-B-exit-prerequisite) closed in-branch — Miri is a blocking CI job and is now written into the phase-b.md exit bar, so all 24 findings are resolved | [2026-05-28-B4-closure.md](2026-05-28-B4-closure.md) |
| 2026-05-29 | B5 syscall boundary (T-020 `IpcError` split + `Capability`/`CapObject` `Debug` redaction K3-9; T-021 EL0→EL1 SVC dispatch — trampoline + panic-free dispatcher + validated copy-from/to-user + debug-console cap + `SyscallError`; ADR-0030/0031; PR #34 merge `f98e1af`; UNSAFE-2026-0029 trampoline asm + UNSAFE-2026-0030 copy-user introduced) | Approve — eight axes pass; panic-free, uniformly capability-gated dispatcher; copy-user never derefs an unvalidated user pointer (soundness basis = user/kernel disjointness, Miri-confirmed); K3-9 redaction closes the secrets-leak path; both new `unsafe` entries policy-conformant (0029 second-reviewer-signed). B5 builds the boundary *mechanism* but the real EL0 `+0x400` transition is B6; three B6 carry-forward gates tracked in phase-b.md §B6. Standalone pass — serves as the security leg of the eventual B5 closure trio | [2026-05-29-B5-syscall-boundary.md](2026-05-29-B5-syscall-boundary.md) |
| 2026-10-12 | T-037 rounds 1 and 2: target-boundary narrowing and committed audit follow-up, `960bdef..69a4109`, UNSAFE-2026-0033 | Both rounds Approve narrowing — no new security finding; existing HIGH T-038 excluded from asm-soundness approval; no Done/merge certification | [2026-10-12-t037-target-boundary.md](2026-10-12-t037-target-boundary.md) |
| 2026-10-12 | T-030 release gates, R1 `8437158..364b746`, R2 `8437158..5cd9ee8`; test imports and CI trust/failure analysis, no unsafe change | Both rounds Approve — no new security finding; existing HIGH T-038 excluded; final maintainer PR pending | [2026-10-12-t030-release-gates.md](2026-10-12-t030-release-gates.md) |
| 2026-10-12 | T-032 panic-family denies, both fresh rounds, `8591ceb..6e191e2`, UNSAFE-2026-0025 | Approve — both fresh rounds, no new finding; changed unmap reasoning explicitly approved; existing HIGH T-038, runtime unmap and SMP limits retained; final maintainer PR pending | [2026-10-12-t032-panic-family-denies.md](2026-10-12-t032-panic-family-denies.md) |
| 2026-10-12 | T-034 QEMU EL0 smoke, both fresh rounds, `07449f1..9092581` | Approve in fresh Round 2 — R1 HIGH pipeline masking fixed locally/hosted; no new finding; live registration read-back recorded; final PR pending; unchanged HIGH T-038 excluded | [2026-10-12-t034-qemu-smoke.md](2026-10-12-t034-qemu-smoke.md) |
| 2026-10-12 | T-035 administrative policy boundary, informational reporting and late T-036 correction, `69ac515..7deb16e` | R1 scoped Approve; R2 Approve whole combined delta, no new finding; inherited diagnostic hold closed, existing HIGH T-038 excluded, final PR pending | [2026-10-12-t035-ci-hygiene-tail.md](2026-10-12-t035-ci-hygiene-tail.md) |
| 2026-10-12 | PR48 follow-up A, fresh R1 `1e281ac..50ab72b`; 33 checklist items and eight axes | Scoped Approve; shared Low R1-SEC-01 corrected by coordinator, fresh R2 pending; HIGH T-038 excluded | [2026-10-12-pr48-tools-followup-r1.md](2026-10-12-pr48-tools-followup-r1.md) |
| 2026-10-12 | PR48 follow-up A, fresh R2 cumulative `1e281ac..683965b`; all 33 items/eight axes | Approve; zero new findings, R1 Low resolved; HIGH T-038 excluded; both A rounds complete | [2026-10-12-pr48-tools-followup-r2.md](2026-10-12-pr48-tools-followup-r2.md) |
| 2026-10-13 | T-051 factual EL0 boundary and contribution workflow, `50f21ca..4ffda15`; both fresh distinct passes, all 33 items/eight axes | Both rounds Approve, zero verified findings; reporting/disclosure bytes preserved; maintainer SECURITY wording review before merge, no runtime or Done certification | [2026-10-13-t051-contribution-security-status.md](2026-10-13-t051-contribution-security-status.md) |
| 2026-10-13 | T-045 architecture entry points, both fresh rounds; three R1 findings corrected in `deec107`, no new R2 finding; T-046 coherence recheck next | Both rounds scoped Approve; all 33 items/eight axes, no runtime or Done certification | [2026-10-13-t045-architecture-entry-points.md](2026-10-13-t045-architecture-entry-points.md) |
| 2026-10-13 | T-046 seven whole subsystem chapters and T-045 shared coherence; six R1 findings fixed in `4b33607`, no new R2 finding | Both fresh rounds scoped Approve; full eight axes/33 items, no runtime/Done certification | [2026-10-13-t046-subsystem-architecture.md](2026-10-13-t046-subsystem-architecture.md) |
| 2026-05-31 | T-022 high-half migration: kernel isolation and regime transition | Approve | [2026-05-31-T-022-high-half-migration.md](2026-05-31-T-022-high-half-migration.md) |
| 2026-06-01 | T-028 first real EL0 task: syscall, scheduling and exit boundary | Approve | [2026-06-01-T-028-el0-userspace-wireup.md](2026-06-01-T-028-el0-userspace-wireup.md) |
| 2026-06-01 | Phase B consolidated security closure, B0–B6 | Approve | [2026-06-01-phase-b-closure.md](2026-06-01-phase-b-closure.md) |
| 2026-10-13 | T-050 capabilities/boot/EL0/memory/scheduler descriptions; both fresh rounds, corrected 75de2ba..946f45f | Both rounds scoped Approve, shared code-origin C01 and R2-C01 fixed, zero unresolved delta findings; HIGH T-038 remains open | [2026-10-13-t050-entry-document-refresh.md](2026-10-13-t050-entry-document-refresh.md) |
| 2026-10-13 | T-055 CPU/unsafe/IRQ/IPC descriptions and ADR governance, corrected e8104e3..23391c7; both fresh eight-axis passes, 32 standard items plus allocation | Both scoped Approve, independently corroborated timer Low and root-origin procedure Low fixed, zero unresolved findings; HIGH T-038 remains open | [2026-10-13-t055-adr-corrections.md](2026-10-13-t055-adr-corrections.md) |
| 2026-10-13 | T-052/T-053 standards and source/tooling reconciliation; both fresh paired rounds, zero source/seam findings | Both scoped Approve; HIGH T-038 remains unresolved | [2026-10-13-t052-t053-standards-reconciliation.md](2026-10-13-t052-t053-standards-reconciliation.md) |
| 2026-10-13 | T-054 stable planned ADR identities, f8c9b7f..a93926b; both fresh eight-axis passes/33 prompts | Both scoped Approve; one unique R1 Low fixed, zero new R2 or unresolved findings; HIGH T-038 remains open | [2026-10-13-t054-planned-adr-identities.md](2026-10-13-t054-planned-adr-identities.md) |
| 2026-10-13 | T-047 roadmap live/archive/B6/Phase-C reconciliation — both fresh paired rounds; zero source findings | Approve | [2026-10-13-t047-roadmap-state-reconciliation.md](2026-10-13-t047-roadmap-state-reconciliation.md) |
| 2026-10-13 | T-056 Step 11 host-input/navigation integrity and availability; both rounds plus replacement R2 committed-fix verification, all eight axes/33 prompts | Scoped Approve at830de9d; no unresolved verified finding, remaining T-056/hosted/maintainer gates pending | [2026-10-13-t056-parser.md](2026-10-13-t056-parser.md) |
| 2026-12-12 | B.2 Step 1: syscall clobber, MMU fake, PMM validation and bootstrap AS | Independent review and committed corrections | [2026-12-12-phase-b2-step1.md](2026-12-12-phase-b2-step1.md) |
| 2026-12-12 | B.2 Step 2: bounded console and normal-memory-only user copies | Independent review and committed corrections | [2026-12-12-phase-b2-step2.md](2026-12-12-phase-b2-step2.md) |
| 2026-12-12 | B.2 Step 3: root-bound flush tokens and committed mutation recovery | Independent code and security review | [2026-12-12-phase-b2-step3.md](2026-12-12-phase-b2-step3.md) |
| 2026-12-12 | B.2 Step 4: address and trap-frame contracts | Independent code and security review | [2026-12-12-phase-b2-step4.md](2026-12-12-phase-b2-step4.md) |
| 2026-12-12 | B.2 Step 5: capability slot identity and derivation tree | Independent code and security review | [2026-12-12-phase-b2-step5.md](2026-12-12-phase-b2-step5.md) |
| 2026-12-12 | B.2 Step 7 — memory ownership, user copy, scheduler and GIC | Independent code and security review | [2026-12-12-phase-b2-step7.md](2026-12-12-phase-b2-step7.md) |
| 2026-12-12 | B.2 Step 8 — diagnostic console and ABI authority | Independent code and security review | [2026-12-12-phase-b2-step8.md](2026-12-12-phase-b2-step8.md) |
| 2026-12-12 | B.2 Step 9 — EL0 trust boundary and measurement isolation | Both rounds complete with committed corrections | [2026-12-12-phase-b2-step9.md](2026-12-12-phase-b2-step9.md) |
| 2026-12-12 | B.2 Step 10 — scheduler, IPC and unsafe audit | Both rounds complete with committed corrections | [2026-12-12-phase-b2-step10.md](2026-12-12-phase-b2-step10.md) |
| 2026-12-12 | B.2 Step 11 — SMP entry requirements and v1 BSP audit | Both rounds complete with committed corrections | [2026-12-12-phase-b2-step11.md](2026-12-12-phase-b2-step11.md) |
| 2026-12-12 | B.2 Step 12 — integration and synchronous FP/SIMD repair | Independent code and security review | [2026-12-12-phase-b2-step12.md](2026-12-12-phase-b2-step12.md) |
| 2026-12-12 | B.2 Step 6: caller isolation and ABI error ordering | Independent code and security review | [2026-12-12-phase-b2-step6.md](2026-12-12-phase-b2-step6.md) |
| 2026-12-12 | Phase B.2 integrated candidate, whole-bridge security evidence | Approve for maintainer integration review | [2026-12-12-phase-b2-candidate.md](2026-12-12-phase-b2-candidate.md) |
