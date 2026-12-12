# Tyrne

**A capability-based microkernel in Rust for AArch64.**

[![CI](https://github.com/HodeTech/Tyrne/actions/workflows/ci.yml/badge.svg)](https://github.com/HodeTech/Tyrne/actions/workflows/ci.yml)
[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
![Status: pre-alpha](https://img.shields.io/badge/status-pre--alpha-orange.svg)

[Run the demo](#quick-start) · [Architecture](#architecture-at-a-glance) · [Roadmap](docs/roadmap/phases/README.md) · [Current work](docs/roadmap/current.md) · [Decisions](docs/decisions/README.md)

Tyrne is an experiment in building a small operating system around **explicit authority**.
Our first real-world goal is a [supervised home pilot](docs/roadmap/phases/phase-f.md). Imagine a wired room sensor that reports to a local hub, flags stale readings and recovers from an interrupted update.

Today you can boot the kernel on QEMU, watch two kernel tasks exchange a message and run a separately built userspace program.
The next hardware experiment is a serial cold boot on Raspberry Pi 4.

## Quick start

Use a Unix-like host with Rustup, Python 3 and `qemu-system-aarch64`.
From the repository root, run the bounded demo in one command.

```sh
tools/smoke.sh --debug-console --int
```

Rustup uses the [pinned toolchain](rust-toolchain.toml) and bare-metal target.
The script builds the userspace image, embeds it in the matching kernel, runs QEMU and checks the result.
The first build needs network access for missing tools.

**Look for these lines** in order. The `--int` option also prints exception details between them.

```text
tyrne: task B — waiting for IPC
tyrne: task A -- sending IPC
hello from userspace
tyrne: userspace task exited
tyrne: task B — received IPC (label=0xaaaa); replying
tyrne: task A — received reply (label=0xbbbb); done
tyrne: all tasks complete
```

The greeting uses the optional debug console. With that feature off, the userspace task still exits and the demo completes.
The interactive image keeps running after completion. The smoke runner stops it automatically.

[Install and troubleshoot](docs/guides/run-under-qemu.md) · [Follow the IPC exchange](docs/guides/two-task-demo.md) · [Inspect the EL0 program](docs/guides/first-userspace.md)

<details>
<summary><strong>Interactive boot, release and four-CPU checks</strong></summary>

Build userland first whenever you change profiles. To interact with the QEMU monitor, run the following and press `Ctrl-A` then `x` to quit.

```sh
tools/build-userland.sh
cargo kernel-build-debug
tools/run-qemu.sh
```

For a release smoke without the greeting and a separate four-CPU boot check, run both commands.

```sh
tools/smoke.sh --release --int
tools/smoke.sh --smp 4 --timeout 10
```

In the ordinary demo, secondary CPUs park after startup. Use the [dedicated multicore checks](docs/guides/run-under-qemu.md#exercise-pinned-preemption) for preemption, remote IPC and translation completion.

</details>

## Status at a glance

| What you can verify | Scope |
|---|---|
| [Boot and isolation](docs/architecture/boot.md) | High-half kernel, per-task address spaces, a separate EL0 image and a syscall boundary |
| [Scheduling and IPC](docs/architecture/ipc.md) | Cooperative request and reply with capability checks |
| [Multicore execution](docs/analysis/reports/2026-12-12-pr51-merged-source.md) | Dedicated QEMU workloads for pinned preemption, cross-core IPC and memory reuse on up to four CPUs |
| [Pi 4 bring-up](docs/roadmap/phases/phase-d.md) | Planning the firmware handoff. No Pi build or physical boot result yet. |

**Pre-alpha scope.** The workloads use fixed, trusted images. General application loading, service supervision, storage, networking and an interactive shell remain outside the current demo.

## Architecture at a glance

The demo crosses the privilege boundary when `hello` invokes a system call.
The IPC exchange runs between two kernel tasks.

```mermaid
flowchart TB
    User["EL0 · hello"] -->|"SVC"| Kernel["EL1 · Tyrne kernel"]
    Demo["EL1 · Tasks A and B"] <-->|"IPC"| Kernel
    Kernel --> HAL["Hardware abstraction layer"]
    HAL --> BSP["QEMU virt board support"]
    BSP --> Machine["AArch64 · GICv2 · UART · Timer"]
```

### What makes Tyrne different

- **Explicit grants.** Tasks use [capabilities](docs/decisions/0014-capability-representation.md) to operate on kernel objects. Yield and exit use the current task identity. [Cross-table revocation](docs/decisions/0023-cross-table-capability-revocation-policy.md) remains an open design question.
- **Small privileged core.** The kernel manages capabilities, IPC, scheduling, memory and interrupt dispatch. The current board support package supplies privileged boot drivers. [Phase E](docs/roadmap/phases/phase-e.md) plans isolated userspace drivers and services.
- **Reviewable boundaries.** Rust is paired with board-specific assembly and an [audit log](docs/audits/unsafe-log.md) for unsafe operations. The [security model](docs/architecture/security-model.md) describes the assumptions behind the current workload.

[Architecture overview](docs/architecture/overview.md) · [Scheduler](docs/architecture/scheduler.md) · [Memory](docs/architecture/memory-management.md) · [Task loader](docs/architecture/task-loader.md) · [Exceptions](docs/architecture/exceptions.md)

## Roadmap

[Kernel](docs/roadmap/phases/phase-a.md), [userspace](docs/roadmap/phases/phase-b.md), [consolidation](docs/roadmap/phases/phase-b2.md) and [multicore qualification](docs/roadmap/phases/phase-c.md) are complete on QEMU.

| Next question | How we plan to answer it |
|---|---|
| Will a Pi 4 boot Tyrne? | [D](docs/roadmap/phases/phase-d.md) starts with a parked image, then identifies a cold boot over serial. Full physical parity comes later. |
| Can small services work together? | [E](docs/roadmap/phases/phase-e.md) starts with a fixed QEMU exchange. Repeat it on Pi 4 before integrating storage and networking. |
| When could a sensor go home? | [F](docs/roadmap/phases/phase-f.md) starts in the lab. Protected communication, [G checks](docs/roadmap/phases/phase-g.md#deployment-prerequisites), tested rollback and operator approval precede a seven-day pilot on one Pi 4. |

[See all phases](docs/roadmap/phases/README.md) · [What first boot will show](docs/roadmap/execution.md#read-the-first-boot) · [Why this order](docs/decisions/0058-hardware-and-service-milestones.md)

### Hardware tiers

[Target tiers](docs/decisions/0004-target-platforms.md) express intended support. Only QEMU runs Tyrne today.

| Tier | Target | Plan |
|---|---|---|
| 1 | QEMU `virt` · AArch64 | Primary development and CI |
| 2 | Raspberry Pi 4, then Pi 5 | [First hardware](docs/roadmap/phases/phase-d.md) and follow-on port |
| 3 | CPU-only Jetson and MMU-capable RISC-V | [Platform expansion](docs/roadmap/phases/phase-h.md) |
| 4 | Mobile-class AArch64 | [Interactive prototype](docs/roadmap/phases/phase-i.md) |

[Phase J](docs/roadmap/phases/phase-j.md) is an optional userspace AI layer. Earlier phases work independently of it.

## Repository layout

| Directory | What lives there |
|---|---|
| [`kernel/`](kernel/) | Kernel objects, capabilities, IPC, scheduling and memory |
| [`hal/`](hal/) · [`test-hal/`](test-hal/) | Portable hardware contracts and host-only test implementations |
| [`bsp-qemu-virt/`](bsp-qemu-virt/) | Reset, vectors, MMU bootstrap and QEMU device drivers |
| [`userland/hello/`](userland/hello/) · [`tyrne-user/`](userland/tyrne-user/) | EL0 program and syscall wrappers |
| [`tools/`](tools/) | Build, smoke, performance and documentation checks |

### Documentation map

- **Understand a decision** — [Architecture chapters](docs/architecture/README.md) · [ADR index](docs/decisions/README.md) · [Glossary](docs/glossary.md)
- **Follow the work** — [Live focus](docs/roadmap/current.md) · [Tasks](docs/analysis/tasks/README.md) · [Reviews](docs/analysis/reviews/README.md)
- **Reproduce a check** — [Guides](docs/guides/README.md) · [CI](docs/guides/ci.md) · [Evidence](docs/guides/review-evidence.md)

### Engineering disciplines

The [standards](docs/standards/README.md) cover decision records, testing, review, unsafe code and the exclusion of proprietary blobs.
Repository text is in English. Architecture diagrams use Mermaid.

```sh
cargo host-test
cargo host-clippy
tools/build-userland.sh
cargo kernel-clippy
cargo fmt --check
```

The host checks cover the portable crates. The target Clippy check uses the debug userland image built immediately before it.
Agent workflows start in [AGENTS.md](AGENTS.md) and [CLAUDE.md](CLAUDE.md).

## Contributing

Issues, documentation corrections, references and design reviews are welcome.
Please read [the contribution guide](CONTRIBUTING.md) before proposing code. Report sensitive issues through [the disclosure process](SECURITY.md).

### Naming

*Tyrne* rhymes with *Berne*. The project adopted the name in April 2026.

## License

[Apache License 2.0](LICENSE) · [Attribution and notices](NOTICE)
