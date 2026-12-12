# T-073 — Decide the console_write copy-path performance items

- **Phase:** B.2
- **Milestone:** Track B.2-6
- **Status:** Done
- **date_done:** 2026-12-12
- **Created:** 2026-10-11
- **Author:** Claude (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-039](T-039-console-write-bounded-spin-and-length-cap.md)
- **Informs:** none
- **ADRs required:** none

---

## User story

As the maintainer, I want the two known redundant page-table walks in the user-copy path either removed with evidence or explicitly deferred with a measurement and a trigger, so that a deliberate safety-over-performance tradeoff is a recorded decision rather than a forgotten finding.

## Context

Opened under [ADR-0040](../../../decisions/0040-phase-b2-consolidation-bridge.md). Track B.2-6 of [`phase-b2.md`](../../../roadmap/phases/phase-b2.md) holds two low-severity items that the source review itself calls deliberate: (1) `console_write` probes the whole user range with `probe_user_pages` and then, per chunk, `copy_from_user` probes and re-validates again (`kernel/src/syscall/dispatch.rs`, probe at lines 252-262 and the chunk loop to line 300), so every page is translated more than once; (2) `copy_from_user` and `copy_to_user` walk the page table twice per page — once in `probe_user_pages` (`kernel/src/syscall/user_access.rs` lines 140-170) and again in pass 2 (`:199` onward, translate at about `:213`). The phase's own acceptance rule is: "either fixed, or explicitly deferred with a one-line profiling note, once Track B.2-3's `console_write` length cap lands" — hence the dependency on [T-039](T-039-console-write-bounded-spin-and-length-cap.md), which bounds the worst-case iteration count. The only syscall caller today is the default-off `debug-console` feature.

## Acceptance criteria

- [x] A measurement is recorded before any change: cost of `console_write` and of the user-copy path at several lengths (one byte, one aligned page, an uneven cross-page range and the 4,096-byte cap crossing a page boundary), taken with a measurement-only BSP extension using `perf-bench` with `debug-console` and the T-029 timer pattern and the same-host control required by the [performance master plan](../../reviews/performance-optimization-reviews/master-plan.md); extend the micro-bench only if the existing ones cannot isolate the path.
- [x] **Decision recorded** for each of the two items — implement now or defer — in this task's review history, with the measurement as evidence.
- [x] If item 1 is implemented: the chunk loop skips the chunk-level re-probe while keeping the chunk-level re-validation; the all-or-nothing guarantee is preserved and pinned by a test (a fault on a later page emits nothing); existing `console_write` tests are unchanged and pass.
- [x] If item 2 is implemented: `probe_user_pages` caches the resolved `PhysFrame` per page in a small fixed-size buffer so the copy pass consumes it instead of re-translating, keeping the cheap `USER`-bit re-check; the copy-path unit tests pass unchanged; Miri is clean; the UNSAFE-2026-0030 audit entry gets an Amendment if either `unsafe` site moves. This branch of the decision does not apply because the cache was deferred.
- [x] If an item is deferred: a one-line note with the measurement and the trigger ("before the first production syscall that carries a real, non-console buffer") is added where the next implementer will see it — the module documentation of `user_access.rs` and this task's review history — and the item is listed as a carry-forward for the closure ([T-075](T-075-phase-b2-closure.md)).
- [x] Whatever is chosen, a before/after (or deferral) summary of the measurement is in the review history; no security property changes (`probe` still runs before any byte moves; DEVICE and non-`USER` pages still fault).

## Out of scope

- The unbounded per-byte spin and the length cap — [T-039](T-039-console-write-bounded-spin-and-length-cap.md).
- Hardening the copy path (DEVICE exclusion, zero-length probe) — [T-043](T-043-user-access-hardening.md); de-duplicating the two copy loops — [T-060](T-060-user-access-walk-helper-dedup.md).
- Optimising anything outside the user-copy and `console_write` path.

## Approach

Profile first; the review's own recommendation is "profile first". If the measured cost on the debug-only path is negligible, record the deferral and stop — that is a complete outcome for this task. If an item is implemented, change one thing at a time and re-measure. Sequence relative to [T-060](T-060-user-access-walk-helper-dedup.md): if the two copy loops have already been merged into one walk helper, implement the cache there once.

## Definition of done

- [x] `cargo fmt --all -- --check`, `cargo host-clippy`, `cargo kernel-clippy` clean (if code changes).
- [x] `cargo host-test` passes; `cargo miri test -p tyrne-hal -p tyrne-kernel -p tyrne-test-hal` clean if code changes.
- [x] `tools/smoke.sh --int` PASS if code changes.
- [x] Commit message follows [`commit-style.md`](../../../standards/commit-style.md) with `Refs: ADR-0040`.
- [x] Task status updated to `In Review`; [`current.md`](../../../roadmap/current.md) updated.

## Design notes

- **Location re-verification (2026-10-11, HEAD `400dec0`):** the `console_write` probe and chunk loop in `dispatch.rs` (lines 252-300) and the probe and pass-2 translate in `user_access.rs` (lines 140-218) match the tree. `probe_user_pages` is also the function [T-043](T-043-user-access-hardening.md) hardens (its zero-length case), so land T-043 first or rebase carefully.
- **Decision:** reuse the full console probe and preserve generic two-pass validation. See the measured decision below.
- The optimization decision depends on measured cost and preservation of the copy invariants.

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-10-11 | Claude (AI agent) | opened under ADR-0040; status Draft |
| 2026-12-12 | Delegated measurement plan | Time the QEMU MMU user-read copy and the accepted dispatcher path with a controlled sink on the same PMM-backed image and stack. Use the trusted measurement task before dispatch begins. Record baseline before changing either path. |
| 2026-12-12 | Independent code and security reviews | [Two code rounds](../../reviews/code-reviews/2026-12-12-phase-b2-step9.md) and [two security rounds](../../reviews/security-reviews/2026-12-12-phase-b2-step9.md) complete. Corrected source verified through `6551167`. |

**Measurement hypothesis.** A whole-range probe followed by retranslation at each chunk can remove one walk per 256-byte chunk. Estimate 20–40% lower dispatch time for the full page cases and 10–30% for one byte in this controlled-sink benchmark. Standalone user-copy work should stay within baseline variation. Preserve the full probe, the chunk range check and the immediate translation and permission recheck.

The measurement-only baseline at `03626ae` gave aligned-page copy and dispatcher medians of 1,210 and 7,660 ns in debug, and 946 and 3,208 ns in release. Across seven QEMU runs per profile, the controlled dispatch measurement consistently exceeded standalone copying. Evaluate a console-only path that reuses the complete probe already performed by the dispatcher. It keeps the per-chunk range check, performs a fresh per-page translation and checks all leaf permissions immediately before reading. The standalone helpers retain their original full-range probe and recheck contract.

### Measured decision — 2026-12-12

- **Item 1, implement.** [The paired performance review](../../reviews/performance-optimization-reviews/2026-12-12-phase-b2-user-copy.md) records a controlled dispatch median reduction of 19–39% in debug and 23–29% in release across the four workloads. The full request is probed before output, and each copied page is translated and permission-checked immediately before the read. The later-page regression asserts zero output even when the first full chunk is readable.
- **Item 2, defer.** The largest two-page checked read measured 2,832 ns in debug and 2,335 ns in release on the controlled host. Keep both generic passes and the immediate permission checks. The next decision is required before the first production syscall that carries a real, non-console buffer. The trigger is in [the copy module](../../../../kernel/src/syscall/user_access.rs) and [the closure carry-forward](T-075-phase-b2-closure.md#carry-forwards).
- The first release comparison was affected by different timing-loop inlining. The final matched call boundary and the deterministic guest-clock check are recorded in the review.

The Round 1 diagnostic fix preserved the instruction-clock results in both profiles. The [follow-up comparison](../../reviews/performance-optimization-reviews/2026-12-12-phase-b2-user-copy.md#diagnostic-isolation-follow-up) records the exact comparison recipe and the debug wall-clock variation.

### Completion — 2026-12-12

The maintainer authorized completion after [PR 50 integration and verification](../../reports/2026-12-12-pr50-merged-source.md) at `ad62fca`.
