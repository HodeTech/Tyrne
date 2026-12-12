# Code review 2026-12-12 — C1 secondary startup

- **Change:** [T-079](../../tasks/phase-c/T-079-start-secondary-cores.md), `eb8b932..58cb8d1`.
- **Reviewer:** start_r1_code and start_r1_evidence at `1870b50` with correction checks at `a294bb9`. Fresh start_r2_code and start_r2_evidence at `1e40745` with verification through `58cb8d1`.
- **Risk class:** Security-sensitive. [Separate review](../security-reviews/2026-12-12-phase-c-startup.md).

## Correctness

R1 identified missing size and offset pins, unbounded exclusive operations, a missing test for rejection between validation and admission, and an unsupported multi-peer negative fixture. [ADR-0050](../../../decisions/0050-qemu-secondary-start.md) records the arbitration refinement proposed in `1044a7f` and accepted in `0951c86`. The linked debug and release images now contain a bounded 16-attempt claim followed on failure by one rejection store. There is no exclusive retry in the coordinator. The host model exercises a failed claim even after a valid Ready and after Complete.

R2 reproduced acceptance of a standalone Undefined Instruction diagnostic on the QEMU stream. `19f51d3` checks both streams. `58cb8d1` rejects unsupported topology after allocator or workload markers and documents the assembly ABI. The observer replay at `58cb8d1` passed seven synthetic tests, 75 argument checks and all 28 real guest cases on the same images. Only a comment changed in BSP source. The companion archive `observer-58cb8d1.tar.gz` in the same directory has SHA-256 `32485b92e26e6151538256cfebe5a48e3ced5706644bc2570a9c722a78dc74cc`, with 33 verified payloads.

## Style

A fixed physical entry and typed, board-private request separate executable boot state from the reusable protocol. The SMP runner now finds the pinned LLVM tools independent of the invoking directory, preserves caller-relative images and forwards the optional unimplemented-operation trace.

## Test coverage

Execution on clean `a294bb9` used QEMU 11.1.1 TCG. The guide-only follow-up `1e40745` clarifies the separate exact-SVC check. For each image, 1/2/3/4 CPU boots produced exactly one ordered record per CPU and two EL0 SVCs on CPU 0. The stopped peers were in the linked masked WFE loop. CPU 0 performed zero PSCI calls in uniprocessor boots and 7/10/13 handled HVCs for 2/3/4 CPUs. Two additional single-core EL2 boots passed. Ten controls covered EL2 SMP, five CPUs, an invalid peer token, and rejection of SMP on range and perf images in both profiles. The invalid-token control proves ON independently of the saved PC. Neither core enters a task.

| Profile, console | Reserved frames | SHA-256 |
|---|---:|---|
| Debug off | 192 | `bbbcdc0297892810806a98544026585b015bb83d573c6de8b561bdd7c662f99d` |
| Debug on | 192 | `c720f14e5cb880b3bac226f818a3cbd62f46a991696caff9fa9702d561950370` |
| Release off | 187 | `3658601587c8365902014d46105ec7212968932b00655c216790630bab360efd` |
| Release on | 187 | `7864be71f823c7caf8db76579b0f7b37c60c16c8ddd8ccb295041078116d3275` |

Both console settings passed host tests and workspace Miri excluding the BSP. Format, host, userland, kernel, range and perf Clippy checks passed. The linked SVC checks, four one-core smokes, four perf images, range guest and eight stack builds passed with at least 2064 bytes static SVC margin. Separately, 75 argv, six synthetic observer and 52 smoke fixtures passed, along with the three actual private smoke mutations. The evidence includes the outside-repository run.

## Documentation

[Boot](../../../architecture/boot.md), [HAL](../../../architecture/hal.md), [security](../../../architecture/security-model.md), [runner](../../../guides/run-under-qemu.md), CI guidance and standards describe this exposure. Documentation and footprint checks passed.

## Integration

The local [ADR-0044](../../../decisions/0044-review-evidence-retention.md) archive `../Tyrne-review-evidence/2026-12-12-phase-c/startup-a294bb9.tar.gz` has SHA-256 `4d9e1c601cf921f0947db682b995a94aa9f839702cfa46bdbe80c470120f9e4a`. Fresh extraction verified 186 payloads. The execution-source record distinguishes the measurement SHA from the packaging tip. A separate Ubuntu arm64 QEMU 8.2.2 compatibility subset used the initial images only. Hosted CI remains a PR gate.

## Verdict

**Approve** the corrected C1 startup prerequisite. The parked peers establish no evidence for concurrent dispatch.

**Evidence limit, 2026-12-12.** The reported QEMU 8.2.2 subset has no separately retained raw transcript in the C1 archive. Treat it as a historical observation only. The PR recheck identifies its own QEMU version and scope.
