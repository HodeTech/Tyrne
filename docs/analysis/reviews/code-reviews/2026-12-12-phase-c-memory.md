# Code review 2026-12-12 — C5 shared translation completion

- **Change:** [T-084](../../tasks/phase-c/T-084-complete-cross-core-memory-protocol.md) under [ADR-0054](../../../decisions/0054-shared-translation-completion.md). R1 reviewed `501bdfc` and rechecked `604360d`. Fresh R2 examined `20b6471..604360d` and rechecked `e363155`. The local execution below uses `e363155`.
- **Reviewer:** memory_r1_code and fresh memory_r2_code, supported by memory_r1_evidence and memory_r2_evidence.
- **Risk class:** Security-sensitive. [Separate security review](../security-reviews/2026-12-12-phase-c-memory.md).
- **Unsafe audit cross-reference:** [UNSAFE-2026-0047 through 0049 plus amended 0010, 0023 through 0026, 0030, 0035, 0041, 0042 and 0044](../../../audits/unsafe-log.md).

## Correctness

Fixed membership covers an entrant, leaver or copy already in progress. New admission stops before mutation. CPU 0 verifies the last high access and exact reports before any dependent operation, including reuse. No BOOT task backing changes hands. A terminal observer never resumes. Each consumer keeps the issuing driver for full and address-based discharge.

R1 found a held copy followed by another serializing operation, incomplete wrong-PA and activation controls, a cutoff that could misattribute abort and a post-release oracle that disallowed legitimate IPC startup. The first full run recorded two legal transport probes plus stop and failed the latter control. Clippy also rejected by-reference arguments in the smaller driver variants. The correction moved priming before COPY, added four independent paused observations and physical-identity, generic activation and committed mismatch cases, ordered the late fault after IPC completion, preserved abort on expiry and passed small values directly.

R2 found a second way to claim an observed abort during edit authorization, asymmetric peer SYNC, a missing failed-unmap test and documentation gaps. The controller now takes the observer tail immediately on acquired abort. A dedicated two-core control requires CPU 1 alone to record a cause. The retained-value and translation-fault runs have the same remote SYNC and barriers. Only the writer TLBI is withheld. Check TLBI sites by linked owner in both builds and inject an extra peer site to verify rejection. The existing writer inventory checks every TTBR0 write. Added host pool exhaustion and real pre-admission quarantine under failed rollback.

The first corrected console Miri run failed on an uncontended Busy in C4 test setup. Weak CAS may exhaust its eight attempts even without a competing owner. With eight Miri seeds and 0.85 weak failure probability both affected fixtures reproduced failure before correction and passed afterward. Successful test acquisitions now use the existing bounded helper. Deliberate Busy observations still get one attempt. No production retry was added.

## Style

The shared driver is private to the memory mode. The gate, inventory, cap and arena checks have separate responsibilities. No general user mapper, scheduler slot retirement or executable remapping was added. The same IPC observer checks all healthy combined runs. The procedure names every control and makes missed QMP samples fail visibly.

## Test coverage

On QEMU 11.1.1 TCG Cortex-A72, 28 ordinary guests cover all four profile and console variants, with one local and three each two- and four-CPU runs per variant. Every SMP group observed a work SGI in EL0. Each owner read actual low data, issued user AT probes and checked software results. Shared runs completed 34 commands, 16 broadcasts, one leaf reissue and three verified tree retirements. UP runs used 30 commands and 16 local operations. Final PMM accounting matched the initial sample. These totals exclude unrelated root switches.

Fourteen private cases per profile cover primed load with the break pending and after completion, same-PA permission fault, wrong contents and equal contents at a different PA, wrong rights, delayed and missing acknowledgement, abort before and after release, stale ordinary activation, four paused access races, two committed wrong-root recoveries and the writer abort. At VA 0x800000 the load and store traps require CPU 1, the respective labelled PC and exact ESR 0x96000007 and 0x9600004f. A separate private loader case retained the mapped leaf and four table pages after failed rollback, withdrew the cap and stopped. Host and Miri exhaust the remaining fake-backed pool and reject reissue. They cover serialized admission schedules, token recovery, partial batches and stale generations. Only the guests exercise the hardware instructions under emulation.

| Tested image | ELF SHA-256 |
|---|---|
| debug-memory | `60ebb939bdec1afcc28d1e209ebc27377a9fb802cc20a445921739ede4da68f1` |
| debug-memory-console | `ec87469c575a96121bdb1ede656b749ea2821fc01e2036e4ce2fa56f2abc3aec` |
| release-memory | `cb8066498b07eb83950226be579b45cf4f39d3d7df15b6f7cd4783abb83ef313` |
| release-memory-console | `aa77f49464a25a17179f8b16b797953c6f1c62b3c2b53a8e53554490be39db32` |

Stock, metadata and guest text matched. Maximum compiled bounds in bytes including the 832-byte reservation were run_ready 4,304, timer_entry 2,640, svc_entry 3,648, idle_check 2,560. The smallest remaining margin after the guard was 12,064 bytes. The walker budget includes even the boot PMM among the three possible linked providers. Full compatibility, C3, C4, boundary, negative, documentation and footprint gates passed.

Median virtual counter ticks for ordinary memory runs, grouped across both profiles and console settings, follow. The inclusive sample overlaps the maintenance sample. The interval ends before IPC. The 62.5 MHz guest counter measures emulation and scheduling noise.

| CPUs | Samples | Entire interval | Maintenance | Including reports |
|---|---|---|---|---|
| 1 | 4 | 308906.0 | 5407.5 | 9533.0 |
| 2 | 12 | 560750.5 | 72688.5 | 117562.5 |
| 4 | 12 | 1143219.0 | 116657.0 | 223408.0 |

## Documentation

Updated the HAL contract and walker construction proofs, memory and security chapters, exception handoff, CI and the run guide. The historical audit entries have dated amendments. Instance identity and local invalidation alone are insufficient for C5.

## Integration

[ADR-0044](../../../decisions/0044-review-evidence-retention.md) evidence in `../Tyrne-review-evidence/2026-12-12-phase-c/memory-e363155.tar.gz`, SHA-256 `792a0e2c5245007975eb5a9dd550eeeb82a944820a46d7d645cf89ffdc159c78`, 354 payloads verified after extraction. The archive also separates earlier failures and the Miri stress reproduction from accepted runs. This is local evidence. The hosted CI budget and physical target require independent verification.

## Verdict

**Approve** the corrected T-084 scope. Maintainer integration review remains separate.
