#!/usr/bin/env python3
"""Check the linked AArch64 SVC FP/SIMD save and restore."""

import argparse
from pathlib import Path
import re
import subprocess
import sys


def check_trampoline(disassembly: str) -> None:
    symbols = {
        name: int(address, 16)
        for address, name in re.findall(
            r"^([0-9a-f]+) <(tyrne_vectors|tyrne_sync_trampoline|tyrne_unhandled_exception_trampoline)>:$", disassembly, re.M
        )
    }
    if len(symbols) != 3:
        raise ValueError("missing vector table or SVC trampoline symbol")
    instructions = {
        int(match[1], 16): " ".join(match[2].partition("//")[0].lower().split())
        for line in disassembly.splitlines()
        if (match := re.fullmatch(r"\s*([0-9a-f]+):\s+(.*\S)\s*", line))
    }

    vectors = symbols["tyrne_vectors"]
    trampoline = symbols["tyrne_sync_trampoline"]
    for slot, target in ((0x200, "tyrne_unhandled_exception_trampoline"), (0x400, "tyrne_sync_trampoline")):
        if instructions.get(vectors + slot) != f"b 0x{symbols[target]:x} <{target}>":
            raise ValueError(f"vector slot 0x{slot:x} must branch directly to {target}")

    gpr_pairs = ["x0, x1, [sp]"] + [
        f"x{reg}, x{reg + 1}, [sp, #0x{8 * reg:x}]" for reg in range(2, 30, 2)
    ]
    vec_pairs = [
        f"q{reg}, q{reg + 1}, [sp, #0x{16 + 16 * reg:x}]" for reg in range(0, 32, 2)
    ]
    prologue = [
        "sub sp, sp, #0x110",
        *(f"stp {pair}" for pair in gpr_pairs),
        "mrs x0, sp_el0", "stp x30, x0, [sp, #0xf0]",
        "mrs x0, elr_el1", "mrs x1, spsr_el1", "stp x0, x1, [sp, #0x100]",
        "tst x1, #0x1f", "reject", "and x2, x1, #0x3c0", "cmp x2, #0x3c0", "reject",
        "mrs x0, esr_el1", "tst x0, #0xffff", "reject",
        "lsr x0, x0, #26", "and x0, x0, #0x3f", "cmp x0, #0x15",
    ]
    returning = [
        "sub sp, sp, #0x210", "mrs x0, fpcr", "mrs x1, fpsr", "stp x0, x1, [sp]",
        *(f"stp {pair}" for pair in vec_pairs),
        "msr fpcr, xzr", "msr fpsr, xzr", "add x0, sp, #0x210", "bl <syscall_entry>",
        *(f"ldp {pair}" for pair in vec_pairs),
        "ldp x0, x1, [sp]", "msr fpcr, x0", "msr fpsr, x1", "add sp, sp, #0x210",
        "ldp x0, x1, [sp, #0x100]", "msr elr_el1, x0", "msr spsr_el1, x1",
        "ldp x30, x0, [sp, #0xf0]", "msr sp_el0, x0",
        *(f"ldp {pair}" for pair in gpr_pairs[1:]),
        "ldp x0, x1, [sp]", "add sp, sp, #0x110", "eret",
    ]
    after_eret = trampoline + 4 * (len(prologue) + 1 + len(returning))
    if after_eret not in instructions:
        raise ValueError("missing the non-SVC fault path")
    reject = f"b.ne 0x{after_eret:x}"
    expected = [reject if item == "reject" else item for item in prologue]
    expected.extend([reject, *returning, "mov x0, #0x0", "mrs x1, esr_el1", "bl <panic_entry>"])

    for index, instruction in enumerate(expected):
        address = trampoline + 4 * index
        actual = instructions.get(address, "<missing instruction>")
        normalized = actual.partition(" <")[0] if instruction.startswith("b.ne ") else actual
        normalized = re.sub(r"^bl 0x[0-9a-f]+ ", "bl ", normalized)
        if normalized != instruction:
            raise ValueError(f"at 0x{address:x}, expected {instruction!r}, found {actual!r}")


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
                 "--disassemble-symbols=tyrne_vectors,tyrne_sync_trampoline,tyrne_unhandled_exception_trampoline", str(elf)],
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
