# T-087 — Scaffold the Pi 4 BSP

- **Phase:** D
- **Milestone:** D1
- **Status:** Draft
- **Created:** 2026-12-12
- **Author:** Codex (AI agent), opened on behalf of @cemililik
- **Dependencies:** [T-086](T-086-decide-pi4-boot-flow.md)
- **Informs:** [T-088](T-088-enable-pi4-serial-output.md), [D7](../../../roadmap/phases/phase-d.md#milestone-d7--sd-card-boot), [D2](../../../roadmap/phases/phase-d.md#milestone-d2--gic-400-implementation) and the normal [T-090](../phase-e/T-090-decide-fixed-services.md) selection
- **ADRs required:** [ADR-D1-pi4-boot-flow](../../../roadmap/phases/phase-d.md#adr-d1-pi4-boot-flow) must be Accepted before implementation

---

## User story

As the BSP maintainer, I want a minimal Pi 4 image that follows the reviewed firmware contract so that later board drivers have a testable entry point.

## Context

[D1](../../../roadmap/phases/phase-d.md#milestone-d1--bsp-pi4-scaffolding) separates the boot decision from the first build.
The new board needs its own linker layout and reset code. The QEMU BSP remains the reference for regression testing.

## Acceptance criteria

- [ ] Add `bsp-pi4` as a separate workspace crate with board-local build, link, reset and Rust entry files. Keep ordinary host and QEMU builds working.
- [ ] `cargo build --target aarch64-unknown-none -p tyrne-bsp-pi4` produces an ELF from a clean source export. Check the entry, load segments and reserved regions against the accepted contract. Resolve the stack symbols and verify the initial stack pointer, bounds, alignment and separation from other regions.
- [ ] Implement the minimum read-only boot-data checks required by T-086 before first use. Verify independent bounds and rejection on missing or inconsistent input, or record why the decision requires no early tree access. General parsing remains in D6.
- [ ] Verify that the reset path reaches the specified parked placeholder without using an uninitialized console or requiring a driver. Cover the specified unsupported entry states and distinguish linked checks from physical observations.
- [ ] Commit the matching `config.txt` example and document how to reproduce the build and inspect its ELF. Record the [BSP checklist](../../../standards/bsp-boot-checklist.md) items assigned to later milestones.
- [ ] Record host and QEMU regression results, including any required workspace exclusions, and preserve the existing test coverage for the QEMU BSP.

## Out of scope

GIC, UART, timer and MMU drivers, general DTB parsing, SD-card bring-up and hardware parity belong to D2–D8.

## Approach

Follow the [D1 allocation of the BSP procedure](../../../roadmap/phases/phase-d.md#applying-the-bsp-procedure). Record which full-port criteria remain open and when each becomes mandatory.
Check the generated ELF against T-086 before using the layout as the basis for D3. Verify that no later allocator, general parser or physical console is needed.

## Definition of done

- [ ] Format, host tests, host and target Clippy, board builds and applicable QEMU checks pass. Record the exact toolchain and tested sources.
- [ ] Document and audit all new assembly and unsafe operations per the [unsafe policy](../../../standards/unsafe-policy.md). Obtain the required implementation and separate security reviews.
- [ ] Update the task index and current focus. Pass the documentation checks and follow [commit style](../../../standards/commit-style.md) with the relevant decision, audit and review references.
- [ ] Prepare the D1 review evidence with the linked control flow to the parked path and outstanding physical checks. Finalize the business review at milestone closure. Retain the separate reference QEMU trace and event count. Move to In Review pending maintainer approval.

## Design notes

T-086 owns the firmware contract. No load address, entry state or hardware result is assumed in this draft.

## References

- [Target platforms](../../../decisions/0004-target-platforms.md)
- [Hardware abstraction](../../../architecture/hal.md)

## Review history

| Date | Reviewer | Note |
|------|----------|------|
| 2026-12-12 | Codex | Drafted the remaining D1 deliverables. Implementation waits for T-086. |
| 2026-12-13 | Codex | Aligned the early boot boundary and handoff with ADR-0058. Status remains Draft. |
