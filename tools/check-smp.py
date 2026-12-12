#!/usr/bin/env python3
"""Qualify a QEMU virt boot with an independent stopped-vCPU witness."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

OFFSET = 0xFFFFFFFF00000000
HVC = "Taking exception 11 [Hypervisor Call] on CPU 0"
SVC = "Taking exception 2 [SVC] on CPU 0"
POWERED = "tyrne: rejected CPU 1 powered on"
FAILED = "tyrne: secondary startup failed"
UNSUPPORTED = "tyrne: unsupported CPU topology"
DISPATCH = "tyrne: starting cooperative scheduler"
EXIT = "tyrne: userspace task exited"
COMPLETE = "tyrne: all tasks complete"
HELLO = "hello from userspace"
FIELDS = "aff target pc sp stack el daif tcr ttbr0 ttbr1 mair sctlr bank present online".split()


def require(ok, why):
    if not ok:
        raise ValueError(why)


def validate_switch(ops, empty):
    require(OFFSET <= empty < OFFSET + (1 << 32) and empty % 4096 == 0, "invalid empty alias")
    sequence = (rf"adrp (x\d+), {empty:#x}(?: <[^;]+>)?;and \1, \1, #0xffffffff;"
                r"dsb ish;msr ttbr0_el1, \1;isb;tlbi vmalle1;dsb ish;isb;msr ttbr0_el1, (x\d+);"
                r"mrs (x\d+), tcr_el1;and \3, \3, #0xffffffffffffff7f;msr tcr_el1, \3;isb(?:;|$)")
    match = re.search(sequence, ";".join(ops))
    require(match and match[1] != match[2] and sum(op.startswith("msr ttbr0_el1,") for op in ops) == 2,
            "missing empty-root invalidation interval or incorrect operands")


def validate_writers(disassembly, has_range):
    """Account for every decoded TTBR0 write, including inlined range teardown."""
    counts = {"tyrne_secondary": 1, "tyrne_secondary_high": 1, "boot": 1,
              "retire": 1 + int(has_range), "switch": 2}
    owner = None
    for line in disassembly.splitlines():
        if line.endswith(">:"):
            owner = line.partition("<")[2][:-2]
        if not re.search(r"\bmsr\s+ttbr0_el1,", line, re.I):
            continue
        require(owner, "TTBR0 write outside a function")
        kind = owner
        if "3mmu10switch_low" in owner:
            kind = "switch"
        elif "13mmu_bootstrap13mmu_bootstrap" in owner:
            kind = "boot"
        elif owner == "kernel_main_high" or (has_range and "14mmu_range_test" in owner):
            kind = "retire"
        if kind in ("retire", "tyrne_secondary_high"):
            require(line.rstrip().endswith(", xzr"), "identity root not retired")
        require(counts.get(kind, 0) > 0, f"unexpected TTBR0 write in {owner}")
        counts[kind] -= 1
    require(not any(counts.values()), f"incomplete TTBR0 writer inventory {counts}")


def linked(elf):
    root = Path(__file__).resolve().parents[1]
    lib = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], cwd=root, text=True).strip())
    llvm = lib.parent / "bin"
    listing = subprocess.check_output([llvm / "llvm-nm", "-n", elf], text=True)
    symbols = {name: int(addr, 16) for addr, name in
               re.findall(r"^([0-9a-f]+) [A-Za-z] (\w+)$", listing, re.M)}
    s = symbols
    start, high = s["tyrne_secondary"], s["tyrne_secondary_high"]
    require(s["__text_start"] <= start < high < s["__text_end"] and start % 4 == 0,
            "peer entry outside executable text")
    require(s["__boot_pt_end"] <= s["__secondary_stacks"] and s["__secondary_stacks"] % 4096 == 0
            and s["__stack_bottom"] - s["__secondary_stacks"] == 3 * 16384
            and s["__stack_top"] - s["__stack_bottom"] == 65536
            and s["tyrne_park_vectors"] % 2048 == 0, "invalid linked stack or vector layout")
    dis = subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn",
                                   f"--start-address={start}", f"--stop-address={s['tyrne_park_vectors']}", elf],
                                  text=True)
    ins = {int(addr, 16): " ".join(op.partition("//")[0].lower().split())
           for addr, op in re.findall(r"^([0-9a-f]+):\s+(.+)$", dis, re.M)}
    require(ins[start] == "msr daifset, #0xf" and ins[start + 4] == "mov x19, x0", "entry mask/token")
    low = [ins[a] for a in range(start, high, 4)]
    require(not any(re.search(r"\bsp\b|\[|^bl\b", op) for op in low), "low data/stack/call before claim")
    upper = [ins[a] for a in range(high, s["tyrne_rejected"], 4)]
    for seq, prefixes in [
        (low, ["mrs x1, currentel", "msr vbar_el1", "isb", "mrs x2, mpidr_el1", "msr cpacr_el1",
               "msr fpcr", "msr fpsr", "msr mair_el1", "msr tcr_el1", "msr ttbr0_el1",
               "msr ttbr1_el1", "isb", "dsb", "tlbi vmalle1", "dsb", "isb", "msr sctlr_el1", "isb", "br x1"]),
        (upper, ["msr vbar_el1", "isb", "msr tcr_el1", "msr ttbr0_el1, xzr", "isb", "tlbi vmalle1",
                 "dsb", "isb", "ldar w5", "cmp w19, w5", "b.hs", "ldaxr w9", "stlxr w10",
                 "cbz w10", "subs w8, w8, #0x1", "b.ne", "clrex", "stlr w7, [x4]", "mov sp, x1", "bl "]),
    ]:
        remaining = iter(seq)
        for prefix in prefixes:
            require(any(op.startswith(prefix) for op in remaining), f"missing ordered instruction {prefix}")
    require(upper[-3:-1] == ["mov sp, x1", "mov x0, x19"]
            and all(not re.search(r"\bsp\b|^bl\b", op) for op in upper[:-3])
            and "<tyrne_peer_main>" in upper[-1], "unclaimed stack or Rust entry")
    claim = high + 4 * upper.index("ldaxr w9, [x6]")
    abort = high + 4 * upper.index("clrex")
    claimed = abort + 20

    def branch(at, mnemonic, target):
        return ins[at].split(" <", 1)[0] == f"{mnemonic} {target:#x}"

    require([ins[claim + off] for off in (-16, -12, -8, -4, 4, 12, 20)] ==
            ["add x6, x4, #0x8", "add x6, x6, x19, lsl #2", "mov w7, #0x2",
             "mov w8, #0x10", "cmp w9, #0x1", "stlxr w10, w7, [x6]", "subs w8, w8, #0x1"]
            and branch(claim - 28, "b.hi", abort) and branch(claim - 20, "b.hs", abort)
            and branch(claim + 8, "b.ne", abort) and branch(claim + 16, "cbz w10,", claimed)
            and branch(claim + 24, "b.ne", claim), "incorrect bounded claim or rejection branches")
    require([ins[abort + off] for off in (4, 8, 12)] ==
            ["add x4, x4, #0x4", "mov w7, #0x1", "stlr w7, [x4]"]
            and branch(abort + 16, "b", s["tyrne_rejected"]), "incorrect sticky rejection tail")
    park = s["tyrne_peer_park"]
    require(ins[park - 4] == "stlr w1, [x0]" and park == s["tyrne_publish_ready"] + 8,
            "unexpected ready publication tail")
    for label in ("tyrne_peer_park", "tyrne_reject_wait"):
        pc = s[label]
        require(ins[pc] == "wfe" and ins[pc + 4].startswith(f"b {pc:#x} "), "invalid WFE park")
    witness = s["tyrne_record_pc"]
    require(branch(witness, "adr x0,", witness) and ins[witness + 4] == "ret",
            "invalid record PC witness")
    require(s["__empty_l0"] + 4096 == s["__boot_pt_end"] and s["__empty_l0"] % 4096 == 0
            and s["__boot_pt_end"] - s["__boot_pt_start"] == 7 * 4096, "unprotected empty root")
    sizes = subprocess.check_output([llvm / "llvm-nm", "-S", elf], text=True)
    switches = re.findall(r"^([0-9a-f]+) ([0-9a-f]+) [tT] \S*3mmu10switch_low\S*$", sizes, re.M)
    require(len(switches) == 1, "expected a single post-bootstrap root writer")
    writer, size = (int(n, 16) for n in switches[0])
    require(s["__text_start"] <= writer < writer + size <= s["__text_end"], "invalid writer extent")
    body = subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn",
                                    f"--start-address={writer}", f"--stop-address={writer + size}", elf],
                                   text=True)
    ops = [" ".join(op.partition("//")[0].lower().split()) for op in
           re.findall(r"^[0-9a-f]+:\s+(.+)$", body.split("\n\n", 1)[-1], re.M)]
    validate_switch(ops, s["__empty_l0"])
    full = subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn", elf], text=True)
    validate_writers(full, "14mmu_range_test" in listing)
    return symbols


def stopped_cpus(registers, count):
    parts = re.split(r"(?m)^CPU#(\d+)\s*\r?$", registers)
    result = {}
    for label, block in zip(parts[1::2], parts[2::2]):
        index = int(label)
        require(index not in result, "duplicate stopped CPU")
        values = {key: int(value, 16) for key, value in
                  re.findall(r"\b(PC|SP|PSTATE)=([0-9a-fA-F]+)", block)}
        require("PC" in values and "PSTATE" in values, "incomplete register capture")
        result[index] = values
    require(set(result) == set(range(count)), "incomplete QMP CPU set")
    return result


def traces(log, trace, count, console, symbols, cpus, failure=None):
    lines = log.splitlines()
    for stream in (log, trace):
        require(not any(word in stream for word in ("panic", "fault", "Abort", "Undefined Instruction")),
                "guest fault")
    records = [line for line in lines if line.startswith("tyrne: core ")]
    events = [line for line in trace.splitlines() if line.startswith("Taking exception")]
    calls = 0 if count == 1 else 3 * count + 1
    if failure:
        require([line for line in lines if line in (FAILED, UNSUPPORTED)] == [failure]
                and not records and DISPATCH not in log
                and EXIT not in log and COMPLETE not in log and HELLO not in log, "failure admitted work")
        if failure == UNSUPPORTED:
            require(not any(marker in log for marker in ("tyrne: pmm initialized", "tyrne: address-space-arena",
                                                          "tyrne: MMU address range", "tyrne: perf-bench")),
                    "unsupported topology reached memory or workload initialization")
        require(lines.count(POWERED) == int(failure == FAILED), "wrong power observation")
        calls = 0 if failure == UNSUPPORTED else 3 + count + 2
        require(events == [HVC] * calls, "unexpected failure exception sequence")
        check_park(cpus[0], symbols["tyrne_reject_wait"])
        if failure == FAILED:
            require(count == 2 and lines.index(POWERED) < lines.index(FAILED), "missing failed-peer witness")
            check_park(cpus[1], symbols["tyrne_reject_wait"] - OFFSET)
    else:
        require(events == [HVC] * calls + [SVC, SVC], "wrong firmware or EL0 exception sequence")
        require(trace.count(SVC + "\n...from EL0 to EL1") == 2, "wrong SVC origin")
        require(len(records) == count, "missing or duplicate CPU report")
        require(FAILED not in log and UNSUPPORTED not in log and POWERED not in log, "failure mixed with success")
        require(log.count(HELLO) == int(console), "unexpected greeting count")
        markers = records + [DISPATCH] + ([HELLO] if console else []) + [EXIT, COMPLETE]
        previous = -1
        for marker in markers:
            require(lines.count(marker) == 1 and lines.index(marker) > previous, f"missing, duplicate or unordered {marker}")
            previous = lines.index(marker)
        banks = {check_row(row, index, count, symbols, cpus[index]) for index, row in enumerate(records)}
        require(len(banks) == count, "scheduler bank reused across CPUs")
        require(cpus[0]["PSTATE"] & 0x3CF == 0x3C5, "primary did not stop in masked EL1h")
    require(trace.count("...handled as PSCI call") == calls, "firmware call not handled as PSCI")
    require(len(re.findall(re.escape(HVC) + r"\n\.\.\.from EL1 to EL2\n\.\.\.with ESR [^\n]+\n\.\.\.handled as PSCI call", trace)) == calls,
            "unexpected firmware exception origin")


def is_parked(cpu, address):
    return cpu["PC"] in (address, address + 4) and cpu["PSTATE"] & 0x3CF == 0x3C5


def check_park(cpu, address):
    require(is_parked(cpu, address), f"expected masked EL1h WFE at {address:#x}, got {cpu}")


def sample_cpus(request, count):
    request("stop")
    try:
        regs = request("human-monitor-command", **{"command-line": "info registers -a"})
        return stopped_cpus(regs, count)
    finally:
        request("cont")


def check_row(row, index, count, s, cpu, *, parked=True):
    fields = row.split()
    require(fields[:4] == ["tyrne:", "core", str(index), "ready"], "wrong CPU order")
    pairs = [field.split("=") for field in fields[4:]]
    require([item[0] for item in pairs] == FIELDS, "missing or repeated report field")
    parsed = dict(pairs)
    lo, hi = [int(n, 0) for n in parsed.pop("stack").split("..")]
    v = {k: int(n, 0) for k, n in parsed.items()}
    end = s["__secondary_stacks"] + index * 16384 if index else s["__stack_top"]
    require(hi == end and lo == end - (16384 if index else 65536)
            and lo <= v["sp"] < hi and v["sp"] % 16 == 0, "wrong boot stack")
    require(v["aff"] == index and (v["target"] == 1 << index or count == 1 and v["target"] == 0),
            "unexpected affinity or GIC target")
    require(v["pc"] == s["tyrne_record_pc"]
            and v["el"] == 1 and v["daif"] == 0x3c0 and v["tcr"] == 0x2b5103590
            and v["ttbr0"] == 0 and v["ttbr1"] == s["__boot_pt_l0_hh"] - OFFSET
            and v["mair"] == 0xff00 and v["sctlr"] & 0x030d121f == 0x0005101d, "wrong execution regime")
    require(s["__bss_start"] <= v["bank"] < s["__boot_pt_start"] and v["bank"] % 8 == 0
            and v["present"] == v["online"] == (1 << count) - 1, "invalid bank or membership")
    if index and parked:
        check_park(cpu, s["tyrne_peer_park"])
        require(lo <= cpu["SP"] <= hi and cpu["SP"] % 16 == 0, "parked peer left assigned stack")
    return v["bank"]


def primary_mask_control(log, trace, count, console, symbols, cpus, failure):
    traces(log, trace, count, console, symbols, cpus, failure)
    if failure:
        return
    unmasked = {**cpus, 0: {**cpus[0], "PSTATE": cpus[0]["PSTATE"] & ~0x80}}
    try:
        traces(log, trace, count, console, symbols, unmasked)
    except ValueError as error:
        require(str(error) == "primary did not stop in masked EL1h", str(error))
        print("PASS synthetic rejection: primary terminal IRQ mask clear")
    else:
        raise ValueError("unmasked terminal primary was accepted")


def run(args, verify=traces, stop_on=(), *, trap_stop=None, extra_trace=(), inspect=None, observed=None,
        wait_for_observed=False, artifact_prefix=None):
    def expired(*_):
        raise TimeoutError("independent boot deadline exceeded")

    q = None
    interruption = None
    cleaning = False

    def interrupted(signum, _):
        nonlocal interruption
        if interruption is None:
            interruption = 128 + signum
            # During Popen, defer exit until the guest belongs to us.
            if q is not None and not cleaning:
                raise SystemExit(interruption)

    with tempfile.TemporaryDirectory(prefix="tyrne-smp-") as work:
        uart, trace = (Path(work) / name for name in ("uart", "trace"))
        machine = "virt,gic-version=2,virtualization=" + ("on" if args.el2 else "off") + ",secure=off"
        debug = "int,unimp" if args.unimp else "int"
        debug += "".join(",trace:" + name for name in extra_trace)
        command = ["qemu-system-aarch64", "-accel", "tcg", "-M", machine, "-cpu", "cortex-a72",
                   "-m", "128M", "-smp", str(args.smp), "-display", "none", "-monitor", "none",
                   "-serial", f"file:{uart}", "-d", debug, "-D", str(trace), "-qmp", "stdio", "-S", "-no-reboot",
                   "-kernel", str(args.elf)]
        digest = hashlib.sha256(Path(args.elf).read_bytes()).hexdigest()

        def request(name, **params):
            print(json.dumps({"execute": name, "arguments": params}), file=q.stdin, flush=True)
            for line in q.stdout:
                obj = json.loads(line)
                if "return" in obj:
                    return obj["return"]
                require("error" not in obj, f"QMP {obj}")
            raise ValueError("early emulator exit")

        handlers = {}
        try:
            for sig, handler in ((signal.SIGALRM, expired), (signal.SIGINT, interrupted),
                                 (signal.SIGTERM, interrupted)):
                handlers[sig] = signal.signal(sig, handler)
            if interruption is not None:
                raise SystemExit(interruption)
            q = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            if interruption is not None:
                raise SystemExit(interruption)
            signal.alarm(args.timeout)
            greeting = q.stdout.readline()
            require(greeting, "early emulator exit before QMP greeting")
            version = json.loads(greeting)["QMP"]["version"]["qemu"]
            print(f"QEMU {version} sha256={digest} smp={args.smp}")
            request("qmp_capabilities")
            require(len(request("query-cpus-fast")) == args.smp, "wrong vCPU count")
            symbols = linked(args.elf)
            request("cont")
            # A silent trap is still a failed boot. Reserve a separate,
            # bounded interval to collect the stopped registers for triage.
            deadline = time.monotonic() + args.timeout
            signal.alarm(args.timeout + 2)
            while True:
                require(q.poll() is None, "early emulator exit")
                if time.monotonic() >= deadline:
                    request("stop")
                    registers = request("human-monitor-command", **{"command-line": "info registers -a"})
                    print("deadline CPU state", stopped_cpus(registers, args.smp))
                    raise TimeoutError("guest did not reach expected stop")
                text = uart.read_text(errors="replace")
                if not wait_for_observed and any(
                        marker in text for marker in (FAILED, UNSUPPORTED, "boot-to-end elapsed", "panic", *stop_on)):
                    break
                if trap_stop and trace.exists() and trap_stop in trace.read_text(errors="replace"):
                    break
                if observed and observed(request, symbols, args):
                    break
                time.sleep(.01)
            if not wait_for_observed:
                time.sleep(.03)
            request("stop")
            require(request("query-status")["status"] == "paused", "guest did not pause")
            registers = request("human-monitor-command", **{"command-line": "info registers -a"})
            cpus = stopped_cpus(registers, args.smp)
            print("stopped", cpus)
            if inspect:
                inspect(request, symbols, args, version)
            print("linked", {name: hex(val) for name, val in symbols.items() if name.startswith("tyrne_")})
            request("quit")
            require(q.wait(timeout=2) == 0, "emulator quit failed")
            require(hashlib.sha256(Path(args.elf).read_bytes()).hexdigest() == digest, "ELF changed during run")
            verify(uart.read_text(), trace.read_text(), args.smp, args.debug_console, symbols, cpus, args.failure)
        finally:
            cleaning = True
            signal.alarm(0)
            try:
                if q is not None and q.poll() is None:
                    q.kill()
                    q.wait(timeout=2)
            finally:
                for sig, handler in handlers.items():
                    signal.signal(sig, handler)
                if interruption is not None:
                    raise SystemExit(interruption)
            for path in (uart, trace):
                if path.exists():
                    if artifact_prefix is not None:
                        shutil.copyfile(path, artifact_prefix.with_suffix(f".{path.name}.log"))
                    print(path.read_text(errors="replace"), end="")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf")
    parser.add_argument("--smp", required=True, type=int, choices=range(1, 9))
    parser.add_argument("--timeout", type=int, default=10)
    parser.add_argument("--debug-console", action="store_true")
    parser.add_argument("--unimp", action="store_true", help="also trace unimplemented operations")
    parser.add_argument("--el2", action="store_true")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--bad-token", dest="failure", action="store_const", const=FAILED)
    modes.add_argument("--unsupported", dest="failure", action="store_const", const=UNSUPPORTED)
    args = parser.parse_args()
    if not 0 < args.timeout <= 2147483645:
        parser.error("timeout must be in 1..2147483645")
    if args.failure == FAILED and (args.smp != 2 or args.el2):
        parser.error("bad-token control requires exactly two CPUs at EL1 reset")
    try:
        run(args, primary_mask_control)
    except (OSError, ValueError, KeyError, TimeoutError, subprocess.SubprocessError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    print(f"PASS: {args.smp} CPU(s), {args.failure or 'qualified boot and dispatch'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
