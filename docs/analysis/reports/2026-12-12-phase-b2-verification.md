# Phase B.2 pre-merge verification

The local candidate accounts for all 141 opening plan items, the two later v1 documentation corrections in T-076, and all 47 task records. Review this packet before integration. The executable source verified below is `24b3a74b99276d485b191fcd90781b3663709d9c` on `development`. Subsequent packet and review commits cite that source separately. The pre-merge and post-merge responsibilities follow [ADR-0045](../../decisions/0045-phase-b2-reviewed-delivery.md).

## Evidence and task boundaries

Historical Track B.2-1 merged as [PR #48](https://github.com/HodeTech/Tyrne/pull/48) at `c16997e`. Track B.2-2 merged as [PR #49](https://github.com/HodeTech/Tyrne/pull/49) at `52fa323`. Their [CI track completion](../reviews/business-reviews/2026-10-12-phase-b2-track1-completion.md) and [documentation track completion](../reviews/business-reviews/2026-10-16-phase-b2-track2-completion.md) identify the actual reviewed, publication and first-main revisions. They account for the 20 existing Done records.

The [execution plan](2026-12-12-phase-b2-remaining-preflight-and-plan.md) froze 26 open tasks. T-074 added T-076 for two existing v1 annotation issues outside the opening count. The current packet and prior two-round records cover all 27 tasks in this delivery.

| Step | Tasks | Reviewed source or record boundary | Independent Code and Security |
|---:|---|---|---|
| 1 | T-038, T-041, T-042, T-044 | `34b6019` review record | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step1.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step1.md) |
| 2 | T-039, T-043 | `9dcd276` review record | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step2.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step2.md) |
| 3 | T-040 | `77df949` scope checkpoint and evidence | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step3.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step3.md) |
| 4 | T-057, T-062, T-070 | `38bd3cc` review record | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step4.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step4.md) |
| 5 | T-058 | `347d901` review record | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step5.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step5.md) |
| 6 | T-059, T-063, T-066 | `19028f8` reviewed source | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step6.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step6.md) |
| 7 | T-060, T-061, T-071 | `89fdd4b` reviewed source, `1f026c0` audit | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step7.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step7.md) |
| 8 | T-064, T-065 | `51f8d82` reviewed source | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step8.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step8.md) |
| 9 | T-067, T-073 | `6551167` reviewed source | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step9.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step9.md) |
| 10 | T-068, T-069, T-072 | `cb2a1f3` reviewed source and notes | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step10.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step10.md) |
| 11 | T-074, T-076 | `f8e8abb` reviewed source and plan | [Code](../reviews/code-reviews/2026-12-12-phase-b2-step11.md), [Security](../reviews/security-reviews/2026-12-12-phase-b2-step11.md) |

Step 12 initially tested `c3b9a19`. Its independent security review identified a mismatch between compiler-generated SIMD use and the returning SVC contract that was also present in the ordinary pre-bridge ELF. [ADR-0048](../../decisions/0048-svc-fp-state-preservation.md) was proposed at `053e5a8`, reread independently, and accepted at `7181d08`. The correction landed at `24b3a74`. Its source matrices and performance comparison appear below. The later Rust edits addressed comments only. Both revisions produced matching ELF entry points and all PT_LOAD geometry and payloads in the eight non-incremental BSP pairs. The final checker and CI wiring are identified separately.

The reviewed coverage adjustments preceded their associated changes. T-060 tests intact read/write page-boundary and permission cases. T-066 tests eight selector combinations and fallback dispatch on the host, paired with a normally bound guest. T-067 verifies rejection using intact host cases, the live trap and authorized mapped copy using the ordinary guest, and trace rejection using synthetic fixtures. T-068 keeps the existing assertion fixture and adds the supported public transfer, drain and reuse sequence. This packet attributes those results according to where they ran.

## Opening-plan reconciliation

Rows below follow the order of each [Track sub-breakdown](../../roadmap/phases/phase-b2.md). Repeated observations each have a row and share an owner where the original plan did so. Each task links its reviewed source through the table above or its historical completion record.

| Track | Items | Addressed by task | At kickoff | Measured deferral | Partial with approved evidence deferral |
|---|---:|---:|---:|---:|---:|
| B.2-1 | 12 | 12 | 0 | 0 | 0 |
| B.2-2 | 58 | 57 | 1 | 0 | 0 |
| B.2-3 | 16 | 16 | 0 | 0 | 0 |
| B.2-4 | 32 | 31 | 0 | 0 | 1 |
| B.2-5 | 21 | 21 | 0 | 0 | 0 |
| B.2-6 | 2 | 1 | 0 | 1 | 0 |
| **Total** | **141** | **138** | **1** | **1** | **1** |

### Track B.2-1

| Order | Opening observation | Owner | Disposition |
|---:|---|---|---|
| 1 | Release builds and tests | [T-030](../tasks/phase-b2/T-030-ci-release-profile-gate.md) | Addressed |
| 2 | Bare-metal SDK and hello Clippy | [T-031](../tasks/phase-b2/T-031-ci-userland-clippy-and-shellcheck.md) | Addressed |
| 3 | Required QEMU smoke wiring | [T-034](../tasks/phase-b2/T-034-ci-qemu-smoke-job.md) | Addressed |
| 4 | Exact feature-disabled release tests | [T-030](../tasks/phase-b2/T-030-ci-release-profile-gate.md) | Addressed |
| 5 | Duplicate actual-runtime gate observation | [T-034](../tasks/phase-b2/T-034-ci-qemu-smoke-job.md) | Addressed |
| 6 | Release build and smoke coverage | [T-030](../tasks/phase-b2/T-030-ci-release-profile-gate.md) | Addressed |
| 7 | HAL and BSP panic-family lint policy | [T-032](../tasks/phase-b2/T-032-panic-family-denies-hal-bsp.md) | Addressed |
| 8 | Perf-only variant build and lint | [T-030](../tasks/phase-b2/T-030-ci-release-profile-gate.md) | Addressed |
| 9 | Scheduled performance report | [T-035](../tasks/phase-b2/T-035-ci-hygiene-tail.md) | Addressed |
| 10 | ShellCheck gate | [T-031](../tasks/phase-b2/T-031-ci-userland-clippy-and-shellcheck.md) | Addressed |
| 11 | QEMU core-count option | [T-033](../tasks/phase-b2/T-033-qemu-tooling-smp-and-timeout.md) | Addressed |
| 12 | Versioned merge policy | [T-035](../tasks/phase-b2/T-035-ci-hygiene-tail.md) | Addressed |

### Track B.2-2

| Order | Opening observation | Owner | Disposition |
|---:|---|---|---|
| 1 | Overview live phase status | [T-045](../tasks/phase-b2/T-045-docs-overview-taskloader-arch-index.md) | Addressed |
| 2 | Task loader live scope and image | [T-045](../tasks/phase-b2/T-045-docs-overview-taskloader-arch-index.md) | Addressed |
| 3 | HAL, scheduler and exceptions live EL0 descriptions | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 4 | Implemented capability-kind inventory | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 5 | Overview live syscall table | [T-045](../tasks/phase-b2/T-045-docs-overview-taskloader-arch-index.md) | Addressed |
| 6 | Architecture index edit provenance | [T-045](../tasks/phase-b2/T-045-docs-overview-taskloader-arch-index.md) | Addressed |
| 7 | Physical-address conversion status | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 8 | Boot flow and current serial markers | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 9 | Boot memory map presentation | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 10 | Portable IPC source reference | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 11 | IPC file-size drift | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 12 | Architecture index status prose | [T-045](../tasks/phase-b2/T-045-docs-overview-taskloader-arch-index.md) | Addressed |
| 13 | Current roadmap and T-029 pointer | [T-047](../tasks/phase-b2/T-047-roadmap-state-and-phase-index-sync.md) | Addressed |
| 14 | Phase B index missing and stale tasks | [T-048](../tasks/phase-b2/T-048-phase-b-task-corpus-sync.md) | Addressed |
| 15 | Duplicate Phase B index and milestone gap | [T-048](../tasks/phase-b2/T-048-phase-b-task-corpus-sync.md) | Addressed |
| 16 | Phase B task frontmatter | [T-048](../tasks/phase-b2/T-048-phase-b-task-corpus-sync.md) | Addressed |
| 17 | Phase C seam-review flags | [T-047](../tasks/phase-b2/T-047-roadmap-state-and-phase-index-sync.md) | Addressed |
| 18 | Closure review family indices | [T-049](../tasks/phase-b2/T-049-review-indices-sync.md) | Addressed |
| 19 | Duplicate closure-review navigation gap | [T-049](../tasks/phase-b2/T-049-review-indices-sync.md) | Addressed |
| 20 | Guide inventory and phase framing | [T-050](../tasks/phase-b2/T-050-entry-docs-and-glossary-sync.md) | Addressed |
| 21 | Phase-index living document wording | [ADR-0040 kickoff](../../decisions/0040-phase-b2-consolidation-bridge.md) `9e17d04` | Fixed at kickoff |
| 22 | B6 performance review template and indexing | [T-049](../tasks/phase-b2/T-049-review-indices-sync.md) | Addressed |
| 23 | Master review discovery | [T-049](../tasks/phase-b2/T-049-review-indices-sync.md) | Addressed |
| 24 | Miri and coverage report refresh | [T-049](../tasks/phase-b2/T-049-review-indices-sync.md) | Addressed |
| 25 | Historical skill-path navigation | [T-049](../tasks/phase-b2/T-049-review-indices-sync.md) | Addressed |
| 26 | T-029 milestone metadata | [T-048](../tasks/phase-b2/T-048-phase-b-task-corpus-sync.md) | Addressed |
| 27 | Quick-start actual boot trace | [T-050](../tasks/phase-b2/T-050-entry-docs-and-glossary-sync.md) | Addressed |
| 28 | Historical T-029 task and live pointer | [T-047](../tasks/phase-b2/T-047-roadmap-state-and-phase-index-sync.md), [T-048](../tasks/phase-b2/T-048-phase-b-task-corpus-sync.md) | Addressed |
| 29 | Entry document unsafe-copy disclosure | [T-050](../tasks/phase-b2/T-050-entry-docs-and-glossary-sync.md) | Addressed |
| 30 | PR #43 status contradiction | [T-047](../tasks/phase-b2/T-047-roadmap-state-and-phase-index-sync.md) | Addressed |
| 31 | Contribution and security status | [T-051](../tasks/phase-b2/T-051-contributing-and-security-status.md) | Addressed |
| 32 | Test naming contract | [T-052](../tasks/phase-b2/T-052-standards-docs-reality-sync.md) | Addressed |
| 33 | Panic register dump scope | [T-052](../tasks/phase-b2/T-052-standards-docs-reality-sync.md) | Addressed |
| 34 | Panic strategy configuration path | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 35 | Live CI in code-review standard | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 36 | Deny lint and manual review scope | [T-052](../tasks/phase-b2/T-052-standards-docs-reality-sync.md) | Addressed |
| 37 | Planned logging policy framing | [T-052](../tasks/phase-b2/T-052-standards-docs-reality-sync.md) | Addressed |
| 38 | Applicability of deny policy by crate | [T-052](../tasks/phase-b2/T-052-standards-docs-reality-sync.md) | Addressed |
| 39 | Commit scope examples | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 40 | Workspace lint inventory | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 41 | Portable QEMU exception-log path | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 42 | Fence language in standards | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 43 | Test HAL status | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 44 | Release standard grammar | [T-053](../tasks/phase-b2/T-053-standards-docs-mechanical-fixes.md) | Addressed |
| 45 | ADR-0008 alias rationale | [T-055](../tasks/phase-b2/T-055-adr-append-only-corrections.md) | Addressed |
| 46 | ADR-0033 latest decision pointer | [T-055](../tasks/phase-b2/T-055-adr-append-only-corrections.md) | Addressed |
| 47 | C–I planned decision identifiers | [T-054](../tasks/phase-b2/T-054-adr-ledger-renumbering-cascade.md) | Addressed |
| 48 | Phase B6 sequence status history | [T-047](../tasks/phase-b2/T-047-roadmap-state-and-phase-index-sync.md) | Addressed |
| 49 | QEMU virtual GIC generation in ADR-0011 | [T-055](../tasks/phase-b2/T-055-adr-append-only-corrections.md) | Addressed |
| 50 | ADR-0012 EL-drop resolution | [T-055](../tasks/phase-b2/T-055-adr-append-only-corrections.md) | Addressed |
| 51 | Security model cross-table revocation linkage | [T-046](../tasks/phase-b2/T-046-docs-subsystem-chapters-refresh.md) | Addressed |
| 52 | ADR-0018 comparison appendix | [T-055](../tasks/phase-b2/T-055-adr-append-only-corrections.md) | Addressed |
| 53 | Phase A task source references | [T-048](../tasks/phase-b2/T-048-phase-b-task-corpus-sync.md) | Addressed |
| 54 | T-011 coverage link | [T-048](../tasks/phase-b2/T-048-phase-b-task-corpus-sync.md) | Addressed |
| 55 | PMM and address-space glossary terms | [T-050](../tasks/phase-b2/T-050-entry-docs-and-glossary-sync.md) | Addressed |
| 56 | Glossary ordering | [T-050](../tasks/phase-b2/T-050-entry-docs-and-glossary-sync.md) | Addressed |
| 57 | add-bsp smoke example | [T-050](../tasks/phase-b2/T-050-entry-docs-and-glossary-sync.md) | Addressed |
| 58 | License and NOTICE attribution | [T-050](../tasks/phase-b2/T-050-entry-docs-and-glossary-sync.md) | Addressed |

### Track B.2-3

| Order | Opening observation | Owner | Disposition |
|---:|---|---|---|
| 1 | Root association for local TLB flush | [T-040](../tasks/phase-b2/T-040-mapperflush-asid-discriminant.md) | Addressed |
| 2 | Host vs bare-metal build.rs gate | [T-037](../tasks/phase-b2/T-037-userland-bare-metal-cfg-gate.md) | Addressed |
| 3 | Bounded PL011 FIFO wait | [T-039](../tasks/phase-b2/T-039-console-write-bounded-spin-and-length-cap.md) | Addressed |
| 4 | Console syscall size cap | [T-039](../tasks/phase-b2/T-039-console-write-bounded-spin-and-length-cap.md) | Addressed |
| 5 | Reject DEVICE for generic access | [T-043](../tasks/phase-b2/T-043-user-access-hardening.md) | Addressed |
| 6 | Actual bootstrap handle | [T-044](../tasks/phase-b2/T-044-bootstrap-as-handle-invariant.md) | Addressed |
| 7 | PMM free alignment rejection | [T-042](../tasks/phase-b2/T-042-pmm-defensive-validation.md) | Addressed |
| 8 | Empty PMM reservations | [T-042](../tasks/phase-b2/T-042-pmm-defensive-validation.md) | Addressed |
| 9 | Inverted PMM extent rejection | [T-042](../tasks/phase-b2/T-042-pmm-defensive-validation.md) | Addressed |
| 10 | Zero-length user-page preflight | [T-043](../tasks/phase-b2/T-043-user-access-hardening.md) | Addressed |
| 11 | Copy-out top-page boundary | [T-043](../tasks/phase-b2/T-043-user-access-hardening.md) | Addressed |
| 12 | Block-mapped fake already-mapped status | [T-041](../tasks/phase-b2/T-041-blockmappedmmu-already-mapped.md) | Addressed |
| 13 | Console SVC x2 clobber | [T-038](../tasks/phase-b2/T-038-console-write-x2-clobber.md) | Addressed |
| 14 | ARM64 host tool compatibility | [T-037](../tasks/phase-b2/T-037-userland-bare-metal-cfg-gate.md) | Addressed |
| 15 | Full userland target-cfg sweep | [T-037](../tasks/phase-b2/T-037-userland-bare-metal-cfg-gate.md) | Addressed |
| 16 | Missing timeout value diagnostic | [T-033](../tasks/phase-b2/T-033-qemu-tooling-smp-and-timeout.md) | Addressed |

### Track B.2-4

| Order | Opening observation | Owner | Disposition |
|---:|---|---|---|
| 1 | Typed PA and VA conversion | [T-057](../tasks/phase-b2/T-057-typed-addresses-phys-virt.md) | Addressed |
| 2 | Checked address arithmetic | [T-057](../tasks/phase-b2/T-057-typed-addresses-phys-virt.md) | Addressed |
| 3 | Opaque SDK capability word | [T-064](../tasks/phase-b2/T-064-tyrne-user-api-polish.md) | Addressed |
| 4 | Typed syscall access-window addresses | [T-057](../tasks/phase-b2/T-057-typed-addresses-phys-virt.md) | Addressed |
| 5 | Typed user context addresses | [T-057](../tasks/phase-b2/T-057-typed-addresses-phys-virt.md) | Addressed |
| 6 | Typed PMM physical range | [T-057](../tasks/phase-b2/T-057-typed-addresses-phys-virt.md) | Addressed |
| 7 | Shared capability/object arena | [T-058](../tasks/phase-b2/T-058-capability-table-on-arena.md) | Addressed |
| 8 | Unified kind and rights validation | [T-059](../tasks/phase-b2/T-059-capability-resolve-typed-primitive.md) | Addressed |
| 9 | Shared user-copy page walk | [T-060](../tasks/phase-b2/T-060-user-access-walk-helper-dedup.md) | Addressed |
| 10 | Shared typed object-arena wrappers | [T-061](../tasks/phase-b2/T-061-mechanical-dedup-bundle.md) | Addressed |
| 11 | Local flag operation generation | [T-061](../tasks/phase-b2/T-061-mechanical-dedup-bundle.md) | Addressed |
| 12 | Common block and page composition | [T-061](../tasks/phase-b2/T-061-mechanical-dedup-bundle.md) | Addressed |
| 13 | Shared bounded GIC register arithmetic | [T-061](../tasks/phase-b2/T-061-mechanical-dedup-bundle.md) | Addressed |
| 14 | Single boot memory-layout source | [T-062](../tasks/phase-b2/T-062-linker-and-boot-consistency-checks.md) | Addressed |
| 15 | Linker discard parity | [T-062](../tasks/phase-b2/T-062-linker-and-boot-consistency-checks.md) | Addressed |
| 16 | Typed no-current-task status | [T-063](../tasks/phase-b2/T-063-syscall-error-taxonomy-polish.md) | Addressed |
| 17 | Status block compile-time bounds | [T-063](../tasks/phase-b2/T-063-syscall-error-taxonomy-polish.md) | Addressed |
| 18 | SDK status classification | [T-064](../tasks/phase-b2/T-064-tyrne-user-api-polish.md) | Addressed |
| 19 | Complete BSP binding and fallback coverage | [T-066](../tasks/phase-b2/T-066-bsp-syscall-context-extraction.md) | Addressed |
| 20 | EL0 trust-boundary evidence | [T-067](../tasks/phase-b2/T-067-adversarial-el0-smoke-image.md) | Partial. Host rejection and ordinary EL0 integration passed. Combined real-EL0/BSP-MMU rejection evidence is deferred with maintainer approval. |
| 21 | IPC peek generation housekeeping | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 22 | Endpoint capability self-transfer | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 23 | Arena full index-domain capacity | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 24 | Arena allocation result check | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 25 | Finite generation bound and decision | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed by the recorded acceptance and design decision |
| 26 | Scheduler invariant and capacity tests | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 27 | Raw bridge pointer diagnostics | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 28 | Shared dispatch panic message | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 29 | Endpoint drain and reuse regression | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed by the recorded acceptance and design decision |
| 30 | Redundant PAGE_SIZE qualification | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 31 | BSP send and EL0 interleaving comment | [T-068](../tasks/phase-b2/T-068-kernel-tests-and-nits-bundle.md) | Addressed |
| 32 | Explicit debug-console feature | [T-065](../tasks/phase-b2/T-065-debug-console-feature-flag.md) | Addressed |

### Track B.2-5

| Order | Opening observation | Owner | Disposition |
|---:|---|---|---|
| 1 | Descriptor level table | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 2 | Bootstrap wrap location and invariants | [T-069](../tasks/phase-b2/T-069-unsafe-log-corrections.md) | Addressed |
| 3 | Persistent high-half PL011 audit | [T-069](../tasks/phase-b2/T-069-unsafe-log-corrections.md) | Addressed |
| 4 | IRQ-dispatch rustdoc typo | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 5 | PMM base and KBASE documentation | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 6 | Kernel/BSP interrupt responsibilities | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 7 | Historical copy heading and actual primitive | [T-069](../tasks/phase-b2/T-069-unsafe-log-corrections.md) | Addressed by the recorded acceptance and design decision |
| 8 | Workspace lint provenance | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 9 | Endpoint, notification and task module state | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 10 | EL1 and EL0 QueueFull documentation | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 11 | High-half loader and PMM non-overlap | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 12 | PMM validation numbering | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 13 | Address-space creation step numbering | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 14 | Loader panic documentation | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 15 | Accepted console-byte count contract | [T-064](../tasks/phase-b2/T-064-tyrne-user-api-polish.md) | Addressed |
| 16 | SDK no_std description | [T-064](../tasks/phase-b2/T-064-tyrne-user-api-polish.md) | Addressed |
| 17 | Documented v1 exit code behavior | [T-064](../tasks/phase-b2/T-064-tyrne-user-api-polish.md) | Addressed by the recorded acceptance and design decision |
| 18 | Actual parent-capability resolution path | [T-072](../tasks/phase-b2/T-072-doc-comment-hygiene.md) | Addressed |
| 19 | Trap and syscall frame offsets | [T-070](../tasks/phase-b2/T-070-trap-frame-offset-assertions.md) | Addressed |
| 20 | FrameProvider initialized backing contract | [T-071](../tasks/phase-b2/T-071-unsafe-contract-hardening.md) | Addressed |
| 21 | EL0 stack geometry in release | [T-071](../tasks/phase-b2/T-071-unsafe-contract-hardening.md) | Addressed |

### Track B.2-6

| Order | Opening observation | Owner | Disposition |
|---:|---|---|---|
| 1 | Reuse one complete console probe | [T-073](../tasks/phase-b2/T-073-console-write-copy-path-performance-decision.md) | Addressed |
| 2 | Generic translation caching | [T-073](../tasks/phase-b2/T-073-console-write-copy-path-performance-decision.md) | Measured deferral before the first non-console production buffer syscall |

## Integrated gate matrix

The final host and BSP matrices used fresh archives of `24b3a74b99276d485b191fcd90781b3663709d9c`. Local platform was macOS ARM64. Tools were Rust nightly pinned to 2026-01-15, Rust stable 1.98.0, QEMU 11.1.1 TCG and local cargo-llvm-cov 0.9.0. CI's coverage recipe pins 0.6.16. Existing hosted evidence cited above applies to the historical sources only.

| Area | Exact local commands and result |
|---|---|
| Formatting and default host lint | `cargo fmt --all -- --check`, `cargo host-clippy` passed. |
| Explicit features | `cargo clippy --all-targets --features tyrne-kernel/debug-console,tyrne-kernel/perf-bench -- -D warnings` and `cargo host-test --features tyrne-kernel/debug-console,tyrne-kernel/perf-bench` passed, with 408 host unit tests and five doctests. |
| Host debug and stable | `cargo host-test`, `cargo +stable build`, `cargo +stable test` passed. Debug and stable each passed 395 unit tests and five doctests, up from 366 total at opening. |
| Host release | `cargo test --release` passed 394 units and five doctests, up from 356 total at opening. `cargo test --release -p tyrne-kernel --features debug-console` passed 289 units and two doctests. Both exact guards from `tools/check-release-tests.sh` passed. |
| Native workspace and SDK | `cargo check --workspace --exclude tyrne-bsp-qemu-virt`, `cargo clippy --workspace --exclude tyrne-bsp-qemu-virt --all-targets -- -D warnings` and `cargo test --workspace --exclude tyrne-bsp-qemu-virt` passed. Direct `cargo test -p tyrne-user` passed six SDK tests, with `cargo clippy -p tyrne-user --all-targets -- -D warnings` clean. |
| Miri | Native ARM64 `cargo miri test --workspace --exclude tyrne-bsp-qemu-virt` passed 401 units and five doctests. The same command with `--features tyrne-kernel/debug-console` passed 413 units and five doctests. Both runs had two pre-existing ignored doctests and the existing exposed-provenance warning. |
| Coverage and Rustdoc | `cargo llvm-cov --workspace --features tyrne-kernel/debug-console --exclude tyrne-bsp-qemu-virt --exclude tyrne-user --exclude tyrne-userland-hello --summary-only` passed. Regions 97.11%, functions 95.07%, lines 96.70%. The opening report recorded 96.31% regions and 95.87% lines. `cargo doc --no-deps` completed with 43 existing warnings and no new Step 10 diagnostic. |
| AArch64 userland | `tools/build-userland.sh`, `tools/build-userland.sh --release` and `cargo clippy -p tyrne-user -p tyrne-userland-hello --target aarch64-unknown-none -- -D warnings` passed. Debug and release hello match 117 and 69 bytes and the T-065 digests. The older pre-bridge release image had a different digest before the register-constraint repair. |
| AArch64 BSP | `cargo kernel-build`, `cargo kernel-build-debug`, `cargo kernel-build-release`, `cargo kernel-clippy` and explicit release and console Clippy passed. The debug perf-only and debug/release paired `perf-bench,debug-console` variants built and passed Clippy with their matching userland profiles. |
| Linked FP/SIMD contract | `python3 tools/check-svc-fp-state.py <elf>...` passed all eight candidate BSP combinations and two exact CI-wiring rebuilds. The check at `619fcff` pins both vector branches and the contiguous returning path through ERET. Eleven synthetic disassembly cases demonstrated rejection of missing symbols, branch errors, unexpected FP operations outside the spill, incorrect register width, missing or shifted saves/restores, bad frame addressing, clear errors and unbalanced SP. A malformed object also verified pipeline failure propagation. CI runs the check on both smoke ELFs. |
| Boundary and normal smoke | `tools/check-el0-boundary-tests.sh` ran all four named host checks. `tools/smoke.sh --smp 1 --int --timeout 3` passed all four profile/feature combinations. Add `--release` and/or `--debug-console` to select the other three. |
| Tooling and corpus | `actionlint`, `shellcheck tools/*.sh`, `python3.13 -B tools/check-docs.py` and `python3.13 -B tools/check-repo-footprint.py` passed. Offline fixtures passed 161 parser, 124 metadata, 23 footprint, 29 merge-policy, eight perf and 11 ARM-probe cases. |
| Smoke tooling | `tools/test-qemu-tooling.sh` passed 62 mock argv cases. `tools/test-smoke-gates.sh` passed 52 synthetic trace cases. `tools/probe-smoke-pipeline.sh` produced the required nonzero result and missing-exit diagnostic. Ordinary guest evidence is separate from synthetic traces and historical private marker probes. |

The final candidate retained the seven CI jobs, six required contexts and the informational coverage lane defined in the workflow and versioned policy. Hosted CI at the publication revision and first merged main require the live repository. The above local checks establish the candidate outcome on this host.

The local handoff directory is `../Tyrne-review-evidence/2026-12-12-phase-b2/` relative to this repository root. The final archive `phase-b2-final-evidence.tar.gz` has SHA-256 `9f4d2d57f66aab7fbdb34010854d03fc8d37f32d30378afd2bc6a7326949afb0` and 530 verified payloads. It retains the final matrices, linked checks, exact stack reproduction and three-source timing inputs. Check the outer digest, extract, then run `shasum -a 256 -c SHA256SUMS` from the payload directory. Independent extraction also reproduced the stack results. The earlier round snapshots remain in `phase-b2-local-evidence.tar.gz` (443 payloads) and `phase-b2-candidate-evidence.tar.gz` (512 payloads), with their own outer and inner manifests. The directory is outside the Git worktree in the maintainer's local workspace. A reviewer with a clean clone can independently rebuild the stack bound and regenerate the linked SVC inputs using the [Git-based reproduction](../../guides/review-evidence.md#reproduce-the-pr-50-svc-stack-bound).

### Fault and audit checks

Each ordinary debug/release and feature off/on image recorded two CPU 0 EL0-to-EL1 SVCs. The exit and completion markers appeared in that order, and the greeting appeared once only when enabled. The diagnostic run enabled `-d int,unimp,guest_errors` and sent QEMU's diagnostic stream to a separate file with `-D`. Every profile/feature combination recorded two SVC events, one pre-existing PL011 disabled-UART diagnostic, and zero unexpected CPU exceptions or unimplemented operations. The [retrospective](../reviews/business-reviews/2026-12-12-phase-b2-candidate.md) retains the verbatim serial trace and event count.

The SVC's 272-byte GPR frame and 528-byte FP/SIMD spill occupy 800 bytes of the 4,096-byte task stack. Independent code and security reviewers examined the linked GPR frame pointer, all 128-bit vector saves and restores, FPCR/FPSR and return sequence. The ordinary-image static non-panic bounds include the handler's compiled call paths and the save area. They are 2,000 bytes for debug (2,096 bytes of headroom), 1,264 for release without the console (2,832 bytes), and 1,616 for release with the console (2,480 bytes). The debug perf-only and paired variants each bound at 2,016 bytes (2,080 bytes of headroom). Release perf-only bounds at 1,488 bytes (2,608 bytes) and release paired at 1,984 bytes (2,112 bytes). All eight stack-metadata builds had a matching stock `.text` section. The archive includes the exact call-graph inputs and reproducible bounds. The restored destination stack owns its subsequent work after a switch. Ordinary scalar smoke exercises accepted or rejected calls and exit. The FP/SIMD value contract and parked yield are verified by linked code and source review. IRQ stack high-water and asynchronous preservation are C3 obligations.

At the initial PR revision `72875ee`, source tags in Rust and assembly matched the unsafe-log headings in both directions. That revision has 33 entries, 32 Active and one Removed. From pre-bridge `400dec0` to that revision there are 48 → 93 dated amendments and 180 inserted lines with zero deletions. The PR follow-up adds the opt-in mapper test entry UNSAFE-2026-0034 and append-only review recordings. T-069 supplied five source corrections and Step 11 supplied the boot-storage and vector addenda. The retained historical heading for UNSAFE-2026-0030 still resolves.

### Architecture and review indexes

[All nine architecture chapters](../../architecture/README.md) were checked against the executable source and dated T-075. The scope includes normal boot and loader identity, syscall authority and return status, initialized frame backing, root-bound invalidation, scheduler registration and lifecycle, endpoint capability movement and known timer evidence limits. The architecture index records the coverage of each chapter and the previous T-045/T-046 history. The review families index the [retrospective](../reviews/business-reviews/2026-12-12-phase-b2-candidate.md), [integrated security review](../reviews/security-reviews/2026-12-12-phase-b2-candidate.md), [paired performance comparison](../reviews/performance-optimization-reviews/2026-12-12-phase-b2-candidate.md), and independent Step 12 [code](../reviews/code-reviews/2026-12-12-phase-b2-step12.md) and [security](../reviews/security-reviews/2026-12-12-phase-b2-step12.md) rounds.

## Carry-forwards and integration

- [T-067](../tasks/phase-b2/T-067-adversarial-el0-smoke-image.md) owns the outstanding combined EL0 rejection evidence. The out-of-window, supervisor-page and stale-handle cases currently have host evidence. The maintainer approved retaining the evidence gate before the first production EL0 capability, buffer or untrusted-image expansion. [PR #50 review follow-up](2026-12-12-pr50-review-follow-up.md#t-067-approved-evidence-disposition)

- Keep the generic user-copy frame cache deferred until the first production syscall with a real non-console buffer. The largest measured checked two-page median remained below 3 µs in both profiles. The future design must preserve the full initial probe, live permission checks and backing lifetime. [T-073 measurement](../reviews/performance-optimization-reviews/2026-12-12-phase-b2-user-copy.md)
- The [Phase C readiness index](../../roadmap/phases/phase-c.md#phase-c-readiness-index) lists the SMP, scheduler, IRQ, MMU and lifecycle gates. Both entry ownership gates and same-address-space mutation exclusion precede secondary enablement. Per-task fault containment remains with Phase E. The single-core baseline is recorded in T-074.
- The [optional polish backlog](../../roadmap/phases/phase-b2.md#polish--excellence-opportunities) remains optional. T-036 and T-056 were completed in the historical integration batches. No B.2 implementation task is left unaccounted for.
- Publication and review proceed on the existing `development` candidate. Record the actual PR and its seven hosted jobs. After maintainer merge, verify the merged-main source and hosted gates, rerun the ordinary diagnostic smoke and attach the exact raw markers and event counts. Record the merge and first-main identities separately.
- Complete the T-075 post-merge checklist after explicit acceptance. Promote task records and update `current.md`, the phase index, Phase B.2 and C banners, README, CLAUDE and the append-only ADR-0040 closure note as one authorized bookkeeping change. The verified merged source and completion approval control Phase C opening.
