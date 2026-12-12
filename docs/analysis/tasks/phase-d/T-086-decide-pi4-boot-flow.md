# T-086 — Decide the Pi 4 boot flow

- **Phase:** D
- **Milestone:** D1
- **Status:** Draft
- **Created:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-075](../phase-b2/T-075-phase-b2-closure.md)
- **Informs:** [T-087](T-087-scaffold-pi4-bsp.md) and [T-089](T-089-verify-pi4-cold-boot.md) for the physical check
- **ADRs required:** [ADR-D1-pi4-boot-flow](../../../roadmap/phases/phase-d.md#adr-d1-pi4-boot-flow)

---

## User story

As the BSP author, I want an explicit Pi 4 firmware handoff contract so that the first reset stub and linker script agree on the machine state they may use.

## Context

[T-075](../phase-b2/T-075-phase-b2-closure.md) cleared the shared gate for C and D.
[T-085](../phase-c/T-085-verify-phase-c-integration.md) supplies a QEMU reference for later comparisons.
The QEMU startup conduit, register state, board layout and secondary holding protocol require separate confirmation for the board.

## Acceptance criteria

- [ ] Identify the supported board revision or range and firmware assumptions. Cite the authoritative sources and distinguish documented guarantees from observations still owed on a board.
- [ ] Establish a compliant firmware boundary under [P7](../../../standards/architectural-principles.md#p7--no-proprietary-blobs). Identify externally provided components and the permitted Tyrne outputs. If unresolved, stop dependent board work and record the [selection alternative](../../../roadmap/execution.md#choose-the-next-experiment).
- [ ] Establish the bounded early memory and device window independently of D5 translation or D6 general parsing. Identify any minimum boot-data checks required before access.
- [ ] Specify the boot image format, load and entry addresses, required `config.txt` settings, alignment and handling of the incoming device tree. Map the memory visible at reset and reserved ranges. Define the initial stack bounds, initial stack pointer, alignment and linker symbol names.
- [ ] Describe the expected exception level, argument registers, interrupt masks, translation and cache state, primary selection and secondary disposition. Specify the privileged setup required before Rust entry. Record how unsupported entry states stop before using shared storage.
- [ ] Map the handoff to the [BSP boot checklist](../../../standards/bsp-boot-checklist.md), planned link and ELF checks, the first physical observation and the later D8 comparison. List which results require hardware. Start the [D8 handoff inventory](../../../roadmap/phases/phase-d.md#phase-d-closure) with documented assumptions and their validation owners.
- [ ] File, review and obtain Acceptance for the D1 decision. Link its ledger row and retain the purpose identity before any dependent implementation.

## Out of scope

Creating the BSP crate, implementing the reset path, publishing firmware or an SD image, and claiming a working board or hardware parity.

## Approach

Compare board documentation with the [QEMU boot design](../../../architecture/boot.md).
Record alternatives for the firmware handoff and simulate the chosen entry path and rejection cases.
Use the resulting contract to scope the next D1 implementation task.

## Definition of done

- [ ] The decision and its supporting references have an independent review. Record unresolved hardware observations with their owning milestones.
- [ ] The phase ledger, task index and current focus agree. `python3 tools/check-docs.py` passes.
- [ ] Commit under [commit style](../../../standards/commit-style.md) with the filed decision reference and move to In Review before maintainer approval.

## Design notes

[ADR-0043](../../../decisions/0043-documentation-corpus-consistency.md) assigns the numeric identity when the record is filed.
The PR 51 delivery and evidence exceptions do not carry into Phase D.

## References

- [Target platforms and firmware boundary](../../../decisions/0004-target-platforms.md)
- [Phase D scope and open questions](../../../roadmap/phases/phase-d.md#open-questions-carried-into-phase-d)

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex | Drafted for the C/D handoff. No board selection, ADR acceptance or implementation has occurred. |
| 2026-12-13 | Codex | Aligned the early boot boundary and handoff with ADR-0058. Status remains Draft. |
| 2026-12-13 | Codex | Refined the evidence handoff after the device readiness review. Draft scope only. |
