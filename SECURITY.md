# Security policy

Tyrne is a security-oriented operating system project. Even while it is in pre-alpha, we want to handle security observations carefully.

## Project status and guarantees

Tyrne is **pre-alpha**: no production use is supported and no security guarantees are made for the current tree. Phase B closed on 2026-06-01. The kernel boots on QEMU `virt` aarch64 and runs its first EL0 userspace task. Phase B.2 closed on 2026-12-12. [Phase C closed](docs/analysis/reports/2026-12-12-pr51-merged-source.md) for fixed, trusted QEMU workloads. Physical validation remains open. See [current focus](docs/roadmap/current.md) for active work and the [security model](docs/architecture/security-model.md) for the architectural threat model; design goals there must be distinguished from the implementation limits below.

## Current EL0 boundary and limits

The v1 ABI defines five calls ([ADR-0030](docs/decisions/0030-syscall-abi.md), [ADR-0031](docs/decisions/0031-initial-syscall-set.md)):

| Number | Call | Authority and availability |
|--------|------|----------------------------|
| 1 | `ipc_send` | Endpoint capability with `SEND`. |
| 2 | `ipc_recv` | Endpoint capability with `RECV`. |
| 3 | `task_yield` | Acts on the current caller's own task; no capability argument. |
| 4 | `task_exit` | Terminates scheduling of the current caller; does not return; no capability argument. |
| 5 | `console_write` | `DebugConsole` capability with `CONSOLE_WRITE`; requires the default-off `debug-console` Cargo feature. |

The default build recognizes calls 1–4. With the feature disabled the dispatcher returns `BadSyscallNumber` for number 5 before capability lookup, regardless of optimization or debug assertions. Enabling the feature still requires the caller's live console capability and right. The dispatcher then validates the complete buffer and its user mappings before reading or submitting bytes. [Syscall decoding](kernel/src/syscall/abi.rs), [dispatch](kernel/src/syscall/dispatch.rs).

Kernel APIs for capability management, notifications and address spaces exist, but **none is exposed as an EL0 syscall in v1**. The ABI is not a claim that every kernel service is available to userspace.

## Workload and lifetime limits

- The [QEMU BSP](bsp-qemu-virt/src/main.rs) embeds a trusted `userland/hello` image and loads it through the [task loader](kernel/src/obj/task_loader.rs). The preemptive configurations use fixed linked programs. No user can provide an image.
- On the cooperative path a non-`SVC` EL0 synchronous fault follows the [vector panic path](bsp-qemu-virt/src/vectors.s) and panics the whole kernel. In [pinned execution](bsp-qemu-virt/src/run.rs) the failure path requests a system stop. Neither mode provides per-task supervision.
- [`task_exit_current`](kernel/src/sched/mod.rs) stops scheduling the caller but does not reclaim its task slot, address space or capability table. Pinned exit also retains these resources. Channel retirement seals receive authority. Shared translation retirement permits reuse only for the isolated [C5 domain](docs/decisions/0054-shared-translation-completion.md).

The [Phase C assessment](docs/architecture/security-model.md#c4-authority-and-privileged-mapping-assessment) retains the privileged writable and executable alias, explicit transfer limits and gates on broader exposure. The demonstration provides no availability or resource-isolation guarantee for hostile workloads.

## Reporting a security issue

Until a dedicated disclosure channel is set up, please report security-relevant observations by opening a **private security advisory** on GitHub:

https://github.com/HodeTech/Tyrne/security/advisories/new

Do not open a public issue for anything that looks like it might be security-sensitive, even in this early phase.

Where possible, include:

- A description of the observation and the affected file(s), commit(s), or ADR(s).
- Reasoning about why it is a risk — the threat, the assumed attacker capability, the affected assets.
- A suggested mitigation, if you have one.

## Scope

Everything in the `Tyrne` repository is in scope. Third-party dependencies are reviewed upstream; reporters are encouraged to also notify the upstream project when the root cause lives there.

## Disclosure

Because there are no production deployments yet, the current policy is **fix first, disclose later**. As the project matures, this policy will be revised and published here with explicit timelines and coordination expectations.

## For AI agents

If during any code or document review an AI agent notices something that plausibly weakens a security property (a removed capability check, a new ambient authority, a silenced security test, an undocumented `unsafe` block, or a proprietary blob entering the tree), the agent should **stop, flag the observation to the maintainer, and not proceed with the change**.
