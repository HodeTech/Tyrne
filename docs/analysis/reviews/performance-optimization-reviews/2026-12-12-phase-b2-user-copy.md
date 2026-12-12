# Performance review 2026-12-12 — Console write and checked user copy

- **Concern:** The console syscall repeated a page-table probe in every 256-byte chunk after probing the complete request.
- **Scope:** [T-073](../../tasks/phase-b2/T-073-console-write-copy-path-performance-decision.md) and the paired `perf-bench,debug-console` QEMU build.
- **Hypothesis:** Removing the repeated initial chunk probe reduces dispatch time by 20–40% for page-sized inputs and 10–30% for one byte. The generic two-pass read retains its cost within run-to-run variation.
- **Reviewer:** Implementing agent. Independent code and security review records accompany the step.

## Baseline

The measurement-only baseline `03626ae` first ran before the console change. Its seven samples per profile gave aligned-page copy and dispatch medians of 1,210 and 7,660 ns in debug and 946 and 3,208 ns in release. The plan and estimate were recorded in `4c81847` before implementing the optimization.

The first controlled paired run uses `03626ae` with only [the same measurement source](../../../../bsp-qemu-virt/src/perf_user_copy.rs) taken from `dfb0e61`, and unmodified source `dfb0e61`. Both builds used Rust `1.94.0-nightly (86a49fd71 2026-01-14)`, QEMU 11.1.1 TCG on the same Apple Silicon host, one emulated Cortex-A72 and 128 MiB RAM. Seven separate guest runs per build and profile alternated which build ran first. Each bucket uses 128 warmups and 2,048 timed calls measured with the EL1 counter pattern from T-029. Another run per build and profile uses `-icount shift=0,sleep=off` to compare deterministic guest-time work.

The caller reads from the benchmark task's initialized code and stack pages through its live QEMU page tables. The console measurement includes capability, range and permission checks, copying and the successful acceptance result. Its sink absorbs the submitted bytes, isolating CPU work from UART throughput. Both sample routines run at EL1 before starting tasks. The results characterize the checked kernel operations in emulation. Physical CPU latency, UART transmission and EL0 exception entry and return require separate measurements.

To reproduce the paired comparison, export the two revisions with `git archive` and copy `dfb0e61:bsp-qemu-virt/src/perf_user_copy.rs` into the baseline archive. For each profile, run `tools/build-userland.sh` and build the matching BSP with `cargo build --target aarch64-unknown-none -p tyrne-bsp-qemu-virt --features perf-bench,debug-console`. Pass `--release` to both commands for the release case. Run until `tyrne: perf-bench complete`, capture the four `tyrne: perf user-copy` lines, then stop the guest.

```bash
qemu-system-aarch64 -M virt -cpu cortex-a72 -m 128M -smp 1 \
  -display none -monitor none -serial "file:$trace" -kernel "$elf"
```

## Hotspot

1. Complete-range probing happens once before the first sink call. The old chunk loop then entered the general checked-copy helper, which repeated the initial probe for every chunk and still translated each page before copying. A page-aligned 4,096-byte call submits sixteen 256-byte chunks from the same page.
2. The standalone generic copy helpers use a complete initial probe and another walk while copying. The generic contract has no console-specific size cap. The measured standalone read across two pages costs under 3 µs in both profiles. The console is the only production path copying a syscall buffer and now has its own bounded path.

## Proposal

Reuse the full console probe, keep explicit window validation per chunk and translate and check USER and DEVICE immediately before each read. Keep the generic copy helpers' full probe and live translation checks. Reconsider frame caching before the first production syscall that carries a real, non-console buffer. A generic cache would need an explicit bound or an allocation policy while preserving the full-range rejection and backing guarantees.

## Measurement

Cells show minimum / median / maximum ns per call from the seven wall-clock samples. Positive percentages are reductions in the accepted dispatch median.

| Profile | Input | Baseline copy | Candidate copy | Baseline dispatch | Candidate dispatch | Reduction |
|---|---|---:|---:|---:|---:|---:|
| Debug | 1 byte | 370 / 377 / 397 | 344 / 373 / 386 | 819 / 842 / 879 | 655 / 680 / 685 | 19% |
| Debug | aligned page | 1,241 / 1,270 / 1,300 | 1,232 / 1,259 / 1,279 | 7,634 / 7,676 / 7,788 | 4,620 / 4,685 / 4,912 | 39% |
| Debug | 257 bytes at offset 4,095 | 874 / 892 / 966 | 887 / 912 / 931 | 1,893 / 1,934 / 1,986 | 1,338 / 1,382 / 1,400 | 29% |
| Debug | 4,096 bytes at offset 1 | 2,797 / 2,826 / 2,845 | 2,805 / 2,832 / 2,860 | 9,327 / 9,399 / 9,784 | 6,293 / 6,348 / 6,417 | 32% |
| Release | 1 byte | 138 / 142 / 166 | 120 / 123 / 128 | 348 / 362 / 393 | 262 / 264 / 276 | 27% |
| Release | aligned page | 1,041 / 1,067 / 1,097 | 1,032 / 1,039 / 1,069 | 3,264 / 3,288 / 3,523 | 2,280 / 2,348 / 2,388 | 29% |
| Release | 257 bytes at offset 4,095 | 342 / 345 / 389 | 317 / 322 / 362 | 752 / 761 / 847 | 543 / 548 / 558 | 28% |
| Release | 4,096 bytes at offset 1 | 2,316 / 2,332 / 2,344 | 2,306 / 2,335 / 2,348 | 4,575 / 4,614 / 4,631 | 3,491 / 3,543 / 3,581 | 23% |

The instruction-clock values, in the same input order, are:

| Profile | Baseline → candidate copy | Baseline → candidate dispatch |
|---|---|---|
| Debug | 508 / 2,566 / 1,656 / 12,202 → same | 1,219 / 11,002 / 3,054 / 20,840 → 1,002 / 7,485 / 2,431 / 17,137 |
| Release | 272 / 2,330 / 1,214 / 11,760 → 255 / 2,313 / 1,196 / 11,742 | 692 / 6,995 / 1,991 / 16,529 → 566 / 5,069 / 1,659 / 14,517 |

The first comparison of `03626ae` and `5b06f0a` showed a release standalone crossing increase from 244 to 332 ns (instruction clock 1,010 to 1,204). Aligning the diagnostic buffer to 16 bytes left that effect. The release disassembly showed the baseline compiler inlined and specialized the checked-copy operation into the repeated timing loop while the candidate called a separate closure. A diagnostic-only call boundary applied identically to both builds keeps measurement context comparable. Under that control the release crossing median is 345 → 322 ns and the instruction clock is 1,214 → 1,196. Other release copy medians range from a 13% reduction to a 0.1% increase. Debug instruction-clock counts match exactly, and the small debug wall-clock differences fall within overlapping bands. The matched comparison supports the expected dispatch reduction without evidence of an increased generic copy cost.

### Diagnostic isolation follow-up

The Round 1 fix `e794132` gave the trusted EL1 measurement a separate caller that cannot yield or exit an actual task. The refreshed same-host control archives `e794132` twice and restores the old copy module from `03626ae` and the pre-reuse dispatcher hunks from `5b06f0a^` in one archive. The two trees share the corrected benchmark source and identical arguments.

| Profile | Generic copy medians, baseline → candidate | Accepted dispatcher medians, baseline → candidate |
|---|---|---|
| Debug | 357 → 427, 1,224 → 1,272, 802 → 941, 2,725 → 2,875 | 776 → 663, 7,364 → 4,772, 1,809 → 1,349, 9,008 → 6,298 |
| Release | 142 → 123, 1,063 → 1,026, 341 → 320, 2,316 → 2,325 | 349 → 264, 3,254 → 2,323, 744 → 544, 4,553 → 3,534 |

Both new instruction-clock results match the table above element for element. The extra debug wall-clock sample set showed higher generic-copy medians despite identical instruction-clock counts. The earlier matched call-boundary comparison had overlapping debug bands. The extra wall-clock differences have no established cause. The stable instruction-clock evidence and both wall-clock comparisons show a reduction in the accepted dispatch path.

## Regression check

The late-fault regression preserves a complete valid first chunk and an unmapped later page, asserting a rejected request with zero bytes submitted. The four named host checks and the existing console tests passed. The generic read and write tests ran under Miri. The debug and release guests passed with the console feature off and on, each with two EL0 SVCs, clean exit and completion, the expected greeting count and byte-identical embedded hello artifacts. The measurement-only code remains gated on both explicit features.

The shared read byte move and the two caller proofs are covered by [UNSAFE-2026-0030](../../../audits/unsafe-log.md#unsafe-2026-0030--validated-copy-fromto-user-byte-move-via-coreptrcopy_nonoverlapping). The diagnostic borrow of initialized boot state is covered by [UNSAFE-2026-0010](../../../audits/unsafe-log.md#unsafe-2026-0010--unsafe-impl-sync-for-staticcellt). Generic copying keeps both walks and the DEVICE and USER checks, with WRITE additionally required for copy-out. A rejected full probe still precedes all byte moves and sink calls.

## Verdict

**Merge**, subject to the independent reviews and the Phase B.2 integration gate. Implement the console-only probe reuse in `5b06f0a`. Carry the generic translation caching decision forward to the first production syscall that carries a real, non-console buffer. The current workload has no generic production pointer caller and the observed two-page checked read does not justify adding cache storage and a new range policy.
