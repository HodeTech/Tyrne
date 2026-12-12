# Phase C security checklist recheck

On 2026-12-12, a dedicated Codex records reviewer rechecked the Phase C security checklist in response to PR #51 finding P1-02. This addendum records explicit control dispositions for the 13 security reviews added by the PR and for the inherited advisory preflight. It preserves their original scopes and verdicts, including where the candidate review identifies a gap.

The original findings and verdicts below refer to `b853420`. See the [second corrective candidate](#second-corrective-candidate) for a separate source-bound result.

## Scope and provenance

The candidate comparison is `ad62fcad9c2e32721e55745b757413b25b05d5e3..b853420b7df03abb731e84dff0ae047da84fb5ab`. The recheck used Git objects for the pinned source and design deltas, the original security records and their paired code and evidence records, and the documented integration results. It was separate from implementation and ordinary code review. No new guest execution backs this addendum. The matrix uses the 32 controls from the [security standard](../../standards/security-review.md#security-review-checklist) and marks the additional typed-exhaustion control from the [security master plan](../reviews/security-reviews/master-plan.md#4-kernel-mode-discipline) as K5.

**Evidence attribution.** Integration R1 reviewed `4cb5913` and rechecked production at `35bd4e610b34194a928a155ecab2bee84c5cc20f`. R2 reviewed that source and verified the observer, private fixture and performance harness changes at `41d169702da847d1c632463d3f839a626b9e1a46`. The delta from `35bd4e6` to `41d1697` contains four files under `tools/` and documentation. The delta from `41d1697` to `b853420` contains documentation. `b853420` records the local verdicts and is the reviewed PR head in this addendum. The full historical 14-group run belongs to `35bd4e6`. The focused replay of 50 remote IPC and 56 memory guests belongs to `41d1697`, with the same production source. The single-vCPU boot comparison is also on `41d1697`. The earlier `35bd4e6` boot measurement lacks a verified effective topology. [Integration verification](2026-12-12-phase-c-verification.md#second-round-recheck), [integration code and evidence review](../reviews/code-reviews/2026-12-12-phase-c-integration.md), [R2 boot comparison](perf-baseline-2026-12-12-phase-c-41d1697.md).

**Archive access.** The two local integration archives' outer SHA-256 values matched the published values in the verification packet. This recheck also streamed all 575 and 91 payloads respectively and matched each complete member set to its own `SHA256SUMS`. The packet separately records fresh extraction at the time of review. Those checks attest to byte integrity. At `b853420`, the documented path is beside the working repository and the packet provides no independent durable recovery location a clean-clone reviewer can access. The Actions copy expires. Evidence portability and retention remain an open finding for that snapshot under [ADR-0044](../../decisions/0044-review-evidence-retention.md). [Archive inventory and digests](2026-12-12-phase-c-verification.md#evidence-recovery), [CI artifact retention](https://github.com/HodeTech/Tyrne/blob/b853420b7df03abb731e84dff0ae047da84fb5ab/.github/workflows/ci.yml#L378-L385).

**Reviewer attribution.** The roles, scope and revision bindings below come from the security records, paired code records and recording-commit `Security-Review:` trailers. The records describe the Phase C implementation rounds as distinct agents and name the recorded reviewers. Their role labels and trailers provide attribution. The reviewed corpus provides no durable per-round agent or session attestation that independently establishes the fresh-session claims. This recheck used one assigned records reviewer. The earlier advisory preflight also explicitly used one agent after a deliberate context switch. The milestone business report's sequential roles describe the assembly of the business record. [ADR-0049 review procedure](../../decisions/0049-phase-c-reviewed-delivery.md#decision-outcome), [C1 business participants](../reviews/business-reviews/2026-12-12-phase-c1.md), [advisory preflight](../reviews/security-reviews/2026-12-12-phase-c-preflight.md).

## Integrated candidate controls

An `OK` applies within the fixed trusted QEMU workload and the cited exposure. `flagged` identifies a candidate discrepancy, a missing assurance obligation or a documented exception to a checklist requirement. `N/A` identifies an operation absent from the scoped change, with the reason in the row. Per-review mappings follow the matrix. Design dispositions assess the proposed contracts at their recorded revisions.

### Capability correctness

| Control | Outcome | Reason and evidence |
|---|---|---|
| C1. Require capability authority for privileged operations | OK | The caller's table mediates object operations. C5 now uses a private management cap for edits. BSP-controlled PSCI, local interrupt handling and attached hardware remain on the trusted side. [Dispatch](../../../kernel/src/syscall/dispatch.rs), [C5 manager](../../../kernel/src/mm/address_space/isolated.rs). |
| C2. Use the narrowest sufficient capability | OK | Separate SEND and RECV leaf grants carry only their own operation. The moved Task ticket carries TRANSFER alone. The console right is separate and opt-in. [C4 grant contract](../../decisions/0053-cross-core-ipc.md), [pinned grant](../../../kernel/src/ipc/pinned.rs), [security model](../../architecture/security-model.md#c4-authority-and-privileged-mapping-assessment). |
| C3. Check before effects and avoid failed-check state disclosure | OK | Caller-local checks precede competition and queue change. Notification follows commit. Stale cap, bad transfer and wrong-root controls preserve queue state or stop before dispatch. This outcome covers the described effects. The security model records the timing-side-channel limit. [IPC transaction](../../../kernel/src/ipc/mod.rs), [dispatch](../../../kernel/src/syscall/dispatch.rs), [guest evidence](2026-12-12-phase-c-verification.md#bounded-guest-evidence), [side channels](../../architecture/security-model.md#side-channels). |
| C4. Move transferred authority without cloning | OK | Commit takes one leaf. Pending delivery keeps that authority through full table and receiver retirement. The return witness performs one transfer and then repeats IPC without the ticket. [Pinned domain](../../../kernel/src/ipc/pinned.rs), [C4 review](../reviews/security-reviews/2026-12-12-phase-c-remote.md). |
| C5. Require explicit authority for intended duplication | N/A | Phase C adds no duplication syscall and the fixed endpoint inventory carries no DUPLICATE grant. The pre-existing capability table policy still applies. [Capabilities ADR](../../decisions/0014-capability-representation.md), [C4 authority inventory](../../architecture/security-model.md#c4-authority-and-privileged-mapping-assessment). |
| C6. Make applicable revocation atomic | OK | C3/C4 seal a retiring receiver and update its waiting state within one domain transaction. C5 retires the sole cap and its live object inside the exclusive management owner after detach. General cross-table clawback remains deferred. [Pinned retirement](../../../kernel/src/ipc/pinned.rs), [isolated retirement](../../../kernel/src/mm/address_space/isolated.rs), [ADR-0023](../../decisions/0023-cross-table-capability-revocation-policy.md). |

### Trust boundaries

| Control | Outcome | Reason and evidence |
|---|---|---|
| T1. Validate userspace inputs before use | flagged | Pinned entry checks identity, mode and regime before dispatch or return, and the ABI validates operation-specific words. The cooperative vector routes current-EL and lower-EL SVC64 to the same trampoline, where the frame's saved mode is not checked before the Rust dispatch. The fixed embedded workload is the evidence boundary. Origin checking remains a candidate hardening gap. [Cooperative vector at PR head](https://github.com/HodeTech/Tyrne/blob/b853420b7df03abb731e84dff0ae047da84fb5ab/bsp-qemu-virt/src/vectors.s#L145-L156), [pinned preemption review](../reviews/security-reviews/2026-12-12-phase-c-preempt.md). |
| T2. Dereference userspace pointers only through validated mappings | OK | The access path checks the caller's live address space and validates each mapping before copying. The C5 EL1 direct-map copies use a separate checked lease for the entire access. [User access](../../../kernel/src/syscall/user_access.rs), [C5 review](../reviews/security-reviews/2026-12-12-phase-c-memory.md). |
| T3. Check actual mapped buffer lengths | OK | Checked range arithmetic, a 4,096-byte console cap and per-page properties gate the full copy before output. The guest evidence distinguishes a mapped leaf outside the window, a partial mapping and non-user memory. [User access](../../../kernel/src/syscall/user_access.rs), [integration boundary evidence](2026-12-12-phase-c-verification.md#bounded-guest-evidence). |
| T4. Decode userspace messages into typed structures | OK | SVC registers enter typed ABI decoding and produce `Message` and optional capability fields. Payload words stay opaque. The privileged code does not interpret a caller-supplied pointer as an IPC message. [ABI](../../../kernel/src/syscall/abi.rs), [dispatch](../../../kernel/src/syscall/dispatch.rs). |
| T5. Transfer only sender-held and explicitly offered authority | OK | The local table and transfer right are checked before commit. The exact live receiver owns delivery. The fixed transfer witness and the stale live-endpoint control exercise both outcomes. [Pinned domain](../../../kernel/src/ipc/pinned.rs), [C3 review](../reviews/security-reviews/2026-12-12-phase-c-preempt.md), [C4 review](../reviews/security-reviews/2026-12-12-phase-c-remote.md). |

### Memory safety

| Control | Outcome | Reason and evidence |
|---|---|---|
| M1. Justify and audit every new `unsafe` | flagged | The 49-ID inventory and 458 source references are reconciled in the packet. The feature-built `check_frozen` has an `unsafe extern` declaration without its adjacent declaration-specific rationale and audit citation at PR head. The constructor's later `SAFETY:` comment covers a different operation. Some historical audit amendments also lack the required commit identification in the heading. [Declaration at PR head](https://github.com/HodeTech/Tyrne/blob/b853420b7df03abb731e84dff0ae047da84fb5ab/bsp-qemu-virt/src/mmu_range_test.rs#L145-L169), [UNSAFE-2026-0034](../../audits/unsafe-log.md#unsafe-2026-0034--private-el1-mmu-address-range-regression-backing), [unsafe policy](../../standards/unsafe-policy.md#1-every-unsafe-use-is-justified-in-a--safety-comment), [audit inventory](2026-12-12-phase-c-verification.md#stack-audit-and-design-checks). |
| M2. Verify `# Safety` invariants at call sites | OK | The records tie each switched slot to raw addresses through HAL and assembly, and require checked root/readback and an exact caller/owner proof before lending. The shared driver checks command, generation, executing affinity and lease on lookups. The finding in M1 limits the documentation assertion. [Raw switch review](../reviews/security-reviews/2026-12-12-phase-c-ownership.md), [C2 review](../reviews/security-reviews/2026-12-12-phase-c-local.md), [C5 protocol](../../../bsp-qemu-virt/src/mmu/shared.rs). |
| M3. Keep uninitialized memory private | OK | Ready is released after initialized records and SP installation. Exception assembly fills the 832-byte run frame including the final zero word before borrowing it in Rust. Allocated backing is zero-filled before publication and verified on C5 reissue. [Startup review](../reviews/security-reviews/2026-12-12-phase-c-startup.md), [run vectors](../../../bsp-qemu-virt/src/run_vectors.s), [C5 inventory](../../../bsp-qemu-virt/src/mmu/shared/owner.rs). |
| M4. Retain backing through every reference | OK | Ordinary retained tasks and undrained deliveries keep ownership for the boot lifetime. Failed removal preserves mapped backing. A C5 reuse requires live-access drain, completion, detachment and verified inventory. The evidence includes the failed-removal case and paused copy controls. [C2 review](../reviews/security-reviews/2026-12-12-phase-c-local.md), [C5 evidence](../reviews/code-reviews/2026-12-12-phase-c-memory.md#test-coverage). |
| M5. Exclude simultaneous conflicting access | OK | Admission and affinity-bound witnesses pin stack and arena ownership. Scoped borrow and IRQ guards end before switching. One protected IPC domain serializes mutation. C5 admits readers against a lease and serializes writes through one controller. [Primary access](../../../bsp-qemu-virt/src/primary.rs), [ownership review](../reviews/security-reviews/2026-12-12-phase-c-ownership.md), [remote review](../reviews/security-reviews/2026-12-12-phase-c-remote.md), [memory review](../reviews/security-reviews/2026-12-12-phase-c-memory.md). |

### Kernel-mode discipline

| Control | Outcome | Reason and evidence |
|---|---|---|
| K1. Avoid allocation in ISRs | OK | Assembly initializes the IRQ frame on a reserved stack before Rust borrows it. Timer and work handling use retained fixed task and queue state, bounded counters and controller tokens. The PMM setup, loader and C5 inventory are outside those handlers. [IRQ review](../reviews/security-reviews/2026-12-12-phase-c-irq.md), [run entry](../../../bsp-qemu-virt/src/run.rs), [C4 review](../reviews/security-reviews/2026-12-12-phase-c-remote.md). |
| K2. Document loop termination and bound progress waits | OK | Startup claims have a finite attempt limit and an elapsed and poll bound. C3–C5 progress waits use elapsed and poll bounds and check terminal abort. The run-image idle tests qualify the documented timer or work wake. Cooperative WFI can wait indefinitely. Its fallback selection is tested without a wake guarantee. Terminal WFE is deliberate, and a peer parked before setup release can remain there when primary admission fails. A non-returning trusted firmware call is covered by the external watchdog. [Startup protocol](../../../bsp-qemu-virt/src/start_protocol.rs), [run budget and release](../../../bsp-qemu-virt/src/run.rs), [C5 wait](../../../bsp-qemu-virt/src/mmu/shared.rs), [startup review](../reviews/security-reviews/2026-12-12-phase-c-startup.md). |
| K3. Minimize critical sections | OK | PMM ownership covers the check/fill/publish/rollback transaction. No allocator section spans peer completion. Local guards end before switch or ERET, and the shared IPC guard ends before signaling. Exact mask restoration happens on the acquiring local context. [Ownership review](../reviews/security-reviews/2026-12-12-phase-c-ownership.md), [pinned dispatch](../../../kernel/src/syscall/dispatch.rs), [C5 inventory](../../../bsp-qemu-virt/src/mmu/shared/owner.rs). |
| K4. Avoid introducing hot-path panic | OK | Rejected dispatch returns typed errors. Post-release invariant failure takes the masked assembly terminal path, avoiding allocation, formatted panic and a possibly damaged stack or lock. The readback and terminal tests reach this route. Boot and private qualification assertions retain their documented fail-stop scope. [Dispatcher](../../../kernel/src/syscall/dispatch.rs), [run terminal entry](../../../bsp-qemu-virt/src/run.rs), [integration evidence](2026-12-12-phase-c-verification.md#bounded-guest-evidence). |
| K5. Return typed exhaustion errors (master plan) | flagged | New reusable library paths expose capacity, map and busy outcomes. Fixed boot and C5 qualification wrappers explicitly convert allocation failure into terminal stop, so the typed return applies at the library boundary. Host pool exhaustion and failed rollback support the library and lifetime claims. [Security-model resource limits](../../architecture/security-model.md#bounded-kernel-resources), [C5 owner](../../../bsp-qemu-virt/src/mmu/shared/owner.rs), [C5 evidence](../reviews/code-reviews/2026-12-12-phase-c-memory.md#test-coverage). |

### Cryptography

The [security model](../../architecture/security-model.md#cryptography) and the Phase C diff establish an absence of runtime crypto. Archive SHA-256 values check retained evidence bytes.

| Control | Outcome | Reason |
|---|---|---|
| X1. Use reviewed primitives | N/A | No cryptographic primitive is introduced. |
| X2. Keep keys out of output | N/A | The changes handle no cryptographic key. |
| X3. Use constant-time comparisons where needed | N/A | The changes introduce no secret-dependent cryptographic comparison. The existing syscall side-channel limitations remain documented. |
| X4. Use suitable randomness | N/A | No cryptographic randomness or entropy API is introduced. |
| X5. Respect nonce, IV and salt contracts | N/A | Startup tokens and lease epochs are protocol identities with no cryptographic nonce, IV or salt contract. |

### Secrets and logging

| Control | Outcome | Reason and evidence |
|---|---|---|
| L1. Exclude secrets from diagnostics and errors | OK | Boot UART exposes privileged addresses to the trusted development host and the feature-gated console emits caller-authorized bytes. Run failures use fixed cause words and omit capability bits, register files and user messages. QMP and trace access remain inside the trusted host boundary. [Run cause fields](../../../bsp-qemu-virt/src/run.rs), [integration review](../reviews/security-reviews/2026-12-12-phase-c-integration.md). |
| L2. Omit or redact secret-bearing `Debug` output | OK | Opaque interrupt acknowledgements and private isolated management registrations omit `Debug`. R1 removed `Registration` formatting at `35bd4e6`. The private permit describes command scope and carries no transferable capability value. [IRQ acknowledgement](../../../hal/src/irq_controller.rs), [registration](../../../kernel/src/mm/address_space/isolated.rs), [integration correction](../reviews/code-reviews/2026-12-12-phase-c-integration.md#correctness). |

### Dependencies

The `Cargo.lock` and toolchain show no dependency change over `ad62fca..b853420`. The only Cargo manifest delta adds feature declarations. QEMU, PSCI and GIC remain within the existing trusted BSP environment. [Manifest at PR head](https://github.com/HodeTech/Tyrne/blob/b853420b7df03abb731e84dff0ae047da84fb5ab/bsp-qemu-virt/Cargo.toml#L18-L33), [infrastructure policy](../../standards/infrastructure.md#planned-gates-not-yet-enforced).

| Control | Outcome | Reason |
|---|---|---|
| D1. Evaluate additions under dependency policy | N/A | No external dependency was added or upgraded. |
| D2. Identify dependency trust model | N/A | There is no new build-time or kernel-linked package to classify. Existing tools and board firmware are named as trusted inputs. |
| D3. Update `cargo-vet` trust decisions | N/A | No external crate delta activates a `cargo-vet` decision or gate. |

### Threat-model impact

| Control | Outcome | Reason and evidence |
|---|---|---|
| H1. Reconcile against the documented threat model | flagged | The fixed trusted payloads, lack of general reuse, privileged writable executable alias and physical handoff are documented. The accepted startup design specifies unmasking DAIF.I in the cooperative path before dispatch, while the PR head keeps masks through dispatch. The runtime and architecture description agree with each other. Resolving the accepted design discrepancy remains a candidate requirement. The scoped work keeps privileged user operations capability-gated, keeps BSP hardware operations in the existing trusted hardware boundary and adds no proprietary blobs (architectural principles P1, P3, P4 and P7). [ADR-0050 at PR head](https://github.com/HodeTech/Tyrne/blob/b853420b7df03abb731e84dff0ae047da84fb5ab/docs/decisions/0050-qemu-secondary-start.md#L69), [dispatch at PR head](https://github.com/HodeTech/Tyrne/blob/b853420b7df03abb731e84dff0ae047da84fb5ab/bsp-qemu-virt/src/main.rs#L1514-L1524), [security model](../../architecture/security-model.md), [architectural principles](../../standards/architectural-principles.md). |
| H2. Update or schedule a change to the threat model | OK | The model includes trusted concurrent fixed workloads, restrictions on grants and privileged mappings, sticky failure and the limited shared memory handoff. Physical verification goes to D8. General churn, supervision and delegation stay behind their own exposure gates. H1 retains the outstanding startup decision mismatch. [Threat model](../../architecture/security-model.md), [hardware handoff](2026-12-12-phase-c-verification.md#hardware-handoff). |

## Per-review coverage and dispositions

Every subsection assigns each control exactly once. All scopes share **N/A for X1–X5 and D1–D3** for the individual reasons in the integrated matrix. Control ranges within a scope are inclusive. `OK` includes corrected items within the linked final local scope. The original records remain the source for each first-round request and correction. Each subsection identifies which retained authority or execution surface makes its controls applicable.

### Advisory preflight

Planning at `72875ee` with source corroboration through `82333e6`. The initial **Changes requested** was advisory. The same single agent verified the planning dispositions and recorded the final advisory that implementation reviews remained due. [Preflight security](../reviews/security-reviews/2026-12-12-phase-c-preflight.md), [PC finding dispositions](../reviews/business-reviews/2026-12-12-phase-c-preflight.md#correction-disposition--2026-12-12).

- **OK — C1, C2, C5, T3, T4, K1, K5, L2, H2.** The plan retains v1 object/right and explicit duplication policy, the full mapped range and console cap, typed SVC words and the no-allocation constraint for ISRs. It keeps typed library exhaustion and diagnostic redaction requirements. Supervision, hardware parity and section protections have explicit owners and exposure gates.
- **flagged — C3, C4, C6, T1, T2, T5, M2–M5, K2–K4, L1, H1.** Initial PC findings require a joint IPC commit, preservation of transfer authority, exclusion during revocation, stable caller/buffer ownership, identity-bound wake and complete drain. They also require initialization evidence, safe ownership at switch and interrupt entry, bounded rendezvous, fault stop and restrained diagnostics. The correction verified that the plan incorporated these requirements, leaving implementation evidence to the respective milestones.
- **N/A — M1.** The preflight changes planning and task instructions only.

### C1 startup design

**Approve** in the original design record. R1 starts at `f696be1`. The accepted decision's `7a67acb` trailer attributes security R2 to `c1design_r2_security at 3505247`. The paired code and evidence review explicitly checked the later clarification. T-077's combined review-history entry uses `through 349a92e`. The record below separates that claim into the actual review boundaries. [Startup design security](../reviews/security-reviews/2026-12-12-phase-c-start-design.md), [paired design review](../reviews/code-reviews/2026-12-12-phase-c-start-design.md), [T-077 review history](../tasks/phase-c/T-077-decide-secondary-start-contract.md#review-history), [acceptance commit](https://github.com/HodeTech/Tyrne/commit/7a67acb).

**Targeted design recheck on 2026-12-12.** This recheck read the exact delta `3505247c9d00976ec433b0d74390890c6cd65a39..349a92ef4d4ea02697c99a8ff555138039c024ab`. Five files account for the B.2 closure and T-077 bookkeeping. The sole security-relevant proposal change is ADR-0050 step 5 in `349a92e`. A failed stackless claim must compete with admission on the same phase word. If abort wins, the primary cannot complete. If Complete already won, the duplicate parks without mutating the completed record. A rejection before shared access cannot provide the required Ready and the primary wait expires. The admitted peer installs its own SP before initialization and publishes Ready in the final assembly tail, with no later stack, Rust, MMIO or payload access. This closes the proposal-level duplicate/publication concern on `349a92e` under the documented firmware and memory contract. The date above is the date of this re-read. The original R2 trail remains tied to `3505247` and T-079 still owns the linked runtime checks. [Exact comparison](https://github.com/HodeTech/Tyrne/compare/3505247c9d00976ec433b0d74390890c6cd65a39...349a92ef4d4ea02697c99a8ff555138039c024ab), [security-relevant commit](https://github.com/HodeTech/Tyrne/commit/349a92ef4d4ea02697c99a8ff555138039c024ab), [startup implementation review](../reviews/security-reviews/2026-12-12-phase-c-startup.md).

- **OK — M2–M5, K2–K5, L1, H1, H2.** The corrected contract assigns a unique claimant and boot-lifetime reservation to each initialized slot and stack, serializes final admission and prohibits stack work after publication. Allocation distinguishes acquisition refusal from exhausted capacity. Deadline, poll limit, terminal park and trusted firmware watchdog bound the decision. Failure output is fixed and primary-only. The accepted design retains the W+X, T-067 and physical bring-up gates. [ADR-0050](../../decisions/0050-qemu-secondary-start.md#entry-ownership-and-publication).
- **N/A — C1–C6, T1–T5, M1, K1, L2.** The proposal changes trusted board admission without a user capability interface, untrusted syscall buffer or IPC payload. It introduces neither executable unsafe code, an allocating ISR path, nor a new diagnostic formatter.

### C1 bootstrap ownership

**Approve** after corrections in the original record. `ownership_r1_security` reviewed `1849b83`; `ownership_r2_security` reviewed `c550148` and `8abd51a`, with verification at `03bad2d`. [Ownership security](../reviews/security-reviews/2026-12-12-phase-c-ownership.md), [ownership evidence](../reviews/code-reviews/2026-12-12-phase-c-ownership.md).

- **OK — C1–C3, T1–T3, M2–M5, K2–K5, L1, H1, H2.** The primary and active table witness are checked before dispatch, preserving the existing typed ABI and the sealed user window. The allocator reports busy separately from exhausted capacity, retains exclusive access through zeroing and rollback, and bounds reservation attempts. The raw HAL projection and linked switch preserve backing lifetime without live Rust borrows. Scoped masks release in order, and secondary rejection cannot reach the PMM or UART. Trusted payload and future concurrent-exposure limits are recorded.
- **flagged — M1.** The current recheck identified the `check_frozen` declaration from `1849b83` described in the integrated M1 row. A subsequent constructor comment and a reconciled audit tag inventory cannot supply the missing adjacent declaration argument.
- **N/A — C4–C6, T4, T5, K1, L2.** This ownership prerequisite changes access to tables and existing mappings. It does not change transfer, duplication, revocation or message semantics, add an ISR execution path or introduce a new sensitive formatter.

### C1 secondary startup

**Approve** the original corrected startup scope. `start_r1_security` reviewed `1870b50`, `1044a7f` and `a294bb9`. Fresh `start_r2_security` reviewed `1e40745` and verified through `58cb8d1`. The separate historical QEMU 8.2.2 claim in the paired review covers initial images. The integration QEMU run uses the version in the integration packet. [Startup security](../reviews/security-reviews/2026-12-12-phase-c-startup.md), [startup evidence](../reviews/code-reviews/2026-12-12-phase-c-startup.md).

- **OK — M1–M5, K2–K4, L1, H1, H2.** UNSAFE-2026-0036/0037 cover the changed linked entry and PSCI boundary. The full affinity and token checks precede a unique stackless claim. Layout sizes, field offsets and stride are pinned. Publication follows initialized state and bounds the last stack access. Rejection and timeout controls distinguish powered-on park from dispatch. Primary-only diagnostics and the QEMU firmware, trust and physical validation limits remain explicit. [Audit entries](../../audits/unsafe-log.md#unsafe-2026-0036--qemu-secondary-entry-and-terminal-publication), [ADR-0050](../../decisions/0050-qemu-secondary-start.md).
- **N/A — C1–C6, T1–T5, K1, K5, L2.** PSCI and trusted GIC admission expose no new caller operation, user buffer or IPC. Parked peers execute no new ISR. The startup gate consumes pre-reserved state and adds no allocation path or secret-bearing formatter.

### C2 core-local ownership design

**Approve** the corrected proposal in the original record. `local_design_r1_security` reviewed `b7cd13a` with corrections through `7fa1e23`. `local_design_r2_security` started at `7fa1e23` and verified through `0de7390`. [C2 design security](../reviews/security-reviews/2026-12-12-phase-c-local-design.md), [ADR-0051](../../decisions/0051-pinned-core-state.md).

- **OK — C1–C3, T1–T3, M2–M5, K2–K5, L1, H1, H2.** Per-use table borrowing is bound to verified execution, with an empty fallback and protected installed root serving as separate gates. The empty linker root cannot become writable through a mapper. Local lifetime and aliasing rely on retained backing and an ended borrow before switching. Peer setup is finite, diagnostics are masked and primary-only, and failed loads retain quarantined accounting. The design defers concurrent exposure to a revised W+X and stop assessment.
- **N/A — C4–C6, T4, T5, M1, K1, L2.** The proposal changes caller binding, root selection and ownership. Transfer, duplication, revocation, message decoding and cross-task authority semantics stay out of scope. The design adds no unsafe code, ISR allocation path or sensitive format implementation.

### C2 core-local ownership

**Approve** the corrected C2 scope in the original record. `local_r1_security` reviewed `2a4af80` and verified `4c5f922`; `local_r2_security` reviewed `f6bbb84` and verified through `e185b02`. [C2 security](../reviews/security-reviews/2026-12-12-phase-c-local.md), [C2 evidence](../reviews/code-reviews/2026-12-12-phase-c-local.md).

- **OK — C1–C3, T2, T3, M1–M5, K2–K5, L1, H2.** Registered table claims reject conflicts before IPC, and the fallback remains empty. Live roots and windows are checked and frozen. UNSAFE-2026-0038/0039 and the reviewed writer inventory bind raw activation to retained roots and end scoped borrows before switching. The bounded loader failure path verifies quarantine and retains its error. Parked peers cannot mutate backing. This is a retained, no-churn workload with explicit future exposure checks.
- **flagged — T1, H1.** The enhanced binding checks establish caller identity and installed root but the retained cooperative vector still lacks a saved-mode check before dispatch. The changed `2a4af80` cooperative path also keeps masks through first dispatch under the existing unmask text of ADR-0050. See the integrated T1 and H1 findings for the pinned sources.
- **N/A — C4–C6, T4, T5, K1, L2.** No changed grant-move, duplication, revocation, message interpretation or concurrent cross-task exchange is required for this gate. No new asynchronous ISR or sensitive formatter is introduced.

### C3 scheduling and interrupt design

**Approve** the corrected proposal in the original record. `sched_design_r1_security` reviewed `dfa195d` with corrections through `ba915dd`. `sched_design_r2_security` verified up through `d8a262d`. [Scheduling design security](../reviews/security-reviews/2026-12-12-phase-c-scheduler-design.md), [ADR-0052](../../decisions/0052-pinned-preemption.md).

- **OK — C1–C4, C6, T1–T5, M2–M5, K1–K5, L1, H1, H2.** The retained authority and typed syscall rules cover pinned execution. Wait/collect/cancel requires an exact receiver, and quarantine retains a delivered leaf on exit. Full initialized frames, installed roots and verified CPU-local masks precede release. Timer completion is bank-local and allocation-free. Bounded setup and whole-run fail-stop avoid nested interrupted borrows or reuse after a missing acknowledgement. Existing dispatch and resource errors stay typed. Primary diagnostics and the pre-exposure W+X reassessment are required.
- **N/A — C5, M1, L2.** No duplicate authority is granted. Design changes precede executable unsafe and formatting changes.

### C3 interrupt qualification

**Approve** the isolated T-081 workload in the original record. `irq_r1_security` reviewed `69605fb` and verified `d8b9fd2`. `irq_r2_security` reviewed `a70d0f8..d8b9fd2` and verified `e89fba5`. [IRQ security](../reviews/security-reviews/2026-12-12-phase-c-irq.md), [IRQ evidence](../reviews/code-reviews/2026-12-12-phase-c-irq.md).

- **OK — T1, M1–M5, K1–K4, L1, L2, H1, H2.** Trusted loader values and validated EL0 leaf permissions pin fixture entry. The preallocated, fully initialized 832-byte frame and private canary use the switched stack. Register save and stack bounds are linked to the executed profiles. Non-nesting entry silences the timer before exact opaque EOI, bounds observations and switches to a stackless rejection tail. The token omits Debug. Whole-machine stop and concurrent application exposure remain T-082 gates. The attached PR finding on observer matching limits the original observer's rejection evidence. The source and linked frame checks supply distinct evidence for these dispositions.
- **N/A — C1–C6, T2–T5, K5.** The trusted pulse has no user grant, callable SVC, buffer or IPC. ISR qualification uses statically reserved storage without a new allocation path.

### C3 pinned preemption

**Approve** the corrected T-082 scope in the original record. `preempt_r1_security` reviewed `8ee2ed6` and verified `02e4a64`. `preempt_r2_security` read `f14d789..02e4a64` and verified through `0ee8c72`. [Preemption security](../reviews/security-reviews/2026-12-12-phase-c-preempt.md), [preemption evidence](../reviews/code-reviews/2026-12-12-phase-c-preempt.md).

- **OK — C1–C4, C6, T1–T5, M1–M5, K1–K4, L1, H1, H2.** Live registration, complete root/mode/stack checks and exclusive table borrowing precede pinned dispatch. T-067 replay tests buffer/window rejection and stale authority, and the isolated transfer witness and exit handling protect outstanding leaves. Fully initialized state and retained backing support guard-free return. IRQs are non-nesting and allocation-free, and sticky stop completes without a formatted hot-path panic. QMP observes fixed results only, and privileged W+X remains limited to the fixed workload.
- **flagged — K5.** Trusted boot population requires fixed resources, using terminal failure when they are unavailable. A caller-visible typed exhaustion contract applies at the library boundary.
- **N/A — C5, L2.** The T-082 scope adds no duplicate authority or new secret-bearing diagnostic type that uses `Debug`. The T-081 token rule still applies.

### C4 cross-core delivery and stop design

**Approve** the corrected proposal in the original record. `wake_design_r1_security` reviewed `7db3e38` and the first corrections through `c8d9f6a`. `wake_design_r2_security` read `efd31a3..c8d9f6a` and verified through `787aa01`. [C4 design security](../reviews/security-reviews/2026-12-12-phase-c-wake-design.md), [ADR-0053](../../decisions/0053-cross-core-ipc.md).

- **OK — C1–C4, C6, T1, T4, T5, M2–M5, K1–K5, L1, H1, H2.** Distinct nondelegable rights and local typed preflight protect send, transfer and the exact receiver. Sealing, cancellation and quarantine serialize with commit. The design retains sealed mappings and pins lifetimes, preflights fixed-slot admission, requires exact EOI and ordered wake, and directs stop without taking the application lock. W+X reassessment and fixed diagnostic fields gate exposure.
- **N/A — C5, T2, T3, M1, L2.** No duplication or IPC pointer/length interface enters the proposal. It adds no executable unsafe or new Debug surface.

### C4 pinned cross-core IPC

**Approve** the corrected T-083 scope in the original record. `remote_r1_security` reviewed `9f90c5d` and verified `cae5940`. `remote_r2_security` read `2c2c93f..cae5940` and verified through `984c5d4`. [C4 security](../reviews/security-reviews/2026-12-12-phase-c-remote.md), [C4 evidence](../reviews/code-reviews/2026-12-12-phase-c-remote.md).

- **OK — C1–C4, C6, T1, T4, T5, M1–M5, K1–K4, L1, H1, H2.** Exact kind, rights, receiver identity and pinned caller checks precede one ordered IPC transaction. Retirement seals endpoint authority and retains undrained deliveries. Fixed arrays and retained disjoint task backing keep IRQ and IPC paths allocation-free. IRQ-lock scope ends before signaling, and the exact original token is consumed before source processing. Directed stop wakes timer-disabled owners. The QMP-only cause and progress reports and restricted fixed images match the security model.
- **flagged — K5.** The fixed channel grant constructor exposes bounded failure, but the trusted build path requires the prescribed inventory and stops on failure. The typed-return guarantee is narrower. [Fixed grant constructor](../../../kernel/src/ipc/pinned.rs), [C4 preparation](../../../bsp-qemu-virt/src/remote.rs).
- **N/A — C5, T2, T3, L2.** No duplicable leaf or new user pointer or length crosses this boundary. New C4 diagnostics contain fixed progress and cause fields, with no introduced formatting of secret-bearing types.

### C5 shared translation and lifetime design

**Approve** the corrected proposal in the original record. `memory_design_r1_security` reviewed `244334e` and verified `19f7492`. `memory_design_r2_security` read `9d6c69e..19f7492` and verified through `d078477`. [C5 design security](../reviews/security-reviews/2026-12-12-phase-c-memory-design.md), [ADR-0054](../../decisions/0054-shared-translation-completion.md).

- **OK — C1–C3, C6, M2–M5, K2–K5, L1, H1, H2.** A private management cap and live registration authorize each operation. Retirement requires exclusion within the private domain and proof of backing detach. Reader drain, break-before-make, lifetime through the final copy and one writer exclude release and aliasing before completion. The allocator is isolated from bounded peer waits and failed completion strands backing. The design requires checked resource preflight and documents the fixed trusted observer and renewed W+X review.
- **N/A — C4, C5, T1–T5, M1, K1, L2.** Private EL1 mapping operations expose no new user pointer, message, grant or delegation. This is a proposal. Descriptor edits and backing reuse are outside interrupt context and require their own executable audit.

### C5 shared translation completion

**Approve** the corrected T-084 scope in the original record. `memory_r1_security` reviewed `501bdfc` and verified `604360d`. `memory_r2_security` read `20b6471..604360d` and verified `e363155`. [C5 security](../reviews/security-reviews/2026-12-12-phase-c-memory.md), [C5 evidence](../reviews/code-reviews/2026-12-12-phase-c-memory.md).

- **OK — C1–C3, C6, M1–M5, K2–K4, L1, H1, H2.** The sole owner validates the cap and root generations, then uses literal, authorized operations through the claimed driver. Retired authority rejects a stale registration. The two seven-frame inventories enforce initialization, distinct access and retirement after the complete access drain and translation sweep. The PMM is absent from peer waits and failure cannot release IPC. QMP observes fixed progress and submitted values under the trusted host assumptions. [C5 security assessment](../../architecture/security-model.md#c5-privileged-translation-assessment).
- **flagged — K5, L2.** The trusted fixture converts missing pages to terminal stop. At `e363155` the isolated `Registration` also derives `Debug` for private authorization identities. The subsequent `35bd4e6` correction resolves the formatting on the integration scope. [Pre-correction registration](https://github.com/HodeTech/Tyrne/blob/e363155/kernel/src/mm/address_space/isolated.rs), [integration correction](../reviews/code-reviews/2026-12-12-phase-c-integration.md#correctness).
- **N/A — C4, C5, T1–T5, K1.** The C5 delta adds only private management operations. The pre-existing user IPC in the combined workload is mapped in C4. The new memory edit and allocation paths do not run from an ISR.

### Phase C integration

**Approve** was the original local verdict at the stated fixed workload. `integration_r1_security` reviewed `4cb5913` and corrected source `35bd4e6`. `integration_r2_security` reviewed that source and verified focused tooling changes at `41d1697`. The [integrated matrix](#integrated-candidate-controls) gives the full candidate dispositions, including `flagged` T1, M1, K5 and H1. The dated provenance account above also bounds the historical archive access and session-attribution claims. [Integration security](../reviews/security-reviews/2026-12-12-phase-c-integration.md), [T-085](../tasks/phase-c/T-085-verify-phase-c-integration.md), [verification packet](2026-12-12-phase-c-verification.md).

## Recheck disposition

**Checklist record complete. Candidate changes requested.** The dated addendum supplies the itemized security-record evidence requested by P1-02 and records the exact C1 design follow-up which the historical R2 trailer did not name. The candidate flags above belong to `b853420`. Keep the original local approvals and separate them from any later fix review, durable archive delivery, maintainer decision or closure authorization. The [T-085 closure gates](../tasks/phase-c/T-085-verify-phase-c-integration.md#acceptance-criteria) still apply.

## Second corrective candidate

On 2026-12-12, `pr51_second_r1_assurance` reviewed `8e75cdc` and rechecked `efefcbe`. Fresh reviewer `pr51_second_r2_assurance` requested changes at `3be30af` and approved the scoped reasoning at `ff81d4f5bcef4ec37104597507031d8abfa8c1ef`. Both considered the original `43a62aa` tooling change. These are agent attestations. The [second review](2026-12-12-pr51-second-review.md), [audit register](../../audits/unsafe-log.md#pr-51-second-corrective-scope-2026-12-12), [acceptance boundary](../tasks/phase-c/T-085-verify-phase-c-integration.md#pr-51-scope-decisions-2026-12-12) and [ADR-0057](../../decisions/0057-phase-c-isolated-owner.md) identify the evidence and limits.

| Control | Verdict | Evidence and scope |
|---|---|---|
| C1. Require capability authority for privileged operations | OK | Dispatch binds each caller to its private table and live address space before effects. |
| C2. Use the narrowest sufficient capability | OK | Send and receive use distinct leaf rights. The management capability stays private. |
| C3. Check before effects and avoid failed-check state disclosure | OK | Noncanonical handle words and wrong table identities fail before privileged work. |
| C4. Move transferred authority without cloning | OK | The committed send moves the offered leaf. Collection consumes the pending handoff. |
| C5. Require explicit authority for intended duplication | N/A | The corrective series grants no capability duplication operation. |
| C6. Make applicable revocation atomic | OK | Receiver retirement seals its endpoints under the transaction lock. Undrained state cannot count as completion. |
| T1. Validate userspace inputs before use | OK | The compatibility path validates EL0t, SVC zero and all masks. Dedicated run frames require their interruptible state. |
| T2. Dereference userspace pointers only through validated mappings | OK | The mapped range, normal USER permission and direct-map fit are checked on both passes. |
| T3. Check actual mapped buffer lengths | OK | Each page run is bounded by the mapped extent, buffer size and remaining length. |
| T4. Decode userspace messages into typed structures | OK | The register decoder rejects high handle bits and unsupported syscall forms. |
| T5. Transfer only sender-held and explicitly offered authority | OK | Only the offered sender-held leaf can enter the transfer path. |
| M1. Justify and audit every new `unsafe` | OK | The second review checked 34 changed declarations, the linked exports and the private proof. See the audit amendments. |
| M2. Verify `# Safety` invariants at call sites | OK | The entry sites name the assembly caller, live private stack and exclusive frame. The proof call carries its own justification. |
| M3. Keep uninitialized memory private | OK | New roots are exclusively owned and zero-checked before registration. The candidate is consumed once. |
| M4. Retain backing through every reference | OK | Owners hold backing through access drain, detach and synchronized sweep. A registration alone cannot free it. |
| M5. Exclude simultaneous conflicting access | OK | Pinned storage and bounded lock scopes exclude conflicting access. Release precedes notification. |
| K1. Avoid allocation in ISRs | OK | Interrupt service uses fixed banks, frames and counters without dynamic allocation. |
| K2. Document loop termination and bound progress waits | OK | Boot claim and expiry arbitration have 16 weak attempts. Linked boot claim controls exclude retry edges. Terminal parks are intentional. |
| K3. Minimize critical sections | OK | The PMM guard ends before allocator rejection stops the run. Notification follows lock release and local IRQ restoration. |
| K4. Avoid introducing hot-path panic | OK | The post-release panic path reads the admitted phase without checked mask arithmetic. Reproduced stack paths remain bounded. |
| K5. Return typed exhaustion errors (master plan) | flagged | The reusable claim returns typed exhaustion. The fixed boot and qualification wrappers stop on resource exhaustion. There is no recoverable workload or restart protocol at this boundary. |
| X1. Use reviewed primitives | N/A | No cryptographic primitive was added to the workload. |
| X2. Keep keys out of output | N/A | The workload handles no cryptographic keys. |
| X3. Use constant-time comparisons where needed | N/A | No secret-dependent cryptographic comparison is in scope. |
| X4. Use suitable randomness | N/A | No randomness source or randomized primitive was added. |
| X5. Respect nonce, IV and salt contracts | N/A | The change has no nonce, IV or salt lifecycle. |
| L1. Exclude secrets from diagnostics and errors | OK | Diagnostics use fixed causes within trusted QEMU. Private local paths and raw evidence stay outside published reports. |
| L2. Omit or redact secret-bearing `Debug` output | OK | Management registrations omit Debug. Hardware identity remains an internal check. |
| D1. Evaluate additions under dependency policy | OK | Both review rounds checked workflow-only actionlint and the limited T-085 approval. |
| D2. Identify dependency trust model | OK | CI verifies the fixed Linux archive digest before extraction. No downloaded code enters a guest. |
| D3. Update `cargo-vet` trust decisions | N/A | No Cargo dependency or cargo-vet trust change. |
| H1. Reconcile against the documented threat model | OK | Both cooperative profiles and each run bank check timer and PMU access policy before dispatch. The fixed workload remains trusted. |
| H2. Update or schedule a change to the threat model | OK | The architecture records the one-manager boundary, two execution modes and physical validation owed at D8. |

**25 OK, seven N/A, one flagged.** K5 is a deliberate limitation for terminal fixed-image failure. Reopen it before introducing user-controlled resource allocation, dynamic workload admission or recovery. No claim extends to hardware, general workloads or phase closure.
