# PR 51 merged-source verification and Phase C handoff

The maintainer merged [PR 51](https://github.com/HodeTech/Tyrne/pull/51) into `main` at 20:01:40 UTC on 2026-12-12 and explicitly authorized completion after the merge.
The [independent review](2026-12-12-pr51-approval.md), hosted results and local replay below complete [T-085](../tasks/phase-c/T-085-verify-phase-c-integration.md).
All [nine tasks](../tasks/phase-c/README.md) are Done and Phase C is closed for the fixed QEMU workload.

## Source and first main run

| Object | Git identity |
|---|---|
| B.2 merge and sole parent | `ad62fcad9c2e32721e55745b757413b25b05d5e3` |
| Reviewed development head | `b1fbafd882ec94e0fa47aee6100088d45427af74` |
| [Verified squash](https://github.com/HodeTech/Tyrne/commit/c9f97e28c20399f2e90ebbfde4af521801da0604) | `c9f97e28c20399f2e90ebbfde4af521801da0604` |
| Identical head and merge tree | `9205bea336b08fdfe8a3d3fc1b30e810d43607cd` |

GitHub attributed the merge to @cemililik and reported a valid signature.
The PR comprised 103 commits and changed 240 files.
The maintainer's instruction after integration supplies the completion authorization required by [ADR-0049](../../decisions/0049-phase-c-reviewed-delivery.md). No separate GitHub approval event is inferred.
The review thread was resolved. Local `development` recorded both histories at `cc2b123` without changing their common tree.

The [head push](https://github.com/HodeTech/Tyrne/actions/runs/49007976332) and [PR run](https://github.com/HodeTech/Tyrne/actions/runs/49007981727) each passed seven jobs.
The [first main push](https://github.com/HodeTech/Tyrne/actions/runs/49019702402) was created at 20:01:43 UTC on the squash SHA. Attempt one passed all seven jobs.
All seven job IDs matched the successful GitHub Actions check runs on the commit. The required jobs cover the combined format, Clippy and host suite, the bare-metal build, stable Rust, Miri, native ARM64 with Miri and QEMU. Coverage is informational.
The [performance workflow](../../../.github/workflows/performance.yml) does not run on a main push. The [earlier measurement job](https://github.com/HodeTech/Tyrne/actions/runs/49006419434) belongs to `a1e1418`.

### Approval dispositions

The independent reviewer checked 100 acceptance and definition-of-done items in the pre-promotion snapshot.
The verified comparison, hosted outcome, explicit authorization and [hardware handoff](#hardware-handoff) resolve V95.
The nine commit-metadata qualifications share one disposition.
Git parses only `Refs: T-083, T-085` at the end of the signed squash. The original per-commit audit, decision and review references survive in the body and development history.
Keep the [historical trailer map](2026-12-12-pr51-recheck.md#historical-trailers), [amendment register](../../audits/unsafe-log.md#pr-51-amendment-register-2026-12-12) and [two-round review record](2026-12-12-pr51-second-review.md#review-history).
Record this as a process deviation and check the final trailer block before future squash merges. The published history stays intact.
The ADR-0055 and ADR-0056 ordering deviation remains documented in the [delivery record](../../decisions/0049-phase-c-reviewed-delivery.md#delivery-record-for-pr-51-2026-12-12).

## Exact-merge rechecks

Two independent exports used `git archive c9f97e28c20399f2e90ebbfde4af521801da0604`, macOS ARM64, nightly 2026-01-15 and QEMU 11.1.1 TCG.
The [independent gates](2026-12-12-pr51-approval.md) include the initial missing userland build input and its successful correction.
Default workspace line coverage was 96.50%, down from 96.52% on `ff81d4f`, with 378 instead of 376 missed lines out of 10,791. The console selection stayed at 96.97%.
Miri checks the host paths with the documented integer-to-pointer limitations. It cannot validate target assembly.

The closure export built matching debug and release userland for four ordinary configurations.
Each passed `tools/check-smp.py` at 1, 2, 3 and 4 CPUs and the linked SVC FP-state check.
For each one-CPU replay, `-d int,unimp,guest_errors` recorded exactly two SVC exceptions from EL0, no unexpected exception and one existing disabled-UART diagnostic.
The [business review](../reviews/business-reviews/2026-12-12-phase-c-closure.md#what-landed) includes the complete debug console trace.
The independent review separately exercised six ordinary boots and recorded its own ELF digests.

| Closure ELF | SHA-256 |
|---|---|
| Debug console on | `95b5ac13462ef4261c3f97e3ba49d231faa2e6434e14644e63e2b97f954a4961` |
| Debug console off | `8410f4492ba1a38e742ea86d5bd57b30d5f167e4eb3cff508be4e7c3ee297e65` |
| Release console on | `3860c0f28724219c13a27feed1584a5e29207f034b21365f2c2a7b41503fbfa4` |
| Release console off | `56a2553257459f5a87542b707896c75898b2c12ee2028f2cb1e115ed468a03e1` |

The four full ELF hashes differ from the [second corrective packet](2026-12-12-pr51-second-review.md#local-recovery).
Each corresponding `.text` section compared byte-for-byte equal using the pinned LLVM tools.
Only documentation and [one host fixture](2026-12-12-pr51-second-review.md#arm64-miri-fixture-follow-up) changed from `ff81d4f` through the squash.
The earlier [dedicated guest results](2026-12-12-pr51-second-review.md#final-local-verification) retain their original source, including 60 preemption, 66 remote IPC and 72 memory executions.
The ordinary smoke runs verify compatibility. The dedicated modes in the [main QEMU job](https://github.com/HodeTech/Tyrne/actions/runs/49019702402/job/150778114335) exercise the concurrent contracts on the merge.

## Architecture and review inventory

The [architecture index](../../architecture/README.md) and all nine T-085 markers identify the merge.
The comparison covered the production-source delta since the previous markers, the chapter descriptions and these implementation anchors on the squash.

| Chapter | Checked behavior and source |
|---|---|
| Overview | [Boot and mode selection](../../../bsp-qemu-virt/src/main.rs) keep the ordinary cooperative demo distinct from the dedicated run images. |
| Boot | [Admission](../../../bsp-qemu-virt/src/startup.rs) and [peer entry](../../../bsp-qemu-virt/src/secondary.s) match the per-CPU readiness and stack checks. |
| HAL | [Timer programming](../../../bsp-qemu-virt/src/cpu.rs) checks the owner. [GIC acknowledgement](../../../bsp-qemu-virt/src/gic.rs) keeps the complete token. |
| Scheduler | [Pinned selection](../../../kernel/src/sched/pinned.rs) rotates eligible slots. [Run admission](../../../bsp-qemu-virt/src/run.rs) owns the release boundary. |
| IPC | [Notification](../../../bsp-qemu-virt/src/wake.rs) follows unlock. [Retirement](../../../kernel/src/ipc/pinned.rs) distinguishes drained and quarantined deliveries. |
| Exceptions | [Run vectors](../../../bsp-qemu-virt/src/run_vectors.s) and [dispatch](../../../bsp-qemu-virt/src/preempt.rs) preserve the dedicated frame contract. The ordinary return passed the four linked checks. |
| Memory management | The [isolated manager](../../../kernel/src/mm/address_space/isolated.rs) claims once per boot with a finite budget. Retirement requires no live leaves and a completed detach and sweep. |
| Task loader | [Image loading and rollback](../../../kernel/src/obj/task_loader.rs) retain the failed-cleanup boundary. The source contains 44 loader tests. |
| Security model | [Caller binding](../../../bsp-qemu-virt/src/syscall.rs) and the [reviewed controls](2026-12-12-phase-c-checklist.md#second-corrective-candidate) apply to trusted images. K5 keeps terminal exhaustion explicit. |

All 37 dated Phase C records in the 2026-12-12 closure set appear once each in their own index. The set includes eight business reviews, 14 code reviews, 14 security reviews and one performance review.
The [review index](../reviews/README.md) connects the business, code, security and performance records, with individual milestone reviews in their own families.
The [unsafe log](../../audits/unsafe-log.md) has 48 Active entries and one Removed.
The [59 readiness dispositions](../../roadmap/phases/phase-c.md#phase-c-readiness-index) retain deferred exposure conditions and withdrawn alternatives.

## Hardware handoff

[D8](../../roadmap/phases/phase-d.md#milestone-d8--qemu-parity-on-pi-4) must compare the exact Pi 4 build with the integrated `c9f97e2` baseline above, including A6, B6 and **all C1–C5 behavior**.
Record later source changes, board revision, firmware, configuration, toolchain, image identities and independent observations.
The [physical matrix](2026-12-12-phase-c-verification.md#hardware-handoff) includes entry state and secondary startup, register and timer behavior, GIC source and acknowledgement, idle wake, remote IPC, stop, cache visibility, translation completion and backing reuse.
Repeat stack checks for the actual binaries. Verify data-cache cleaning and instruction-cache synchronization before executing copied code on each relevant CPU.
Start with [T-086](../tasks/phase-d/T-086-decide-pi4-boot-flow.md) before [T-087](../tasks/phase-d/T-087-scaffold-pi4-bsp.md).

- Before dynamic workload admission, resource recovery or domain restart, revisit terminal exhaustion, reclamation and generation lifetime.
- Before broader user authority, image trust or user buffers, repeat the [EL0 exposure gates](../../roadmap/phases/phase-c.md#execution-order-and-exposure-gates) and address privileged aliases and revocation in the affected scope. Reassess memory reuse before DMA.
- At the next performance comparison repeat the [paired workloads](2026-12-12-pr51-second-review.md#fresh-one-cpu-measurements). The 60 debug pairs measured a 49.0% increase from B.2 in median high-half entry to completion. That emulator interval excludes earlier boot and cannot predict board latency.

## Private recovery

The [PR 51 access procedure](2026-12-12-pr51-recheck.md#evidence-access-and-recovery) applies to `2026-12-12-pr51-merged/pr51-c9f97e2.tar.gz`.
SHA-256 is `60bc8b552f0aec157ff0792d4b590339bd648405ee79df26b8996e942e88fde0`.
Both copies passed independent extraction, outer digest verification and all 68 manifest checks.
Read `NOTES`, `source`, `approval-logs/`, `run`, `event-summary`, `text-digests` and `old-archives`.
The preceding 21 archives also passed both recoveries, covering 5,616 manifest entries per copy.
Both private roots share one host and can be lost together. No raw packet was published.
The [storage exception](../tasks/phase-c/T-085-verify-phase-c-integration.md#pr-51-scope-decisions-2026-12-12) ends with this delivery.
