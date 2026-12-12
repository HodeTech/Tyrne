#!/usr/bin/env python3
"""Exercise T-067 with the production SVC handler and private, pre-seal mappings."""

import argparse
import hashlib
import importlib.util
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile

from qemu_source import extract_archive, head_archive

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("bindings", ROOT / "tools/test-core-bindings.py")
bindings = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(bindings)
guest, replace, require = bindings.guest, bindings.replace, bindings.require
BASE = 0x800000
PAGE = 4096
BRK = 0xd4200000
SVC64 = 0x56000000
MASKS = {"debug": 0x200, "serror": 0x100, "irq": 0x80, "fiq": 0x40}
IPC_WITNESS = "tyrne: private EL0 IPC message and capability collected"


def diagnostic(syndrome):
    return f"tyrne: unhandled-class exception; ESR_EL1 = {syndrome:#018x}; class id = 0"


def image(console):
    """Return the trusted flat A64 test bytes and exact SVC return PCs."""
    ops, pcs = [], []

    def mov(reg, value):
        require(0 <= value < 2**32, "immediate out of range")
        ops.extend([0xd2800000 | ((value & 65535) << 5) | reg,
                    0xf2a00000 | ((value >> 16) << 5) | reg])  # MOVZ, MOVK LSL 16

    def call(number, status=None):
        mov(8, number)
        ops.append(0xd4000001)  # SVC #0
        pcs.append(BASE + len(ops) * 4)
        if status is not None:
            # CMP X0, #status / B.EQ past BRK. All seven payload words
            # must remain zero on rejection, verified by CBZ / BRK.
            ops.extend([0xf100001f | (status << 10), 0x54000040, BRK])
            for reg in range(1, 8):
                ops.extend([0xb4000040 | reg, BRK])

    # A whole chunk of 256 printable bytes precedes the missing page.
    for pointer, length in ((BASE + 4 * PAGE, 16), (BASE + PAGE - 256, 257), (BASE + 2 * PAGE, 8)):
        mov(0, 0)
        mov(1, pointer)
        mov(2, length)
        call(5, 3 if console else 1)  # FaultAddress or BadSyscallNumber
    mov(0, int(console))  # Genuine dropped endpoint slot in this user table.
    mov(5, int(console) + 1)  # Live transferable capability.
    call(1, 0x201)  # Ipc(StaleHandle)
    # The identical transfer to the same endpoint via its live handle
    # must enqueue. A consumed cap, waiting receiver or occupied queue fails.
    mov(0, int(console) + 2)
    mov(1, 0x1234)
    mov(2, 0x56)
    mov(3, 0x78)
    mov(4, 0x9a)
    mov(5, int(console) + 1)
    call(1)
    ops.extend([0xb4000040, BRK, 0xf100043f, 0x54000040, BRK])  # X0=OK, X1=Enqueued
    mov(0, 0)
    call(4)
    ops.append(BRK)
    code = struct.pack(f"<{len(ops)}I", *ops)
    require(len(code) < PAGE - 256, "test overwrote cross-page marker")
    return code.ljust(3 * PAGE, b"K"), pcs


def arrange_image(main):
    replace(main, 'include_bytes!(env!("TYRNE_HELLO_IMAGE"))', 'include_bytes!("boundary.bin")')


def arrange(tree):
    main = tree / "bsp-qemu-virt/src/main.rs"
    # Preserve the loader, caller, software walker, SVC dispatch and UART.
    arrange_image(main)
    anchor = "        // Program the controller now."
    replace(main, anchor, """        {
            use tyrne_hal::{MappingFlags, Mmu};
            use tyrne_kernel::mm::{cap_map, cap_unmap, get_address_space};
            let mmu = MMU.get(&here);
            let table = &*BOOTSTRAP_AS_TABLE.borrow(&here);
            let arena = &mut *AS_ARENA.borrow_mut(&here);
            let cap = loaded.as_cap;
            let CapObject::AddressSpace(handle) = table.lookup(cap).unwrap().object()
                else { panic!("missing loaded address space") };
            assert_eq!(loaded.entry_va.0, 0x800000);
            assert_eq!(loaded.stack_top_va.0, 0x804000);
            let hole = VirtAddr(0x801000);
            let supervisor = VirtAddr(0x802000);
            let retained = cap_unmap(table, cap, mmu, arena, hole).unwrap();
            let page = cap_unmap(table, cap, mmu, arena, supervisor).unwrap();
            assert_ne!(page, retained);
            PMM.get(&here).try_with(cpu, |pmm| {
                cap_map(table, cap, mmu, pmm, arena, supervisor, page, MappingFlags::EMPTY).unwrap();
                cap_map(table, cap, mmu, pmm, arena, loaded.stack_top_va, retained, MappingFlags::USER)
            }).unwrap().unwrap();
            let space = get_address_space(arena, handle).unwrap().inner();
            assert!(mmu.translate(space, loaded.entry_va).unwrap().1.contains(MappingFlags::USER));
            assert_eq!(mmu.translate(space, loaded.stack_top_va).unwrap(), (retained, MappingFlags::USER));
            assert_eq!(mmu.translate(space, hole), Err(tyrne_hal::MmuError::NotMapped));
            assert_eq!(mmu.translate(space, supervisor).unwrap(), (page, MappingFlags::EMPTY));
        }

""" + anchor)
    anchor = '    console.write_bytes(b"tyrne: all tasks complete\\n");'
    replace(main, anchor, """    {
        // The EL0 task has exited. Observe the actual sender table and
        // collect the queued delivery through a private kernel receiver.
        let sender = USER_TASK_TABLE.borrow(&here);
        let first = u16::from(cfg!(feature = "debug-console"));
        assert!(sender.lookup(CapHandle::from_raw(first + 1, 0)).is_err());
        let endpoint = sender.lookup(CapHandle::from_raw(first + 2, 0)).unwrap().object();
        let mut receiver = TABLE_A.borrow_mut(&here);
        let receive = receiver.insert_root(Capability::new(CapRights::RECV, endpoint)).unwrap();
        let RecvOutcome::Received { msg, cap: Some(delivered) } = tyrne_kernel::ipc::ipc_recv(
            &mut EP_ARENA.borrow_mut(&here), &mut IPC_QUEUES.borrow_mut(&here), receive, &mut receiver,
        ).unwrap() else { panic!("missing EL0 capability delivery") };
        assert_eq!(msg, Message { label: 0x1234, params: [0x56, 0x78, 0x9a] });
        let received = receiver.lookup(delivered).unwrap();
        assert_eq!(received.object(), endpoint);
        assert_eq!(received.rights(), CapRights::TRANSFER);
        console.write_bytes(b"tyrne: private EL0 IPC message and capability collected\\n");
    }
""" + anchor)
    anchor = "        EP_ARENA.init(ep_arena);"
    replace(main, anchor, """        let private_ep = create_endpoint(&mut ep_arena, Endpoint::new(1)).unwrap();
""" + anchor)
    anchor = "        USER_TASK_TABLE.init(user_task_table);"
    replace(main, anchor, """        let mut user_task_table = user_task_table;
        let stale = user_task_table.insert_root(Capability::new(
            CapRights::SEND, CapObject::Endpoint(private_ep))).unwrap();
        assert_eq!(stale.index(), u16::from(cfg!(feature = "debug-console")));
        assert_eq!(stale.generation(), 0);
        for (delta, rights) in [(1, CapRights::TRANSFER), (2, CapRights::SEND)] {
            let handle = user_task_table.insert_root(Capability::new(
                rights, CapObject::Endpoint(private_ep))).unwrap();
            assert_eq!(handle.index(), stale.index() + delta);
            assert_eq!(handle.generation(), 0);
        }
        user_task_table.cap_drop(stale).unwrap();
        assert!(user_task_table.lookup(stale).is_err());
""" + anchor)


def verify(log, trace, count, console, symbols, cpus, pcs):
    require(log.count(guest.DISPATCH) == log.count(guest.COMPLETE) == 1,
            "missing normal completion")
    require(log.count("received IPC (label=0xaaaa)") == log.count("received reply (label=0xbbbb)") == 1,
            "changed cooperative delivery")
    before = "tyrne: task A -- sending IPC\n"
    require(log.count(before) == log.count(guest.EXIT) == 1 and before + guest.EXIT + "\n" in log,
            "partial console output or missing EL0 exit")
    require(log.splitlines().count(IPC_WITNESS) == 1 and
            log.index(guest.DISPATCH) < log.index(before) < log.index(guest.EXIT) <
            log.index(IPC_WITNESS) < log.index(guest.COMPLETE) and
            not any(word in log + trace for word in ("panic", "Abort", "Undefined", "fault", guest.HELLO)),
            "missing IPC collection witness or unexpected diagnostic order")
    calls = 0 if count == 1 else 3 * count + 1
    events = [line for line in trace.splitlines() if line.startswith("Taking exception")]
    require(events == [guest.HVC] * calls + [guest.SVC] * len(pcs)
            and trace.count("...handled as PSCI call") == calls
            and trace.count(guest.SVC + "\n...from EL0 to EL1") == len(pcs), "unexpected exception or SVC origin")
    require([int(addr, 16) for addr in re.findall(r"\.\.\.with ELR (0x[0-9a-f]+)", trace)] == pcs,
            "missing, reordered or misattributed SVC")
    require(trace.count("Exception return from AArch64 EL1 to AArch64 EL0 PC ") == len(pcs),
            "unexpected resume after task exit")
    check_admission(log, count, symbols, cpus)


def check_admission(log, count, symbols, cpus):
    rows = [line for line in log.splitlines() if line.startswith("tyrne: core ")]
    require(len(rows) == count, "missing or repeated admission")
    banks = {guest.check_row(row, i, count, symbols, cpus[i]) for i, row in enumerate(rows)}
    require(len(banks) == count, "aliased admission banks")


def arrange_el1(tree):
    main = tree / "bsp-qemu-virt/src/main.rs"
    template = (tree / "tools/el0-boundary-proof.rs").read_text()
    anchor = "const PL011_UART_BASE: usize = 0x0900_0000;"
    replace(main, anchor, anchor + "\n\n" + template)
    anchor = '        console.write_bytes(b"tyrne: starting cooperative scheduler\\n");'
    replace(main, anchor, "        exercise_current_el_svc!();\n" + anchor)


def verify_el1(log, trace, count, console, symbols, cpus, case):
    check_admission(log, count, symbols, cpus)
    require(log.splitlines().count(diagnostic(SVC64)) == 1 and log.count("!! tyrne panic !!") == 1
            and not any(marker in log for marker in (guest.DISPATCH, guest.HELLO, guest.EXIT, guest.COMPLETE)),
            "EL1 SVC failed to stop before dispatch")
    require([line for line in trace.splitlines() if line.startswith("Taking exception")] == [guest.SVC]
            and "Exception return" not in trace, "EL1 SVC returned or took another exception")
    lines = trace.splitlines()
    require("...from EL1 to EL1" in lines and "...with ESR 0x15/0x56000000" in lines
            and f"...with ELR {symbols['tyrne_private_el1_svc'] + 8:#x}" in lines
            and f"...to EL1 PC {symbols['tyrne_vectors'] + 0x200:#x} PSTATE 0x3c5" in lines
            and cpus[0]["PSTATE"] & 0x3CF == 0x3C5, "wrong EL1 origin, vector or terminal mask")


def verify_el0_rejection(log, trace, count, console, symbols, cpus, case):
    check_admission(log, count, symbols, cpus)
    immediate, missing_mask = case
    syndrome = SVC64 | immediate
    lines = trace.splitlines()
    require(log.count(guest.DISPATCH) == 1 and log.splitlines().count(diagnostic(syndrome)) == 1
            and log.count("!! tyrne panic !!") == 1
            and not any(m in log for m in (guest.HELLO, guest.EXIT, guest.COMPLETE)),
            "unexpected result on rejected compatibility SVC")
    require([line for line in lines if line.startswith("Taking exception")] == [guest.SVC]
            and guest.SVC + "\n...from EL0 to EL1" in trace
            and f"...with ESR 0x15/{syndrome:#x}" in lines
            and f"...with ELR {BASE + 8:#x}" in lines
            and f"...to EL1 PC {symbols['tyrne_vectors'] + 0x400:#x} PSTATE 0x3c5" in trace
            and "Exception return" not in trace.split(guest.SVC)[-1]
            and cpus[0]["PSTATE"] & 0x3CF == 0x3C5, "wrong lower-EL rejection path")
    saved = [line for line in lines if line.startswith("...with SPSR ")]
    # QEMU 8.2 omits this field. Each variant still replaces exactly one
    # immediate in the otherwise unchanged compatibility entry stub.
    if saved:
        require(saved == [f"...with SPSR {0x3c0 ^ missing_mask:#x}"], "wrong saved EL0 masks")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, required=True)
    args = parser.parse_args()
    archive = head_archive(ROOT)
    args.artifacts.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="tyrne-boundary-") as tmp:
        tree = Path(tmp)
        extract_archive(archive, tree)
        arrange(tree)
        target = tree / "target"
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        for profile in ("debug", "release"):
            flags = ["--release"] if profile == "release" else []
            subprocess.run(["tools/build-userland.sh", *flags], cwd=tree, env=env, check=True)
            for console in (False, True):
                data, pcs = image(console)
                name = f"{profile}-{'on' if console else 'off'}"
                (tree / "bsp-qemu-virt/src/boundary.bin").write_bytes(data)
                (args.artifacts / f"{name}.bin").write_bytes(data)
                features = ["--features", "debug-console"] if console else []
                subprocess.run(["cargo", "kernel-build", *flags, *features], cwd=tree, env=env, check=True)
                elf = args.artifacts / f"{name}.elf"
                shutil.copyfile(target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt", elf)
                print(name, "EL0 SHA256", hashlib.sha256(data).hexdigest(), flush=True)
                for count in (1, 3):
                    guest.run(argparse.Namespace(elf=elf, smp=count, debug_console=console, el2=False,
                                                 unimp=True, timeout=60, failure=pcs), verify)
                    print("PASS", name, count, "FaultAddress" if console else "disabled decode",
                          "stale endpoint, zero payloads, no output, collected capability", flush=True)
    with tempfile.TemporaryDirectory(prefix="tyrne-boundary-el0-reject-") as tmp:
        tree = Path(tmp)
        extract_archive(archive, tree)
        bsp = tree / "bsp-qemu-virt/src"
        arrange_image(bsp / "main.rs")
        cpu = bsp / "cpu.rs"
        original = cpu.read_text()
        target = tree / "target"
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        for profile in ("debug", "release"):
            flags = ["--release"] if profile == "release" else []
            subprocess.run(["tools/build-userland.sh", *flags], cwd=tree, env=env, check=True)
            for name, mask in (*MASKS.items(), ("svc-1", 0)):
                immediate = int(name == "svc-1")
                # MOV X8, #4; SVC #imm; BRK if the trap unexpectedly returns.
                (bsp / "boundary.bin").write_bytes(struct.pack("<3I", 0xd2800088,
                                                               0xd4000001 | (immediate << 5), BRK))
                cpu.write_text(original)
                if mask:
                    replace(cpu, '"mov x8, #0x3c0"', f'"mov x8, #{0x3c0 ^ mask:#x}"')
                subprocess.run(["cargo", "kernel-build", *flags], cwd=tree, env=env, check=True)
                control = f"missing-mask-{name}" if mask else name
                elf = args.artifacts / f"{profile}-{control}.elf"
                shutil.copyfile(target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt", elf)
                guest.run(argparse.Namespace(elf=elf, smp=1, debug_console=False, el2=False,
                                             unimp=True, timeout=15, failure=(immediate, mask)), verify_el0_rejection)
                print("PASS", elf.name, "compatibility trap rejected before syscall dispatch", flush=True)
    with tempfile.TemporaryDirectory(prefix="tyrne-boundary-el1-") as tmp:
        tree = Path(tmp)
        extract_archive(archive, tree)
        arrange_el1(tree)
        target = tree / "target"
        env = dict(os.environ, CARGO_TARGET_DIR=str(target))
        for profile in ("debug", "release"):
            flags = ["--release"] if profile == "release" else []
            subprocess.run(["tools/build-userland.sh", *flags], cwd=tree, env=env, check=True)
            subprocess.run(["cargo", "kernel-build", *flags], cwd=tree, env=env, check=True)
            elf = args.artifacts / f"{profile}-el1-svc.elf"
            shutil.copyfile(target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt", elf)
            guest.run(argparse.Namespace(elf=elf, smp=1, debug_console=False, el2=False,
                                         unimp=True, timeout=15, failure=None), verify_el1)
            print("PASS", elf.name, "current-EL SVC stops before cooperative dispatch", flush=True)


if __name__ == "__main__":
    main()
