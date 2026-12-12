#!/usr/bin/env python3
"""Check the linked AArch64 SVC FP/SIMD save and restore."""

import argparse
from pathlib import Path
import re
import subprocess
import sys


def check_trampoline(disassembly: str) -> None:
    instructions = [
        (int(match[1], 16), " ".join(match[2].lower().split()))
        for line in disassembly.splitlines()
        if (match := re.fullmatch(r"\s*([0-9a-f]+):\s+(.*\S)\s*", line))
    ]
    ops = [instruction for _, instruction in instructions]
    if not ops or ops[0] != "sub sp, sp, #0x110":
        raise ValueError("missing the 272-byte GPR frame at trampoline entry")

    classify = ops.index("mrs x0, esr_el1")
    eret = ops.index("eret", classify)
    if ops[classify : classify + 4] != [
        "mrs x0, esr_el1", "lsr x0, x0, #26", "and x0, x0, #0x3f", "cmp x0, #0x15",
    ]:
        raise ValueError("unexpected SVC64 classification")

    branch = re.fullmatch(r"b\.ne (0x[0-9a-f]+) <[^>]+>", ops[classify + 4])
    if not branch or eret + 1 >= len(ops) or int(branch[1], 16) != instructions[eret + 1][0]:
        raise ValueError("non-SVC branch must skip the FP spill and ERET")

    vec_pairs = [
        f"q{reg}, q{reg + 1}, [sp, #0x{16 + 16 * reg:x}]" for reg in range(0, 32, 2)
    ]
    expected = [
        "sub sp, sp, #0x210", "mrs x0, fpcr", "mrs x1, fpsr", "stp x0, x1, [sp]",
        *(f"stp {pair}" for pair in vec_pairs),
        "msr fpcr, xzr", "msr fpsr, xzr", "add x0, sp, #0x210", "bl <syscall_entry>",
        *(f"ldp {pair}" for pair in vec_pairs),
        "ldp x0, x1, [sp]", "msr fpcr, x0", "msr fpsr, x1", "add sp, sp, #0x210",
        "ldp x0, x1, [sp, #0x100]",
    ]
    for index, instruction in enumerate(expected, start=classify + 5):
        actual = ops[index] if index < eret else "<end of return path>"
        normalized = re.sub(r"^bl 0x[0-9a-f]+ ", "bl ", actual)
        if normalized != instruction:
            raise ValueError(f"expected {instruction!r}, found {actual!r}")

    if ops[eret - 1] != "add sp, sp, #0x110":
        raise ValueError("GPR restore must balance SP before ERET")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path, nargs="+", help="linked QEMU virt kernel ELF")
    args = parser.parse_args()
    try:
        libdir = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip())
        objdump = libdir.parent / "bin" / "llvm-objdump"
        for elf in args.elf:
            disassembly = subprocess.check_output(
                [str(objdump), "-d", "--no-show-raw-insn", "--print-imm-hex",
                 "--disassemble-symbols=tyrne_sync_trampoline", str(elf)],
                text=True,
            )
            try:
                check_trampoline(disassembly)
            except ValueError as error:
                raise ValueError(f"{elf}: {error}") from error
            print(f"PASS: {elf}: returning SVC preserves Q0–Q31, FPCR and FPSR")
    except (OSError, subprocess.CalledProcessError, ValueError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
