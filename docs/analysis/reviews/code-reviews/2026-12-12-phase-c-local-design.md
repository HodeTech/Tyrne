# Code review 2026-12-12 — C2 core-local ownership design

- **Change:** [ADR-0051](../../../decisions/0051-pinned-core-state.md) for [T-080](../../tasks/phase-c/T-080-establish-per-core-task-ownership.md), R1 at `b7cd13a` with corrections in `762d0dd`, `1e7f15f` and `7fa1e23`. R2 at `7fa1e23` with corrections through `0de7390`.
- **Reviewer:** local_design_r1_code and fresh local_design_r2_code.
- **Risk class:** Security-sensitive proposal. [Separate security review](../security-reviews/2026-12-12-phase-c-local-design.md).

## Correctness

R1 separated Entering-only initialization from online access, made pre-dispatch failure private at each creation stage and distinguished stale execution identity from missing caller authority. The corrected proposal reserves a terminal registration and checks generation before dispatch and wake. R2 required precise predecessor scope, an every-instance activation gate and a bounded terminal outcome after partial image failure. The correction distinguishes a one-way quarantine from a fully reverted load.

## Style

The CPU handle describes the executing bank. A Sync handle is insufficient to authorize global operations. Bank access requires checked local identity and the shared distributor remains primary-only.

## Test coverage

The simulation now distinguishes actual guest yield, wrong-root rejection and same-VA data replacement from the host idle controls. Real timer-backed wake remains in C3.

## Documentation

The purpose alias, ADR index, T-080 row mapping and dependency chain agree. The C1 report precedes installation of the empty low root. Documentation and footprint checks passed at `7fa1e23`.

## Integration

An isolated one-core measurement boot uses the same binding and map seal. The scratch translation controls end before peers or user dispatch.

## Verdict

**Approve** the corrected proposal under [ADR-0049](../../../decisions/0049-phase-c-reviewed-delivery.md). Implementation, unsafe audit and runtime evidence require their own reviews.
