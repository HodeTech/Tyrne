#!/usr/bin/env python3
"""Check standalone and concurrent userland conversion in a clean export."""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import subprocess
import tempfile

from qemu_source import extract_archive, head_archive


def check_embedded_payload(elf, llvm, expected, wrong):
    layout = subprocess.check_output(
        [str(llvm / "llvm-readobj"), "--elf-output-style=GNU", "--sections", "--symbols", "--wide", elf],
        text=True,
    )
    symbols = re.findall(r"^\s*\d+:\s+([0-9a-f]+)\s+(\d+)\s+OBJECT\s+GLOBAL\s+DEFAULT\s+(\d+)"
                         r"\s+tyrne_userspace_image$", layout, re.MULTILINE)
    if len(symbols) != 1:
        raise RuntimeError(f"{elf}: expected one linked userspace image symbol")
    address, size, index = symbols[0]
    section = re.search(rf"^\s*\[\s*{index}\]\s+\.rodata\s+PROGBITS\s+([0-9a-f]+)\s+"
                        r"([0-9a-f]+)\s+([0-9a-f]+)\s+", layout, re.MULTILINE)
    if section is None:
        raise RuntimeError(f"{elf}: userspace image symbol is outside .rodata")
    base, offset, length = (int(value, 16) for value in section.groups())
    relative = int(address, 16) - base
    size = int(size)
    data = elf.read_bytes()[offset:offset + length]
    if (len(data) != length or relative < 0 or relative + size > length or
            data[relative:relative + size] != expected or wrong in data):
        raise RuntimeError(f"{elf}: incorrect linked userspace image bytes or extra profile payload")


def check(tree):
    folder = tree / "userland/hello"
    libdir = subprocess.check_output(["rustc", "--print", "target-libdir"], cwd=tree, text=True).strip()
    llvm = Path(libdir).parent / "bin"
    cargo_arch = "aarch64-unknown-none"

    def run(profile, build, *, diagnostic=None, target=None, extra_env=None):
        target = target or tree / f"target-{profile}"
        command = ["tools/build-userland.sh"] if build else ["cargo", "kernel-build"]
        if profile == "release":
            command.append("--release")
        env = dict(os.environ, CARGO_TARGET_DIR=str(target), **(extra_env or {}))
        result = subprocess.run(command, cwd=tree, env=env, capture_output=True, text=True, timeout=120)
        if diagnostic:
            if not result.returncode or diagnostic not in result.stdout + result.stderr:
                raise RuntimeError(f"missing expected rejection {diagnostic}: {result.stderr}")
        elif result.returncode:
            raise RuntimeError(result.stderr)

    tags = {"debug": b"TYRD", "release": b"TYRR"}
    images = {profile: folder / f"hello.{profile}.bin" for profile in tags}
    (folder / "hello.bin").write_bytes(b"legacy output")
    expected = {}
    for profile, tag in tags.items():
        run(profile, False, diagnostic=f"missing or empty {profile} userland image")
        run(profile, True)
        direct = tree / f"direct-{profile}.bin"
        subprocess.run([str(llvm / "rust-objcopy"), "-O", "binary",
                        tree / f"target-{profile}" / cargo_arch / profile / "hello", direct], check=True)
        expected[profile] = direct.read_bytes()
        image = images[profile]
        if image.read_bytes() != expected[profile] or not expected[profile].endswith(tag):
            raise RuntimeError(f"{profile} conversion differs from the linked, tagged ELF")
        image.unlink()
    untagged = {profile: expected[profile][:-len(tag)] for profile, tag in tags.items()}
    if untagged["debug"] == untagged["release"]:
        raise RuntimeError("profile builds differ only in their linker tags")

    # Both profiles run together, with two writers on each Cargo target and
    # publication path. Each writer converts its private Cargo output.
    with ThreadPoolExecutor(max_workers=4) as pool:
        jobs = [pool.submit(run, profile, True) for profile in tags for _ in range(2)]
        for job in jobs:
            job.result()
    for profile, wrong in (("debug", "release"), ("release", "debug")):
        image = images[profile]
        if image.read_bytes() != expected[profile]:
            raise RuntimeError(f"changed {profile} payload during concurrent conversion")
        image.write_bytes(expected[wrong])
        run(profile, False, diagnostic=f"invalid {profile} userland image")
        image.write_bytes(expected[profile])
        (folder / "hello.bin").write_bytes(b"non-authoritative")
        run(profile, False)
        elf = tree / f"target-{profile}" / cargo_arch / profile / "tyrne-bsp-qemu-virt"
        check_embedded_payload(elf, llvm, expected[profile], expected[wrong])
        print("PASS", profile, "missing and swapped image rejection, concurrent conversion and exact embedding")

    # Replace the source path after BSP validation, at rustc entry. The
    # validated snapshot must still be the bytes linked by rustc.
    wrapper = tree / "replace-public-image.sh"
    wrapper.write_text('''#!/usr/bin/env bash
set -euo pipefail
if [[ " $* " == *" --crate-name tyrne_bsp_qemu_virt "* && -n "${TYRNE_HELLO_IMAGE:-}" ]]; then
    cp userland/hello/hello.release.bin userland/hello/replacement.bin
    mv -f userland/hello/replacement.bin userland/hello/hello.debug.bin
fi
exec "$@"
''')
    wrapper.chmod(0o755)
    target = tree / "target-race-control"
    run("debug", False, target=target, extra_env={"RUSTC_WRAPPER": str(wrapper)})
    if images["debug"].read_bytes() != expected["release"]:
        raise RuntimeError("public-image substitution did not run")
    check_embedded_payload(target / cargo_arch / "debug/tyrne-bsp-qemu-virt", llvm,
                           expected["debug"], expected["release"])
    print("PASS debug verified snapshot survives replacement during rustc entry")

    # A failed producer must not leave the stale release artifact usable.
    stub = tree / "bin/cargo"
    stub.parent.mkdir()
    stub.write_text("#!/usr/bin/env bash\necho deliberate-conversion-failure >&2\nexit 1\n")
    stub.chmod(0o755)
    run("release", True, diagnostic="deliberate-conversion-failure",
        extra_env={"PATH": str(stub.parent) + os.pathsep + os.environ["PATH"]})
    if images["release"].exists():
        raise RuntimeError("failed conversion left stale release payload")
    run("release", False, diagnostic="missing or empty release userland image")
    print("PASS release stale artifact rejected after failed conversion")


if __name__ == "__main__":
    archive = head_archive(Path(__file__).resolve().parents[1])
    with tempfile.TemporaryDirectory(prefix="tyrne-profiles-") as work:
        root = Path(work)
        extract_archive(archive, root)
        check(root)
