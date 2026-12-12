#!/usr/bin/env python3
"""Check standalone and concurrent userland conversion in a clean export."""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import tempfile

from qemu_source import extract_archive, head_archive


def check(tree):
    folder = tree / "userland/hello"

    def run(profile, build, *, diagnostic=None):
        target = tree / f"target-{profile}"
        command = ["tools/build-userland.sh"] if build else ["cargo", "kernel-build"]
        if profile == "release":
            command.append("--release")
        result = subprocess.run(command, cwd=tree, env=dict(os.environ, CARGO_TARGET_DIR=str(target)),
                                capture_output=True, text=True, timeout=120)
        if diagnostic:
            if not result.returncode or diagnostic not in result.stdout + result.stderr:
                raise RuntimeError(f"missing expected rejection {diagnostic}: {result.stderr}")
        elif result.returncode:
            raise RuntimeError(result.stderr)

    profiles = ("debug", "release")
    (folder / "hello.bin").write_bytes(b"legacy output")
    expected = {}
    for profile in profiles:
        run(profile, False, diagnostic=f"missing or empty {profile} userland image")
        run(profile, True)
        image = folder / f"hello.{profile}.bin"
        expected[profile] = image.read_bytes()
        image.unlink()
    with ThreadPoolExecutor(max_workers=2) as pool:
        jobs = [pool.submit(run, profile, True) for profile in profiles]
        for job in jobs:
            job.result()
    for profile in profiles:
        if (folder / f"hello.{profile}.bin").read_bytes() != expected[profile]:
            raise RuntimeError(f"changed {profile} payload during concurrent conversion")
        (folder / "hello.bin").write_bytes(b"non-authoritative")
        run(profile, False)
        elf = tree / f"target-{profile}/aarch64-unknown-none/{profile}/tyrne-bsp-qemu-virt"
        if expected[profile] not in elf.read_bytes():
            raise RuntimeError(f"missing {profile} payload in kernel")
        print("PASS", profile, "missing-image rejection, concurrent conversion and BSP embedding")


if __name__ == "__main__":
    archive = head_archive(Path(__file__).resolve().parents[1])
    with tempfile.TemporaryDirectory(prefix="tyrne-profiles-") as work:
        root = Path(work)
        extract_archive(archive, root)
        check(root)
