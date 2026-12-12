# Code review 2026-12-12 — C4 cross-core delivery and stop design

- **Change:** [ADR-0053](../../../decisions/0053-cross-core-ipc.md) for [T-083](../../tasks/phase-c/T-083-implement-cross-core-ipc.md), R1 at `7db3e38`, corrected in `d7012b6` and `c8d9f6a`. Fresh R2 from `efd31a3` through `c8d9f6a`, verified through `787aa01`.
- **Reviewer:** wake_design_r1_code and fresh wake_design_r2_code.
- **Risk class:** Security-sensitive proposal. [Separate security review](../security-reviews/2026-12-12-phase-c-wake-design.md).

## Correctness

Keep the endpoint and current caller under exclusion until ownership commits. Release-publish the matching slot version under the lock and issue any remote notification after release. Compare with the version sampled during a protected yield check. Only the destination scheduler can make the registration runnable. R1 separated temporary idle from permanent completion and final stopped acknowledgements. R2 observed that a late failure could still leave a complete stopped set after CPU 0 issued normal stop. A normal outcome now needs a final acquire of failure after all reports or the equivalent stable terminal snapshot. A dedicated late failure must defeat that verdict.

## Style

Preserve public register encoding and the four interrupt-controller operations. Document the private call sites separately from the SDK wrappers. R1 clarified yield behavior in both single and multi-core C4 images.

## Test coverage

The five simulations require deterministic publication boundaries, send versus retirement, contending owners and timer-disabled work and stop. Require actual IAR and full EOIR matching, an observed sleeping destination and withheld notification after the same commit. A negative that can pass using only periodic ticks would be insufficient.

## Documentation

R1 scoped the predecessor change to the admitted SGIR operation, linked the correct authority inventory and distinguished existing audits from the planned transport record. Apply the ADR-0051 header and index change with Acceptance.

## Integration

T-083 must implement and exercise the approved contract on the fixed board. No runtime claim or expansion of live memory authority follows from this review.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.
