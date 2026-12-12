# Phase J — AI-native userspace layer

**Optional after E and G.** The maintainer selects a concrete deployment and records why it benefits from this work. No other phase requires J. [ADR-0015](../../decisions/0015-ai-integration-stance.md) keeps model loading, inference and interpretation in userspace. [ADR-0058](../../decisions/0058-hardware-and-service-milestones.md) makes the prerequisites specific to each feature.

**Exit bar.** Demonstrate opt-in on-device inference, semantic indexing and intent-aware policy above the kernel boundary. Show normal operation with the layer omitted or stopped. Report partial demonstrations as such. Additional interface, tuning and confidential-compute claims require their own evidence.

## Prerequisites and hooks

The following are reserved design directions. Check actual implementation and the corresponding Accepted decision at activation. No hook is implied by the completion of an earlier phase.

| Hook | Decision point | Dependency |
|---|---|---|
| TEE HAL | [G1.5](phase-g.md#milestone-g15--tee-support-in-the-hal) | J6 requires a qualified provider and relevant G1 evidence. |
| NPU driver trait | First suitable open accelerator in H or later | Optional J1 acceleration. A CPU-only runtime needs no NPU. |
| Advisory scheduler hint | After preemption, with a separate decision for one narrow advisory syscall | J5 only. The kernel retains scheduling authority. |
| Capability intent extension | E or later when a policy use case exists | J3 only. The structural check remains mandatory. |

## Milestone J1 — Userspace inference runtime

Select a task, model format, runtime and license after assessing distribution rights and measured budgets. Run a local CPU baseline before considering acceleration. Mediate requests through scoped endpoints. Record load time, peak memory, latency, quality against a fixed fixture and the effect on unrelated services. Stop the runtime and demonstrate continued ordinary service.

## Milestone J2 — Semantic file indexer

Use E5 and J1. Index only explicitly granted files. Treat embeddings and search results as sensitive derived data. Define retention, updates, revocation and deletion before collecting data. Compare relevant results and resource use with a simple search baseline. Demonstrate that revoked content disappears from results and retained derived state under the declared policy.

## Milestone J3 — Intent-analysis policy service

Require a separately granted policy-authority capability to interpose before the mandatory structural check. Decide which events are visible and how delay or service failure resolves. Verify that an ungranted observer cannot interpose. Start with deterministic rules. Any model-assisted extension uses J1. Verify that the service can never grant an operation outside the structural capability check. A configured mandatory policy must retain its documented restrictions when unavailable. Test the separate ordinary configuration without J.

## Milestone J4 — Natural-language shell

Require a working structured interface for every selected action. Use J1 for an optional interpretation layer. Present the exact proposed action, affected resource and authority before confirmation. Demonstrate ambiguity, cancellation and unavailable inference without side effects. Preserve a direct structured path. Exclude unattended automation.

## Milestone J5 — Scheduler-hint daemon

Use only granted observations and the reviewed advisory syscall. Verify denial without authority and confirm that hints cannot dictate a dispatch. Compare the same workloads with hints on and off, including latency, fairness, power and cost of observation. Retire the experiment if its predeclared benefit does not materialize. Verify that removing the daemon restores the ordinary schedule policy.

## Milestone J6 — On-device LLM with TEE backing

Require J1 and the actual G1 and G1.5 evidence on the selected device. Decide the confidentiality boundary, attestation, model provenance, provisioning and failure response. Document exposed metadata, validate the stated guarantees and refuse confidential mode when evidence is absent. No unconditional secrecy claim follows from the presence of a TEE.

## Phase J closure

Record the chosen use case, enabled milestones, measured gains, resource and privacy costs and remaining limitations. Repeat the ordinary E workload and any affected F scenarios with J absent, under peak J load and after stopping it on the same kernel build. Check deadlines, data freshness and recovery against the original budgets. If an optional feature disrupts the base service, leave it disabled until requalified. Require the core exit bar above for full credit. Label any optional experiments that were omitted or retired.

## ADR ledger for Phase J

These unallocated feature decisions are separate from the four hook decisions. File them when selected.

| ADR | Purpose | Expected state |
|-----|---------|----------------|
| _(future)_ | Inference runtime choice | J1 |
| _(future)_ | Model-format choice | J1 |
| _(future)_ | Indexer scope | J2 |
| _(future)_ | Policy-service interface | J3 |
| _(future)_ | NL-shell scope | J4 |
| _(future)_ | Hint evaluation and retirement criteria | J5 |
| _(future)_ | TEE-inference integration | J6 |

---

## Open questions

- **At selection**, compare the proposed use case with a simpler local alternative. Start with J1 when inference is needed. A rule-only J3 study depends on its hook and can proceed without a model.
- **At packaging**, prove that users can omit the layer and its data. Describe revocation, removal and persistent state cleanup.
- **At review**, revisit ADR-0015 through formal supersession if any kernel boundary would change.

## Living-document note

Keep the sketch conditional. Add tasks and concrete interface decisions only for a selected deployment. The [phase index](README.md) records how this optional work relates to the rest of the system.
