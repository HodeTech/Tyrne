# Phase G — Security maturation

**Exit bar.** Demonstrate measured boot on supported hardware, a reviewed TEE interface and implementation, reviewed cryptographic services, protected networking, a machine-checked invariant and a revised threat model grounded in the deployment. Keep evidence specific to the implementation and target. Whole-kernel proof and certification are outside this phase.

## Deployment prerequisites

After [E](phase-e.md), prepare assurance alongside the [F lab work](phase-f.md#execution-order). The first G5 assessment uses the proposed deployment. Its final revision uses what actually happened. [ADR-0058](../../decisions/0058-hardware-and-service-milestones.md) makes the distinction explicit.

| Before | Evidence to record |
|---|---|
| Any connected F trial, including network delivery in F5 | Require offline F3 selection and preliminary G5 review of the device, operators, data, identities, retention, recovery and dependencies. Confirm reviewed G2 support including randomness and key handling. Validate the selected protected channel with an isolated test peer. Require G3 for TLS or DTLS. Verify any reliance on measured boot (G1) or a TEE (G1.5). |
| F3 hub trial or F5 network delivery | Apply the connection checks to the exact protocol, peer and purpose of each path before using it. Assess a separate update service independently, even if it shares the hub's network. F3 then confirms actual hub interoperability in the lab. |
| F5 activation | Review update authority, signature verification, version and recovery policy, the actual root of trust and the evidence available at boot. Confirm reviewed G2 coverage of the update operations and repeat any relied-on G1 and G1.5 checks. No temporary unreviewed verifier. |
| F4 installation | Repeat applicable checks against the planned configuration, resolve differences and rehearse removal and recovery. An unresolved required primitive or platform guarantee blocks installation. Verify site-specific enrollment and peer identity during [on-site setup](phase-f.md#on-site-setup) before starting the window. |
| G closure | Require all milestones below, including the G4 pilot and the final G5 assessment with field observations. A smaller deployment subset cannot close G. |

Bind each decision to the board, firmware, release image, service configuration, protocol and peer. Revisit the [E lifecycle checks](phase-e.md#milestone-e3--service-manager--supervisor) before widening access. Record setup, authorized changes, loss of access, reset, removal and re-enrollment. Identify which data survive each transition and which diagnostic interfaces remain enabled. Verify the response to missing or incorrect time whenever the chosen design requires trustworthy wall time. A monotonic timer alone cannot establish a calendar date.

On any change, identify the affected evidence and repeat the applicable checks before use. A result from another target cannot supply a missing guarantee. When evidence is incomplete, stay at the last qualified stage.

## Milestone G1 — Measured boot

Accept [the boot measurement decision](#adr-g1-boot-measurement). Establish the actual chain of custody, trusted starting point, measurement scope, storage, verifier and unsupported stages. Distinguish verifying an image before use from recording what was loaded. Neither a firmware setting nor a digest printed by an already running kernel suffices.

On a supported physical target, produce an ordered measurement log covering each stage in the declared chain, including the kernel before entry. Explain every stage outside coverage and limit the resulting claim. Make the log available to an authorized userspace verifier, compare it with a signed manifest verified against a trusted key and demonstrate a detectable mismatch. If Pi 4 cannot support the claim, document that limit and use a qualified target. Report the gap on Pi 4 explicitly.

## Milestone G1.5 — TEE support in the HAL

Under [ADR-0015](../../decisions/0015-ai-integration-stance.md), decide the TEE trait, capability surface, provider, failure model and attestation scope in a separate ADR. Review the firmware boundary and demonstrate attestation with the G1 boot measurements on the chosen provider. Require at least one supported BSP implementation, an independent security review and a documented, reproducible attestation flow. Demonstrate independent use by a G2 cryptographic operation and an unavailable-provider outcome. Document the interface needed for optional J6 use without depending on J6. Emulation may test the interface. Hardware-backed claims need physical evidence.

## Milestone G2 — Cryptographic primitives

Accept [the crypto selection](#adr-g2-crypto-crate). Provide a reviewed crypto crate covering hashes, authenticated encryption, signatures and randomness. Document dependency provenance, review scope, timing assumptions, initialization, key ownership, rotation and failure behavior. Avoid new hand-written primitives without explicit justification.

Require a separate security review per primitive, documented constant-time assessment where relevant, reference vectors, rejection cases and unavailable-randomness behavior for each supported build. Expose the reviewed subset to the relevant services. Publish which use cases each result covers.

## Milestone G3 — TLS / DTLS

Accept [the library and placement decision](#adr-g3-tls-library) against E6, G2 and the F3 protocol. Record service isolation, credential handling, time assumptions, peer identity, version policy, dependency maintenance and memory limits.

Through the E6 network service, demonstrate a TLS 1.3 handshake and encrypted data exchange with a known peer, identity rejection and bounded recovery after disconnect. Verify any selected datagram mode separately. F3 may use a reviewed protocol-specific protected channel. G3 remains required for G closure.

## Milestone G4 — Formal verification pilot

Accept [the verification tool decision](#adr-g4-verification-tool). Prove at least one precise invariant on a real kernel primitive. Pin the tool and assumptions, document bounds and exclusions, review counterexamples and retain the reproducible proof. Run the verified subset in CI on every commit. Exercise a failing fixture and make CI fail on a broken invariant. Report exactly which property and implementation are covered. Required tooling or CI changes need their own approvals.

## Milestone G5 — Threat model v2

**Before connected use**, record a provisional assessment and decisions for [the prerequisites](#deployment-prerequisites). Identify the consequences of losing a peer, storage, power or update support. Assign an owner to every open requirement. Repeat the assessment on relevant changes.

**After the field window**, reconcile the assessment with F4 observations and F5 recovery results. Accept [the threat model revision](#adr-g5-threat-model-v2), identify any decisions that need formal supersession and update the [security model](../../architecture/security-model.md). Record lessons, residual limitations and release implications in the business review.

### Phase G closure

Check every milestone against the final source and qualified hardware. Attach the service and platform applicability matrix, the proof scope and the revised model. Retain unsupported configurations as explicit limitations. Revisit exposure-specific requirements whenever an earlier phase changes a trust boundary.

## ADR ledger for Phase G

> **Identity workflow (2026-10-13).** Under Accepted [ADR-0043](../../decisions/0043-documentation-corpus-consistency.md), each row below defines one stable milestone-plus-purpose planning identity. Assign the actual four-digit number only when filing via [write-adr](../../../.agents/skills/write-adr/SKILL.md); preserve the purpose identity as a historical alias in that record and link its ledger row to the filed ADR. Historical numeric aliases/notes below are evidence, not current allocations or reservations. Acceptance criteria above require the future filed record to be Accepted; the planning identity itself has no ADR status or implementation authorization.

| Planned identity | Purpose | Milestone | Historical aliases / notes |
|-----|---------|----------------|------|
| <a id="adr-g1-boot-measurement"></a>ADR-G1-boot-measurement | Boot measurement scheme | G1 | Historical aliases (superseded 2026-10-13): ADR-0058; renumbered 2026-05-22, was ADR-0047 (cascade from the Phase C/D renumbering). G1.5's TEE-trait ADR remains an unnumbered placeholder. |
| <a id="adr-g2-crypto-crate"></a>ADR-G2-crypto-crate | Crypto crate choice | G2 | Historical aliases (superseded 2026-10-13): ADR-0059; renumbered 2026-05-22, was ADR-0048 (cascade) |
| <a id="adr-g3-tls-library"></a>ADR-G3-tls-library | TLS library choice | G3 | Historical aliases (superseded 2026-10-13): ADR-0060; renumbered 2026-05-22, was ADR-0049 (cascade) |
| <a id="adr-g4-verification-tool"></a>ADR-G4-verification-tool | Verification tool choice | G4 | Historical aliases (superseded 2026-10-13): ADR-0061; renumbered 2026-05-22, was ADR-0050 (cascade) |
| <a id="adr-g5-threat-model-v2"></a>ADR-G5-threat-model-v2 | Threat model v2 | G5 | Historical aliases (superseded 2026-10-13): ADR-0062; renumbered 2026-05-22, was ADR-0051 (cascade). Phase G's ceiling is ADR-0062; phases H and I were renumbered in the same pass (H → 0063–0065, I → 0066–0068), completing the cascade — see the §Downstream-renumbering note in [phase-e.md](phase-e.md). |

The former tentative-number workflow is superseded by the dated identity workflow above; filed ADR numbers remain stable history per [ADR-0013](../../decisions/0013-roadmap-and-planning.md).

## Open questions carried into Phase G

- **G1 and G1.5** identify genuine measurement and isolation providers with acceptable firmware dependencies.
- **G2 and G3** decide primitive coverage, review depth and where peer credentials live. Recheck when a provider changes.
- **G4** sets the pilot's ongoing maintenance and criteria for extending proof coverage.

## Reading the July inventory

Reconcile the historical invariant and verification candidates at G4, the policy questions at preliminary G5 and the platform documentation at G1 or the first affected port. Earlier exposures still trigger the appropriate review immediately. Record the outcome against the current source before repeating any old action.

## Review-derived work items (2026-07-15 full-repository review)

The 2026-07-15 full-repository review found Phase G's scope largely in the "prove-it" category: the review turned up only one documentation-accuracy finding, and its remaining observations are excellence/polish items that push already-correct code and already-documented gaps toward the exemplary standard a high-assurance kernel should hold itself to. Items are grouped into the three epics below, followed by the one stray finding and a Polish & excellence subsection.

### Epic G-R1 — Prove-it: property & fuzz testing of invariants

This phase's "prove-it" posture (Milestone G4 in particular) is best served by turning today's hand-picked example tests into property/fuzz tests that defend the codebase's stated invariants across their full input space rather than at a few chosen boundary points. Four independent opportunities converge on this theme:

- **[Polish]** Property-test the capability derivation-tree invariants (parent-liveness, no-cycles, BFS-completeness).
  - Location: `kernel/src/cap/table.rs` — `cap_derive` (table.rs:258); the derivation-tree size-and-shape reasoning at table.rs:341-359; the cycle-detection `debug_assert!`s at table.rs:369-372 and table.rs:393-396, which today only fire incidentally during ordinary unit tests; the ADR-0014 cross-reference at table.rs:428.
  - Action: add a `proptest`/`quickcheck`-style test module (the crate already runs a `no_std`-with-`std`-test-harness setup, so this is a dependency-light addition) that generates randomized sequences of `cap_derive` / `cap_copy` / `cap_revoke` calls against `CapabilityTable` and asserts, after every step: (1) every live slot's parent chain terminates at a root within `MAX_DERIVATION_DEPTH` (parent-liveness); (2) the `first_child`/`next_sibling` linked structure never revisits a node (no-cycles) — the property the existing `debug_assert!`s only catch by accident; (3) a BFS from any node visits exactly its live descendant set, each exactly once (BFS-completeness), checked against a reference `HashSet`-based oracle. This is a precursor deliverable for Epic G-R2 below — it independently re-derives, and directly precedes, the "prior review already flagged this as a strong fit" conclusion for the same invariants.

- **[Polish]** Add a property/fuzz test asserting panic-freedom over the full syscall register space.
  - Location: `kernel/src/syscall/dispatch.rs` — the module's stated hard rule at dispatch.rs:9-11 ("No path may `panic!` / `unwrap` / `expect` on any register-supplied input"); `dispatch()` itself at dispatch.rs:129.
  - Action: add a property/fuzz test (a `proptest` strategy or a `cargo-fuzz` target, whichever the crate's existing test tooling favors) that calls `dispatch` with randomized `SyscallNumber` and `x1`–`x7` register patterns drawn from the full `u64` space and asserts no panic occurs for any input. This turns the module doc's strongest stated guarantee from "true for tested inputs" into "defended by construction of the test," the natural next step from correct to exemplary.

- **[Polish]** Property-test `SchedQueue`'s wraparound arithmetic.
  - Location: `kernel/src/sched/mod.rs` — `SchedQueue::enqueue`'s `wrapping_add`/`% N` tail computation (mod.rs:104-119) and the mirrored `dequeue` head advance (mod.rs:133); the existing hand-picked FIFO/full/empty/one-wraparound tests (mod.rs:1737-1780 area).
  - Action: add a reference-model fuzz/property test that runs `SchedQueue<N>` against a `std::collections::VecDeque` oracle over randomized enqueue/dequeue sequences at several `N` values, with generation biased toward the `N`-1 boundary and repeated-wrap sequences — exactly the region where an off-by-one is easy to miss by hand and cheap to catch by construction, given the crate is already `no_std`-with-`std`-test-harness.

- **[Polish]** Exhaustive pairwise-disjointness test across the full status-code space.
  - Location: `kernel/src/syscall/error.rs` — the blocked status-code layout documented at error.rs:1-27 (`0` = Ok, `1`–`3` top-level, `0x101`–`0x1FF` = Cap block, `0x201`–`0x2FF` = Ipc block); `SyscallError::as_status` (error.rs:95); the existing `cap_and_ipc_status_blocks_do_not_collide` test (error.rs:241 area), which checks only block-level, not full pairwise, disjointness.
  - Action: add a host test that enumerates every `CapError`, `IpcError`, and top-level `SyscallError` variant's `as_status()` output into one collection (e.g. inserting into a `BTreeSet` and asserting every insert returns `true`) and asserts all values are pairwise distinct. This closes the gap left by the existing block-collision test without requiring a `const`-fn rewrite, and fits the module's already-strong culture of pinning ABI-stability invariants with host tests (the exhaustive-without-wildcard match technique cited in error.rs's own module doc, error.rs:24-27).

### Epic G-R2 — Formal-verification pilot candidates

Milestone G4 names its target only tentatively ("probably the capability table's derivation/revocation logic"). Based on this review, three primitives are strong, concretely-scoped candidates for the [ADR-G4-verification-tool](#adr-g4-verification-tool) tool pilot (gates Milestone G4's Specification sub-step):

- **Capability derivation/revocation logic** — `kernel/src/cap/table.rs`'s `cap_derive` (table.rs:258) and `cap_revoke` (table.rs:329), including the BFS descendant-collection loops at table.rs:341-410. This is the primitive G4 already names as the likely target, and it is the highest-value candidate: it is security-critical, its invariants are genuinely multi-step (spanning several functions, per Epic G-R1 above), and Epic G-R1's property tests are a direct, low-cost precursor to G4's Specification sub-step — the same parent-liveness / no-cycles / BFS-completeness invariants that a property test defends empirically are exactly what a machine-checkable specification needs to state formally.
- **`SchedQueue`'s bounded-FIFO wraparound arithmetic** — `kernel/src/sched/mod.rs:104-134`. Small, self-contained, free of external dependencies or `unsafe`, and already isolated behind a `const`-generic capacity (mod.rs:91). A good lower-risk warm-up candidate for exercising whichever tool [ADR-G4-verification-tool](#adr-g4-verification-tool) selects before committing to the higher-stakes capability-table primitive.
- **Syscall status-code encoding** — `kernel/src/syscall/error.rs`'s `as_status` (error.rs:95) and `kernel/src/syscall/abi.rs`'s `encode_cap_handle`/`decode_cap_handle` (abi.rs:213 area). Purely combinatorial, `unsafe`-free code with an existing exhaustive-match discipline (error.rs:24-27) — well suited to a tool that specializes in bounded model-checking over a finite state space, and complementary to the pairwise-disjointness property test in Epic G-R1.

### Epic G-R3 — Decisions to formalize

- **[Polish]** Make an explicit ADR call on zero-on-free vs. zero-on-alloc-only before capability revocation lands.
  - Location: [ADR-0035](../../decisions/0035-physical-memory-manager.md):33 ("Capability-aware extension point... the future capability-system grants will sit on top of `Pmm::alloc_frame`"); `kernel/src/mm/pmm.rs` — the module doc's "zero-fill every allocated frame" statement (pmm.rs:18) confirms the current posture is zero-on-alloc-only; `alloc_frame`'s doc (pmm.rs:327-335).
  - Action: write an ADR making the zero-on-free vs. zero-on-alloc-only decision explicit before B5+'s `MemoryRegionCap` revocation model creates the first real reader of freed-but-unreused physical frames. Per CLAUDE.md's security-first rule ("when in doubt, choose the more conservative option"), the current zero-on-alloc-only behavior should be either upgraded to zero-on-free or explicitly justified against a stated threat model — not inherited silently as the default. Number per the Phase G ADR ledger's normal allocation process.

- **Measured-boot items** — cross-checked against Milestone G1, not new scope. The review found no measured-boot decision point that Milestone G1's [ADR-G1-boot-measurement](#adr-g1-boot-measurement) sub-breakdown (item 1: "PCR-like registers, event log, chaining algorithm (SHA-256 vs. -384), where measurements are stored") does not already track. This bullet records that cross-check for completeness; [ADR-G1-boot-measurement](#adr-g1-boot-measurement) remains the single place these decisions land, and no additional decision item is proposed here.

### HAL/BSP: documentation accuracy

- **[⚫ INFO]** Wrong unsafe-policy section cited for `create_address_space`'s "no separate audit entry" claim.
  - Location: `bsp-qemu-virt/src/mmu.rs:174-186` (the `create_address_space` `SAFETY` comment), specifically the citation "per unsafe-policy §4" at mmu.rs:180.
  - Action: correct the citation — [docs/standards/unsafe-policy.md](../../standards/unsafe-policy.md) §4 covers `unsafe impl` / `unsafe trait` discipline, not this case (an unsafe-body-free `unsafe fn` implementing a trait method's contract). Cite §2 ("`unsafe fn` requires a `# Safety` section") and/or §3 ("every `unsafe` block has an audit entry") instead, whose reasoning is what the comment actually relies on. Alternatively, if the project wants to formally recognize "unsafe-body-free `unsafe fn` implementing a safe trait method" as its own named exemption class, add that language explicitly to unsafe-policy.md rather than leaving the reasoning implicit in a single call-site comment.

### Polish & excellence

- **[Polish]** `cap_revoke`'s release-build fallback silently reports `Ok(())` on a (currently provably unreachable) invariant violation, rather than failing closed.
  - Location: `kernel/src/cap/table.rs:369-374` and the mirrored branch at table.rs:393-398, inside `cap_revoke`'s BFS descendant-collection loop (`cap_revoke` starts at table.rs:329; the size proof backing "provably unreachable" is at table.rs:353-359).
  - Action: on the `desc_len >= CAP_TABLE_CAPACITY` branch, return a typed `CapError` (or escalate to a hard `panic!`/`assert!`, matching the precedent `enqueue_ready` already sets for an analogous "should never happen" condition at `kernel/src/sched/mod.rs:605-608`) instead of `break`-ing out to a silent `Ok(())`. Speculative defense-in-depth rather than an active bug — the current size proof is sound today — but a few lines of change make `cap_revoke` fail-closed under future corruption instead of fail-open.

- **[Polish]** Promote the two v1 rights-model gaps from source docstrings to `security-model.md`'s tracked Open Questions list.
  - Location: `kernel/src/mm/address_space.rs:416-421` (`resolve_address_space_cap`'s "v1 rights model" docstring: an `AddressSpaceCap` grants full mapping authority by kind alone, not by rights bits — deferred to B5+); `hal/src/mmu/mod.rs`'s `Mmu::map` flags contract (mod.rs:565-573), which documents only the `DEVICE | EXECUTE` rejection and has no `WRITE ^ EXECUTE` guard — confirmed absent by `hal/src/mmu/vmsav8.rs`, whose `WRITE | EXECUTE` flag combination (vmsav8.rs:595, vmsav8.rs:628) is exercised without any rejection path, unlike the `DEVICE | EXECUTE` combination it does reject (vmsav8.rs:671-692). Target: [`docs/architecture/security-model.md`](../../architecture/security-model.md)'s `## Open questions` section (currently ending around line 331).
  - Action: add two bullets to security-model.md's Open Questions list: (1) `AddressSpaceCap`'s kind-only authority check, and (2) the absence of a W^X (`WRITE` ^ `EXECUTE`) guard in `Mmu::map`'s flags validation. Centralizing every known authority-model gap in the document a security reviewer reads first — human or AI — is what turns "correct" into "exemplary" for a project whose stated goal is to be the reference for how a capability kernel documents itself.

Covers all 1 review finding + 7 polish items routed to this phase.
