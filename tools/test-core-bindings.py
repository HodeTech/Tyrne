#!/usr/bin/env python3
"""Exercise ADR-0051 boundaries with private source copies and real EL0 guests."""

import argparse
import hashlib
import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from importlib import import_module

from qemu_source import extract_archive, head_archive

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("observer", ROOT / "tools/check-smp.py")
guest = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(guest)
require = guest.require
BSP = Path("bsp-qemu-virt/src")
YIELD = "tyrne: private yield"
MISMATCH = "tyrne: private root mismatch"
CONFLICT = "tyrne: private table conflict"


def replace(path, old, new):
    contents = path.read_text()
    require(contents.count(old) == 1, f"fixture anchor changed in {path}: {old}")
    path.write_text(contents.replace(old, new))


def control(tree, case):
    main = tree / BSP / "main.rs"
    svc = tree / BSP / "syscall.rs"
    if case in ("partial-load", "quarantine"):
        # Fail stack mapping only after the image leaf was actually installed.
        anchor = "        // Walk L0 → L1 → L2, allocating intermediate tables when needed,"
        replace(tree / BSP / "mmu.rs", anchor, """        if va.0 == 0x801000 {
            assert!(self.translate(as_, VirtAddr(0x800000)).is_ok());
            return Err(MmuError::AlreadyMapped);
        }
""" + anchor)
        loader = tree / "kernel/src/obj/task_loader.rs"
        anchor = "    // Unmap stack pages first (reverse install order)."
        replace(loader, anchor, """    let CapObject::AddressSpace(failed) = table.lookup(loaded_as_cap).unwrap().object()
        else { panic!("wrong capability"); };
    let space = crate::mm::get_address_space(as_arena, failed).unwrap();
    let root = space.root_frame(mmu);
    let before_rollback = pmm.stats().free_frames;
    assert_eq!((image_pages_mapped, stack_pages_mapped), (1, 0));
    assert!(mmu.translate(space.inner(), image_base_va).is_ok());
""" + anchor)
        anchor = "    let _ = table.cap_drop(loaded_as_cap);"
        replace(loader, anchor, anchor + """
    assert!(table.lookup(loaded_as_cap).is_err());
    assert!(!table.references_object(CapObject::AddressSpace(failed)));
    let retained = crate::mm::get_address_space(as_arena, failed).unwrap();
    assert_eq!(retained.root_frame(mmu), root);
    for va in [image_base_va, stack_base_va] {
        assert_eq!(mmu.translate(retained.inner(), va), Err(tyrne_hal::MmuError::NotMapped));
    }
    assert_eq!(pmm.stats().free_frames, before_rollback + 1);
    ROLLBACK_VERIFIED.store(true, core::sync::atomic::Ordering::Release);""")
        with loader.open("a") as out:
            out.write("""
/// Private boot witness, sampled only after the PMM transaction ends.
pub static ROLLBACK_VERIFIED: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
""")
        anchor = 'PMM.get(&here)\n                .try_with(cpu,'
        replace(main, anchor, 'let attempted = ' + anchor)
        anchor = '.expect("PMM busy during exclusive boot")'
        replace(main, anchor, anchor + r""";
            assert!(tyrne_kernel::obj::task_loader::ROLLBACK_VERIFIED
                .load(core::sync::atomic::Ordering::Acquire));
            let free = PMM.get(&here).try_with(cpu, |pmm| pmm.stats().free_frames).unwrap();
            assert_eq!(free + 4, pmm_stats.free_frames);
            console.write_bytes(b"tyrne: rollback verified, four table frames retained\n");
            attempted""")
        if case == "quarantine":
            # Reject removal of the committed image before touching
            # the descriptor. The actual loader must strand its frame.
            anchor = "        let path = self.unmap_path(*as_, va).ok_or(MmuError::ProtectedTable)?;"
            replace(tree / BSP / "mmu.rs", anchor, """        if va.0 == 0x800000 {
            return Err(MmuError::ProtectedTable);
        }
""" + anchor)
            replace(loader, "    assert!(mmu.translate(space.inner(), image_base_va).is_ok());",
                    "    let live_leaf = mmu.translate(space.inner(), image_base_va).unwrap();")
            replace(loader, """    for va in [image_base_va, stack_base_va] {
        assert_eq!(mmu.translate(retained.inner(), va), Err(tyrne_hal::MmuError::NotMapped));
    }
    assert_eq!(pmm.stats().free_frames, before_rollback + 1);""", """
    assert_eq!(mmu.translate(retained.inner(), image_base_va), Ok(live_leaf));
    assert_eq!(mmu.translate(retained.inner(), stack_base_va), Err(tyrne_hal::MmuError::NotMapped));
    assert_eq!(pmm.stats().free_frames, before_rollback);""")
            replace(main, "free + 4, pmm_stats", "free + 5, pmm_stats")
            replace(main, "four table frames retained", "four table frames and live leaf retained")
    elif case == "table-identity":
        anchor = "        let mut fallback;"
        replace(svc, anchor, r"""        let foreign = crate::TABLE_A.borrow(here);
""" + anchor)
        replace(svc, ".claim(here, identity)", """.claim(here, {
                    assert_ne!(identity, core::ptr::from_ref(&*foreign).cast_mut());
                    core::ptr::from_ref(&*foreign).cast_mut()
                })""")
        replace(svc, "reject(Rejection::Table));", r"""{ tyrne_hal::Console::write_bytes(
                    crate::CONSOLE.get(here), b"tyrne: private table conflict\n");
                    reject(Rejection::Table) });""")
    elif case == "table-conflict":
        # Any early mutable IPC borrow would now panic. Signal the
        # precise failure arm, using the same named masked rejection park.
        anchor = "        let mut fallback;"
        replace(svc, anchor, """        let _held = (crate::USER_TASK_TABLE.borrow(here),
            crate::EP_ARENA.borrow(here), crate::IPC_QUEUES.borrow(here));
""" + anchor)
        replace(svc, """.claim(here, identity)
                .unwrap_or_else(|| reject(Rejection::Table));""", r""".claim(here, identity)
                .unwrap_or_else(|| {
                    tyrne_hal::Console::write_bytes(crate::CONSOLE.get(here), b"tyrne: private table conflict\n");
                    reject(Rejection::Table)
                });""")
    elif case == "wrong-root":
        anchor = "        let root = space.root().as_usize();"
        replace(svc, anchor, anchor + r'''
        crate::mmu::activate_empty();
        tyrne_hal::Console::write_bytes(crate::CONSOLE.get(here), b"tyrne: private root mismatch\n");''')
    else:
        # Use the existing clobber-aware SVC in this disposable SDK to
        # request yield (3). Exit is unreachable unless it resumed with OK.
        replace(tree / "userland/tyrne-user/src/lib.rs", 'const SYS_CONSOLE_WRITE: u64 = 5;', 'const SYS_CONSOLE_WRITE: u64 = 3;')
        replace(tree / "userland/hello/src/main.rs", "let _ = console_write(HELLO_CONSOLE_CAP, GREETING);",
                "if console_write(HELLO_CONSOLE_CAP, GREETING).is_err() { loop { core::hint::spin_loop(); } }")
        replace(svc, "        SyscallEffect::Reschedule => {", r'''        SyscallEffect::Reschedule => {
            tyrne_hal::Console::write_bytes(crate::CONSOLE.get(&here), b"tyrne: private yield\n");''')
        if case == "yield-identity":
            replace(svc, "!= Some((expected.0, expected.1))",
                    "!= Some((expected.0, tyrne_kernel::mm::BOOTSTRAP_ADDRESS_SPACE_HANDLE))")
        elif case == "yield-root":
            anchor = "                if res.is_err()"
            replace(svc, anchor, "                crate::mmu::activate_empty();\n" + anchor)
        if case in ("yield-root", "yield-identity"):
            anchor = "                if res.is_err()"
            replace(svc, anchor, r'''                tyrne_hal::Console::write_bytes(crate::CONSOLE.get(&here),
                    b"tyrne: private resumed\n");
''' + anchor)
        # B and A return to the FIFO one more time. These additions run
        # inside the existing exclusive cooperative switch blocks.
        for anchor in ['.expect("task A: ipc_send failed");', '.expect("task B: yield_now after reply failed");']:
            replace(main, anchor, anchor + '''
        yield_now(SCHED.as_mut_ptr(&here), CPU.get(&here), activation(&here))
            .expect("fixture handoff");''')


def verify(log, trace, count, console, symbols, cpus, case):
    events = [line for line in trace.splitlines() if line.startswith("Taking exception")]
    require(count == 1 and not console, "private control must run on one CPU without console authority")
    if case == "yield":
        guest.traces(log, trace, count, console, symbols, cpus)
        require(log.count(YIELD) == 1 and log.index(YIELD) < log.index("received IPC") < log.index(guest.EXIT),
                "yield did not suspend across a kernel task and resume")
        return
    guest.check_park(cpus[0], symbols["tyrne_reject_wait"])
    require(guest.EXIT not in log and guest.COMPLETE not in log and guest.HELLO not in log,
            "invalid state reached a normal outcome")
    require(not any(marker in trace for marker in ("fault", "Abort", "Undefined Instruction")),
            "unexpected exception diagnostic")
    if case in ("yield-identity", "yield-root"):
        require(log.count(YIELD) == 1 and log.index(YIELD) < log.index("received IPC")
                and events == [guest.SVC] and "panic" not in log
                and "Exception return" not in trace.split(guest.SVC)[-1],
                "yield did not switch away or returned to the rejected task")
    elif case in ("wrong-root", "table-conflict", "table-identity"):
        marker = MISMATCH if case == "wrong-root" else CONFLICT
        require(log.count(marker) == 1 and "panic" not in log and events == [guest.SVC]
                and guest.SVC + "\n...from EL0 to EL1" in trace
                and "Exception return" not in trace.split(guest.SVC)[-1], "mismatched SVC returned")
    else:
        retained = "four table frames" + (" and live leaf" if case == "quarantine" else "")
        require(log.count(f"tyrne: rollback verified, {retained} retained") == 1
                and log.index("rollback verified") < log.index("!! tyrne panic !!")
                and not events and guest.DISPATCH not in log and "tyrne: core " not in log
                and log.count("!! tyrne panic !!") == 1 and "load_image failed" in log
                and "MapFailed(MmuMapError(AlreadyMapped))" in log, "unproven failed load")


def inspect(request, symbols, args, version):
    words = import_module("test-preempt").words
    cause = words(request, symbols, "TYRNE_SVC_REJECTION")
    require(cause == [{"wrong-root": 3, "table-conflict": 4, "table-identity": 4, "yield-identity": 5, "yield-root": 3}.get(args.failure, 0)],
            f"unexpected cooperative SVC rejection {cause}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, help="retain private ELFs outside the source tree")
    args = parser.parse_args()
    archive = head_archive(ROOT)
    if args.artifacts:
        args.artifacts = args.artifacts.resolve()
        args.artifacts.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(prefix="tyrne-binding-") as tmp:
        for case in ("yield", "yield-identity", "yield-root", "wrong-root", "table-identity", "table-conflict", "partial-load", "quarantine"):
            tree = Path(tmp) / case
            tree.mkdir()
            extract_archive(archive, tree)
            control(tree, case)
            target = tree / "target"
            env = dict(os.environ, CARGO_TARGET_DIR=str(target))
            for profile in ("debug", "release"):
                flags = ["--release"] if profile == "release" else []
                for command in [["tools/build-userland.sh"], ["cargo", "kernel-build"]]:
                    subprocess.run(command + flags, cwd=tree, env=env, check=True, timeout=120)
                elf = target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt"
                if args.artifacts:
                    retained = args.artifacts / f"{case}-{profile}.elf"
                    shutil.copy2(elf, retained)
                    elf = retained
                image = tree / f"userland/hello/hello.{profile}.bin"
                print(case, profile, "EL0", hashlib.sha256(image.read_bytes()).hexdigest())
                guest.run(argparse.Namespace(elf=elf, smp=1, debug_console=False, el2=False,
                                             unimp=True, timeout=10, failure=case), verify, (MISMATCH, CONFLICT, "tyrne: private resumed"), inspect=inspect)
                print("PASS", case, profile, flush=True)


if __name__ == "__main__":
    main()
