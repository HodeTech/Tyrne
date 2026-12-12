# Phase plan

[Current focus](../current.md) · [How to choose and verify work](../execution.md) · [Task index](../../analysis/tasks/README.md) · [Strategic review](../../analysis/reviews/business-reviews/2026-12-13-roadmap-preparation.md) · [Device readiness](../../analysis/reviews/business-reviews/2026-12-13-device-readiness.md)

Tyrne aims to run a useful device in a real home. The next two questions are whether a Pi 4 can reliably enter our code and whether small userspace services can work together. The plan keeps these results independently testable.

## Phase index

| Phase | State at 2026-12-13 | Outcome and evidence |
|---|---|---|
| [A · Kernel](phase-a.md) | Closed | Cooperative, capability-gated IPC on QEMU. [A6 review](../../analysis/reviews/business-reviews/2026-04-21-A6-completion.md) |
| [B · Userspace](phase-b.md) | Closed | Separate EL0 image, address space and syscalls. [B review](../../analysis/reviews/business-reviews/2026-06-01-phase-b-closure.md) |
| [B.2 · Consolidation](phase-b2.md) | Closed | Six tracks and 47 tasks. [PR 50](../../analysis/reports/2026-12-12-pr50-merged-source.md) |
| [C · Multicore](phase-c.md) | Closed on QEMU | Fixed workloads exercise preemption, remote IPC and memory completion. [PR 51](../../analysis/reports/2026-12-12-pr51-merged-source.md) |
| [D · Pi 4](phase-d.md) | D1 planning | An identifiable serial boot first. Physical A6, B6 and C1–C5 parity at D8. |
| [E · Services](phase-e.md) | Early drafts | Fixed services on `virt` first. At exit, boot without operator help and repeat a synthetic workload with storage, logging, recovery and wired networking on both targets. |
| [F · Home pilot](phase-f.md) | Planned | Build a sensor prototype, rehearse recovery and obtain approval before a seven-day supervised trial on one wired Pi 4. |
| [G · Assurance](phase-g.md) | Planned | Deployment prerequisites first. Measurement, TEE, crypto, TLS, proof pilot and a field-informed assessment for closure. |
| [H · Ports](phase-h.md) | Planned | Pi 5, CPU-only Jetson and MMU-capable RISC-V each run a common physical service scenario. |
| [I · Mobile](phase-i.md) | Stretch | A physical display, touch and battery demonstration across sleep and wake. |
| [J · Userspace AI](phase-j.md) | Optional | Explicit opt-in, feature-specific prerequisites and a working system with the layer removed. |

## Dependency sketch

The solid edges below are normal prerequisites. Read incoming solid edges together. The dashed edge marks the normal D1 prerequisite for E0. Only the reviewed D1 exception can waive it. C still applies. Only one milestone is selected at a time.

```mermaid
flowchart TD
    A["A · IPC"] --> B["B · EL0"] --> B2["B.2 · Consolidation"]
    B2 --> C["C · Multicore"]
    B2 --> D1["D1 · Boot contract and ELF"]
    D1 --> D7["D3 → D7 · Serial cold boot"]
    D7 --> DS["D2 → D4 → D6 → D5 · Board foundations"]
    DS --> D8["D8 · Physical parity"]
    C --> D8
    D1 -. "normally" .-> E0["E0 · Fixed services"]
    C --> E0
    E0 --> E3["E1–E3 · Template, logs, recovery"]
    E3 --> Join["Replay early services on Pi 4"]
    D8 --> Join
    Join --> E6["E4–E6 · Storage, files, network"]
```

[ADR-0040](../../decisions/0040-phase-b2-consolidation-bridge.md) requires B.2 before either C or D. That gate passed. D can start independently of C. Its final hardware comparison includes the completed C contract. Under [ADR-0058](../../decisions/0058-hardware-and-service-milestones.md), prioritize D3 and the short D7 run when ready. See [blocked and resumption cases](../execution.md#choose-the-next-experiment).

### Deployment and expansion

Prepare G evidence alongside the disconnected prototype. Confirm the exact subset against the offline F3 decision before connection. F4 assembly can precede F5. Apply [G connection checks](phase-g.md#deployment-prerequisites) before each networked trial, including updates. A hub-dependent update needs the F3 hub trial first. All update paths need G activation checks. F3 and F5 must both pass before installation.

```mermaid
flowchart TD
    E["E complete"] --> Lab["F1, F2 and offline F3 selection"]
    E --> Prep["G5 initial review and G checks for F3"]
    Lab --> Hub["F3 · Protected lab trial"]
    Prep --> Hub
    E --> Update["F5 · Delivery and activation prerequisites"]
    Update --> Recover["F5 · Update and rollback on target"]
    Hub --> Bench["F4 · Bench rehearsal, G checks and operator approval"]
    Recover --> Bench
    Bench --> Site["F4 · Verify on-site setup"]
    Site --> Field["F4 · Seven days in service"]
    Field --> F["F · Pilot reviewed"]
    Field --> Model["G5 · Field assessment"]
    Model --> G["G · Assurance reviewed"]
    Other["G1, G1.5 and G2–G4 complete"] --> G
```

### Additional platforms and opt-in features

H can begin after D8 and needs the tested service subset for credit. I requires completion of F, G and H. J can be selected independently of I. Its [four hooks](phase-j.md#prerequisites-and-hooks) are individually conditional.

```mermaid
flowchart TD
    D["D8"] --> Port["H · Begin port"]
    Port --> H["H · All ports qualified"]
    Sub["E0–E3 tested subset"] --> H
    F["F complete"] --> I["I · Mobile prototype"]
    G["G complete"] --> I
    H --> I
    E["E complete"] --> J["J · Only on request"]
    G --> J
```

## Why split by file

Each phase owns its milestones, exit criteria, decision ledger and applicable historical findings. The [roadmap](../README.md) explains stable identifiers. Dates identify observations and reviews. They do not set delivery deadlines.

## Living-document note

Update the relevant phase and its task index together. Record structural changes under [ADR-0013](../../decisions/0013-roadmap-and-planning.md). Revisit downstream claims when an input changes. A dependency being eligible never changes a task's status automatically.
