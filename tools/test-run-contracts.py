#!/usr/bin/env python3
"""Check the run SVC encoding and distinguish sending from collection at exit."""
import argparse
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

from qemu_source import extract_archive, head_archive

ROOT = Path(__file__).resolve().parents[1]
remote = runpy.run_path(str(ROOT / "tools/test-remote-ipc.py"))
guest, require, replace = (remote[name] for name in ("guest", "require", "replace"))


def arrange(tree, case):
    directory = tree / "bsp-qemu-virt/src"
    if case == "svc-one":
        replace(directory / "ipc_users.s", "    svc #0\n    cmp x0, #0x205",
                "    svc #1\n    cmp x0, #0x205")
    else:
        # On the client's last receive, observe both sends under the lock.
        # Exit with its ordinary success code without collecting the reply.
        path = directory / "remote.rs"
        anchor = "        let (effect, target) = dispatch_pinned"
        replace(path, anchor, """        if owner == domain.owners[0] && args.number == 2 && VERSIONS[0].sample() == 2 {
            return (SyscallEffect::Terminate(0xc4), None);
        }
""" + anchor)
        anchor = "    mark(here.id(), 4);"
        replace(path, anchor, """    if r == 0 && sends == 2 && !drained {
        mark(here.id(), 7);
    }
""" + anchor)


def check(log, trace, count, console, symbols, cpus, case):
    state = symbols["final"]
    require(count == 2 and state["SETUP"] == [2] and state["FAILED"] == [1]
            and state["STOP"] == [0] and state["STOPPED"] == [1, 1, 0, 0]
            and "panic" not in log, "missing run failure or unexpected stop")
    for cpu in cpus.values():
        guest.check_park(cpu, symbols["tyrne_reject_wait"])
    if case == "svc-one":
        require(state["CAUSE"] == [2, 0, 0, 0] and "...with ESR 0x15/0x56000001" in trace,
                "wrong SVC failure")
    else:
        require(state["CAUSE"] == [1, 0, 0, 0] and state["COMPLETE"][0] == 0
                and state["REMOTE"][7] == 1 and state["OBS"][6] == 3 and state["OBS"][15] == 2,
                "uncollected delivery was not independently witnessed and rejected")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, required=True)
    dest = parser.parse_args().artifacts.resolve()
    dest.mkdir(parents=True, exist_ok=True)
    archive = head_archive(ROOT)
    for case in ("uncollected", "svc-one"):
        with tempfile.TemporaryDirectory(prefix="tyrne-run-control-") as tmp:
            tree = Path(tmp)
            extract_archive(archive, tree)
            arrange(tree, case)
            target = tree / "target"
            env = dict(os.environ, CARGO_TARGET_DIR=str(target))
            for profile in ("debug", "release"):
                flags = ["--release"] if profile == "release" else []
                for cmd in (["tools/build-userland.sh"], ["cargo", "kernel-build", "--features", "remote-ipc"]):
                    subprocess.run(cmd + flags, cwd=tree, env=env, check=True, timeout=120)
                elf = dest / f"{case}-{profile}.elf"
                shutil.copyfile(target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt", elf)
                # The diagnostic is carried separately. Use the regular run
                # snapshot without any marker or private proof export.
                args = argparse.Namespace(elf=elf, smp=2, debug_console=False, el2=False,
                                          unimp=True, timeout=20, failure="normal")
                def verify(log, trace, count, console, symbols, cpus, _unused):
                    check(log, trace, count, console, symbols, cpus, case)
                guest.run(args, verify, observed=remote["observed"], inspect=remote["inspect"],
                          artifact_prefix=elf.with_suffix(""))
                print("PASS", case, profile, flush=True)


if __name__ == "__main__":
    main()
