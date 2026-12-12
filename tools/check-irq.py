#!/usr/bin/env python3
"""Verify the isolated ADR-0052 timer workload, including actual exception origins."""

import argparse
from collections import Counter
import hashlib
import importlib.util
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("observer", ROOT / "tools/check-smp.py")
guest = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(guest)
require = guest.require
DONE = "tyrne: irq qualification complete"
IRQ = "Taking exception 5 [IRQ] on CPU "
PRIV = "Taking exception 1 [Undefined Instruction] on CPU 0"
EL0_ENTRY = 0x800000
SYNDROMES = {"timer": 0x6232F806, "daif": 0x620793E4}


def check_frame(dis, *, preempt=False, remote=False):
    symbols = {label: int(addr, 16) for addr, label in
               re.findall(r"^([0-9a-f]+) <(tyrne_\w+)>:$", dis, re.M)}
    ops = {int(addr, 16): " ".join(op.partition("//")[0].lower().split())
           for addr, op in re.findall(r"^([0-9a-f]+):\s+(.+)$", dis, re.M)}
    if not preempt:
        report = symbols["tyrne_irq_report"]
        require(ops[report] == "stlr w1, [x0]" and
                ops[report + 4] == f"b {symbols['tyrne_rejected']:#x} <tyrne_rejected>",
                "peer report followed by application access")
    enter = symbols["tyrne_run_enter"]
    require([ops[enter + 4 * i] for i in range(3)] == [
        "mov sp, x0", f"bl {symbols['tyrne_run_ready']:#x} <tyrne_run_ready>",
        f"b {symbols['tyrne_run_restore']:#x} <tyrne_run_restore>"],
        "setup must publish from the private stack before restoring")
    for i in range(16):
        dest = "tyrne_irq_save" if i in (5, 9) else "tyrne_run_fault"
        if preempt and i == 8:
            dest = "tyrne_svc_save"
        require(ops[symbols["tyrne_run_vectors"] + 128 * i] == f"b {symbols[dest]:#x} <{dest}>",
                "unexpected run vector")
    pairs = ["x0, x1, [sp]"] + [f"x{i}, x{i + 1}, [sp, #{i * 8:#x}]" for i in range(2, 30, 2)]
    quads = [f"q{i}, q{i + 1}, [sp, #{272 + 16 * i:#x}]" for i in range(0, 32, 2)]
    save = [
        "sub sp, sp, #0x340", *("stp " + pair for pair in pairs),
        "mrs x0, sp_el0", "stp x30, x0, [sp, #0xf0]", "mrs x0, elr_el1",
        "mrs x1, spsr_el1", "stp x0, x1, [sp, #0x100]", *("stp " + pair for pair in quads),
        "add x2, sp, #0x310", "mrs x0, fpcr", "mrs x1, fpsr", "stp x0, x1, [x2]",
        "mrs x0, tpidr_el0", "mrs x1, tpidrro_el0", "stp x0, x1, [x2, #0x10]",
        "mrs x0, tpidr_el1", "stp x0, xzr, [x2, #0x20]", "msr fpcr, xzr", "msr fpsr, xzr",
        "clrex", "mov x0, sp", f"bl {symbols['tyrne_timer_entry']:#x} <tyrne_timer_entry>",
    ]
    restore = [
        "add x2, sp, #0x310", "ldp x0, x1, [x2, #0x10]", "msr tpidr_el0, x0",
        "msr tpidrro_el0, x1", "ldp x0, x1, [x2]", "msr fpcr, x0", "msr fpsr, x1",
        *("ldp " + pair for pair in quads), "ldp x0, x1, [sp, #0x100]", "msr elr_el1, x0",
        "msr spsr_el1, x1", "ldp x30, x0, [sp, #0xf0]", "msr sp_el0, x0",
        *("ldp " + pair for pair in pairs), "add sp, sp, #0x340", "eret",
    ]
    if preempt:
        svc = save[:-1] + [f"bl {symbols['tyrne_svc_entry']:#x} <tyrne_svc_entry>",
                           f"b {symbols['tyrne_run_restore']:#x} <tyrne_run_restore>"]
        idle = ["sub sp, sp, #0x340", f"bl {symbols['tyrne_idle_check']:#x} <tyrne_idle_check>",
                f"cbnz x0, {symbols['tyrne_run_restore']:#x} <tyrne_run_restore>",
                "add sp, sp, #0x340", "dsb sy", "wfi", "msr daifclr, #0x2", "isb",
                "msr daifset, #0x2", "isb", f"b {symbols['tyrne_run_idle']:#x} <tyrne_run_idle>"]
        for label, expected_ops in [("tyrne_svc_save", svc), ("tyrne_run_idle", idle)]:
            for i, expected in enumerate(expected_ops):
                pc = symbols[label] + 4 * i
                require(ops[pc] == expected, f"{label} {pc:#x} expected {expected}, got {ops[pc]}")
        reject = f"{symbols['tyrne_rejected']:#x} <tyrne_rejected>"
        affinity = ["mrs x2, mpidr_el1", "ubfx x3, x2, #32, #8", f"cbnz x3, {reject}"]
        indexed = affinity + ["and x2, x2, #0xffffff", "cmp x2, #0x3", f"b.hi {reject}"]
        stop = symbols["tyrne_run_stop"]
        tails = [(symbols["tyrne_run_failure"] + 4, indexed), (stop + 16, indexed)]
        if remote or "tyrne_notify_stop" in symbols:
            require("tyrne_notify_stop" in symbols, "missing remote stop notification")
            notify = f"{stop:#x} <tyrne_run_stop>"
            start = symbols["tyrne_notify_stop"]
            require([ops[start + 4*i] for i in range(4, 8)] ==
                    ["cmp w0, #0x2", f"b.lo {notify}", "cmp w0, #0x4", f"b.hi {notify}"],
                    "remote stop notification must bound the admitted count")
            tails.append((start + 32, affinity + [
                "and w2, w2, #0xffffff", "cmp w2, w0", f"b.hs {notify}"]))
        for start, expected in tails:
            require([ops[start + 4*i] for i in range(len(expected))] == expected,
                    f"terminal affinity check failed at {start:#x}")
        require(ops[stop + 56] == "stlr w1, [x3]" and
                ops[stop + 60] == f"b {reject}",
                "post-acknowledgement access")
    base = symbols["tyrne_irq_save"]
    require(symbols["tyrne_run_restore"] == base + 4 * len(save), "wrong ERET entry")
    for i, expected in enumerate(save + restore):
        pc = base + 4 * i
        require(ops[pc] == expected, f"IRQ {pc:#x} expected {expected}, got {ops[pc]}")


GIC_EVENTS = ("gic_cpu_read", "gic_cpu_write", "gic_set_irq")
GIC_INTERFACE = re.compile(r"gic_cpu_(read|write) cpu (\d+) iface \1 at (0x\w+):? (0x\w+)")


def bank_events(trace, count):
    banks = [[] for _ in range(count)]
    for line in trace.splitlines():
        if line.startswith(("gic_cpu_read ", "gic_cpu_write ")):
            match = GIC_INTERFACE.fullmatch(line)
            require(match, f"unrecognized GIC interface trace {line}")
            action, cpu, address, value = match.groups()
            offset = int(address, 16)
            if offset in (12, 16):
                require(int(cpu) < count, "unexpected GIC CPU")
                banks[int(cpu)].append((action, offset, int(value, 16)))
        elif line.startswith("gic_set_irq irq 27 "):
            match = re.fullmatch(r"gic_set_irq irq 27 level ([01]) cpumask (0x\w+) target (0x\w+)", line)
            require(match, f"unrecognized PPI trace {line}")
            level, mask, target = (int(v, 0) for v in match.groups())
            require(mask == target and mask in {1 << i for i in range(count)}, "unexpected PPI destination")
            banks[mask.bit_length() - 1].append(("level", level))
    return banks


def check_gic(trace, count, case):
    for cpu, ops in enumerate(bank_events(trace, count)):
        samples = 8 if cpu == 0 and not case else 4
        cycle = [("level", 1), ("read", 12, 27), ("level", 0), ("write", 16, 27)]
        expected = [("read", 12, 1023)] + cycle * samples
        # A newly armed compare may assert while the privileged fault
        # is being handled. The masked tail disables it without an IAR.
        if case and ops == expected + [("level", 1), ("level", 0)]:
            continue
        require(ops == expected, f"CPU {cpu} IAR, level or EOI error {ops}")


def check_failure(request, symbols, args, version):
    # QEMU 8.2 omits the saved SPSR field. Require it on newer versions
    # even if their trace has no SPSR lines. Timer frames are also checked
    # inside the guest.
    symbols["trace_spsr"] = version["major"] >= 9
    if not symbols["trace_spsr"]:
        print("QEMU before 9: saved SPSR can be absent from the emulator trace")
    address = symbols["TYRNE_FAILED"] - guest.OFFSET
    state = request("human-monitor-command", **{"command-line": f"xp /1wx {address:#x}"})
    print("sticky failure", state.strip())
    require(int(state.split(":")[1], 16) == int(bool(args.privilege)), "wrong sticky failure state")


def trace_values(trace, prefix, fields):
    values = []
    for line in trace.splitlines():
        if line.startswith(prefix):
            match = re.fullmatch(fields, line)
            require(match, f"malformed QEMU exception field: {line}")
            values.append(tuple(int(part, 0) for part in match.groups()))
    return values


def check_single_cpu_exceptions(trace, symbols, case):
    # GIC lines may appear between exception fields. Keep the entire ordered
    # exception stream so a correct field from another event cannot satisfy it.
    fields = [line for line in trace.splitlines() if line.startswith((
        "Taking exception", "...from EL", "...with ESR", "...with SPSR",
        "...with ELR", "...to EL", "Exception return"))]
    sections = "\n".join(fields).split("\nTaking exception ")
    spin = symbols["tyrne_irq_spin"]
    require(sections[0] == f"Exception return from AArch64 EL1 to AArch64 EL1 PC {spin:#x}",
            "unexpected initial EL1 entry")
    origins = [1] * 4 + [0] * (1 if case else 4)
    require(len(sections) == len(origins) + 1, "unexpected single-CPU exception count")
    spsr = symbols["trace_spsr"] or any(line.startswith("...with SPSR") for line in fields)

    for index, (section, origin) in enumerate(zip(sections[1:], origins)):
        trap = case and origin == 0
        header = (PRIV if trap else IRQ + "0").removeprefix("Taking exception ")
        ec = 0x18 if trap else 0
        vector = symbols["tyrne_run_vectors"] + (0x400 if trap else 0x280 if origin else 0x480)
        saved_status = 0xA0000345 if origin else 0xA0000340
        entry = (
            re.escape(header) + f"\n\\.\\.\\.from EL{origin} to EL1\n"
            + rf"\.\.\.with ESR {ec:#x}/(0x[\da-f]+)\n"
            + (rf"\.\.\.with SPSR {saved_status:#x}\n" if spsr else "")
            + r"\.\.\.with ELR (0x[\da-f]+)\n"
            + rf"\.\.\.to EL1 PC {vector:#x} PSTATE 0x3c5"
        )
        if not trap:
            entry += r"\nException return from AArch64 EL1 to AArch64 EL([01]) PC (0x[\da-f]+)"
        match = re.fullmatch(entry, section)
        require(match, f"invalid IRQ or privilege exception fields in event {index + 1}")
        syndrome, saved = (int(word, 0) for word in match.groups()[:2])
        if trap:
            require(syndrome == SYNDROMES[case] and saved == EL0_ENTRY, "wrong privilege syndrome or address")
        else:
            allowed = (spin, spin + 4) if origin else (EL0_ENTRY, EL0_ENTRY + 4)
            require(saved in allowed, "unexpected saved exception address")
            destination = (origin, saved)
            if index == 3:
                destination = (0, EL0_ENTRY)
            elif index == 7:
                destination = (1, symbols["tyrne_irq_finish"])
            require(tuple(int(word, 0) for word in match.groups()[2:]) == destination,
                    f"IRQ returned to the wrong PC or EL in event {index + 1}")


def check_exception_fields(trace, count, symbols, case):
    if count == 1:
        check_single_cpu_exceptions(trace, symbols, case)
        return
    # QEMU may interleave lines from different vCPUs. The field inventories
    # cover every event without depending on cross-CPU line order.
    el1_irqs = 4 * count
    el0_irqs = 0 if case else 4
    el0_events = el0_irqs + int(bool(case))
    firmware_calls = 0 if count == 1 else 3 * count + 1
    vectors = symbols["tyrne_run_vectors"]
    spin = symbols["tyrne_irq_spin"]
    origin = trace_values(trace, "...from EL", r"\.\.\.from EL(\d+) to EL(\d+)")
    expected_origins = Counter({(1, 2): firmware_calls, (1, 1): el1_irqs, (0, 1): el0_events})
    require(Counter(origin) == +expected_origins, "unexpected origin")

    vector = trace_values(trace, "...to EL", r"\.\.\.to EL(\d+) PC (0x[\da-f]+) PSTATE (0x[\da-f]+)")
    expected_vectors = Counter({(1, vectors + 0x280, 0x3C5): el1_irqs,
                                (1, vectors + 0x480, 0x3C5): el0_irqs,
                                (1, vectors + 0x400, 0x3C5): int(bool(case))})
    require(Counter(vector) == +expected_vectors, "wrong exception vector or handler PSTATE")

    statuses = trace_values(trace, "...with SPSR", r"\.\.\.with SPSR (0x[\da-f]+)")
    if symbols["trace_spsr"] or statuses:
        require(Counter(statuses) == Counter({(0xA0000345,): el1_irqs, (0xA0000340,): el0_events}),
                "incorrect exception return mask or flags")

    syndromes = trace_values(trace, "...with ESR", r"\.\.\.with ESR (0x[\da-f]+)/(0x[\da-f]+)")
    require(Counter(ec for ec, _ in syndromes) ==
            +Counter({0x0: el1_irqs + el0_irqs, 0x16: firmware_calls, 0x18: int(bool(case))}),
            "unexpected exception syndrome class")
    if case:
        # IRQ ISS values vary with QEMU/interrupt timing. A synchronous
        # privilege trap has an exact instruction syndrome and fault PC.
        require(syndromes[-1] == (0x18, SYNDROMES[case]), "wrong privilege syndrome")

    saved = trace_values(trace, "...with ELR", r"\.\.\.with ELR (0x[\da-f]+)")
    el1_pcs, el0_pcs = {spin, spin + 4}, {EL0_ENTRY, EL0_ENTRY + 4}
    require(len(saved) == el1_irqs + el0_events and
            sum(pc in el1_pcs for pc, in saved) == el1_irqs and
            sum(pc in el0_pcs for pc, in saved) == el0_events,
            "unexpected saved exception address")
    if case:
        require(saved[-1] == (EL0_ENTRY,), "wrong privilege fault address")

    returns = trace_values(trace, "Exception return", r"Exception return from AArch64 EL(\d+) "
                          r"to AArch64 EL(\d+) PC (0x[\da-f]+)")
    require(Counter((source, target) for source, target, _ in returns) ==
            Counter({(1, 1): el1_irqs + (0 if case else count), (1, 0): 1 if case else 4}),
            "incorrect exception return count")
    kernel = [pc for _, target, pc in returns if target == 1]
    user = [pc for _, target, pc in returns if target == 0]
    finish = symbols["tyrne_irq_finish"]
    require(sum(pc in el1_pcs for pc in kernel) == el1_irqs and
            kernel.count(finish) == (0 if case else count), "unexpected EL1 return address")
    require(user[0] == EL0_ENTRY and all(pc in el0_pcs for pc in user), "unexpected EL0 return address")


def verify(log, trace, count, console, symbols, cpus, case):
    del console
    check_gic(trace, count, case)
    records = [line for line in log.splitlines() if line.startswith("tyrne: core ")]
    require(len(records) == count and not any(s in log for s in (
        guest.DISPATCH, guest.FAILED, guest.UNSUPPORTED, guest.HELLO, "panic", "fault", "Abort")),
        "missing admission or unexpected diagnostic")
    base = symbols["TYRNE_IRQ_STACKS"]
    require(symbols["__bss_start"] <= base and base + 4 * 16384 <= symbols["__boot_pt_start"]
            and base % 16 == 0, "unreserved run stack")
    banks = set()
    for i, row in enumerate(records):
        banks.add(guest.check_row(row, i, count, symbols, cpus[i], parked=False))
        guest.check_park(cpus[i], symbols["tyrne_reject_wait"])
        lo = base + 16384 * i
        require(lo + 16 <= cpus[i]["SP"] <= lo + 16384 and cpus[i]["SP"] % 16 == 0,
                "unexpected terminal stack")
    require(len(banks) == count and len({cpu["SP"] for cpu in cpus.values()}) == count,
            "local stack or scheduler bank reused")
    events = [line for line in trace.splitlines() if line.startswith("Taking exception")]
    calls = 0 if count == 1 else 3 * count + 1
    require(events[:calls] == [guest.HVC] * calls and trace.count("...handled as PSCI call") == calls,
            "unexpected firmware trace")
    expected = Counter({IRQ + str(i): 4 for i in range(count)})
    expected[IRQ + "0"] += 0 if case else 4
    if case:
        require(events[-1] == PRIV and DONE not in log and "tyrne: irq cpu" not in log, "privilege test returned")
        tail = trace.rsplit(PRIV, 1)[1]
        require("...from EL0 to EL1" in tail.splitlines() and
                not any(line.startswith("Exception return") for line in tail.splitlines()),
                "wrong privilege fault or unexpected resumption")
        events.pop()
    else:
        require(all(word not in trace for word in ("Abort", "Undefined", "fault", "unimplemented")),
                "unexpected trace diagnostic")
        reports = [line for line in log.splitlines() if line.startswith("tyrne: irq")]
        require(reports == [f"tyrne: irq cpu={i} el1=4 el0={4 if i == 0 else 0} source=27 registers=ok canary=ok"
                            for i in range(count)] + [DONE], "wrong IRQ reports")
    require(Counter(events[calls:]) == expected, "missing or repeated interrupt")
    check_exception_fields(trace, count, symbols, case)


def reject(check, *args):
    try:
        check(*args)
    except ValueError:
        return
    raise ValueError(f"negative control passed {check.__name__}")


def paired_controls(trace, symbols, case):
    no_spsr = re.sub(r"^\.\.\.with SPSR [^\n]+\n", "", trace, flags=re.M)
    legacy = dict(symbols, trace_spsr=False)
    check_single_cpu_exceptions(no_spsr, legacy, case)
    strict = dict(symbols, trace_spsr=True)
    reject(check_single_cpu_exceptions, no_spsr, strict, case)
    # Exercise event binding even on a host whose QEMU omits the SPSR field.
    with_spsr = re.sub(
        r"(\.\.\.from EL([01]) to EL1\n\.\.\.with ESR [^\n]+\n)",
        lambda match: match[1] + f"...with SPSR 0xa000034{5 if match[2] == '1' else 0}\n",
        no_spsr)
    check_single_cpu_exceptions(with_spsr, strict, case)
    for prefix in ("...with SPSR", "...to EL1 PC"):
        lines = with_spsr.splitlines()
        entries = [i for i, line in enumerate(lines) if line.startswith(prefix)]
        first, last = entries[0], entries[-1]
        lines[first], lines[last] = lines[last], lines[first]
        reject(check_single_cpu_exceptions, "\n".join(lines), strict, case)
    spin = symbols["tyrne_irq_spin"]
    first_elr = re.search(r"^\.\.\.with ELR (0x[\da-f]+)$", with_spsr, re.M)
    moved = spin + 4 if int(first_elr[1], 0) == spin else spin
    changed = with_spsr[:first_elr.start(1)] + f"{moved:#x}" + with_spsr[first_elr.end(1):]
    reject(check_single_cpu_exceptions, changed, strict, case)
    print("PASS synthetic rejection: swapped event fields and saved PC unrelated to return")


def controls(log, trace, count, console, symbols, cpus, case):
    args = (count, console, symbols, cpus, case)
    verify(log, trace, *args)
    for old, new in (("canary=ok", "canary=bad"), ("source=27", "source=26"), (DONE, "")):
        reject(verify, log.replace(old, new, 1), trace, *args)
    for change in (trace.replace(IRQ, "lost ", 1), trace + IRQ + "0\n", trace + PRIV + "\n",
                   trace.replace("PSTATE 0x3c5", "PSTATE 0x345", 1)):
        reject(verify, log, change, *args)
    if symbols["trace_spsr"]:
        change = trace.replace("SPSR 0xa0000345", "SPSR 0xa00003c5", 1)
        reject(verify, log, change, *args)
    eoi = next(line for line in trace.splitlines() if line.startswith("gic_cpu_write ") and "0x00000010 " in line)
    reject(verify, log, trace.replace(eoi, "", 1), *args)
    reject(verify, log, eoi + "\n" + trace, *args)
    reject(verify, log, trace.replace("level 0", "level 1", 1), *args)
    if count == 1:
        paired_controls(trace, symbols, case)
    print("PASS synthetic rejection: missing or spurious EOI and failed deassertion")
    print("PASS synthetic rejection: canary, source, report, missed/extra IRQ, fault and mask")


def privilege_controls(log, trace, count, console, symbols, cpus, case):
    args = (count, console, symbols, cpus, case)
    verify(log, trace, *args)
    paired_controls(trace, symbols, case)
    # Older QEMU omits the SPSR line. Normalize the known single-core
    # trace shape for this parser test, after verifying the original.
    if not symbols["trace_spsr"] and "...with SPSR" not in trace:
        trace = re.sub(r"(\.\.\.from EL([01]) to EL1\n\.\.\.with ESR [^\n]+\n)",
                       lambda match: (match[1] + f"...with SPSR 0xa000034{5 if match[2] == '1' else 0}\n"),
                       trace)
        symbols = dict(symbols, trace_spsr=True)
        args = (count, console, symbols, cpus, case)
        verify(log, trace, *args)
    syndrome = f"{SYNDROMES[case]:#x}"
    returns = "Exception return from AArch64 EL1 to AArch64 EL0 PC "
    changes = (
        ("ELR 0x800000\n", "ELR 0x8000000\n"),
        ("SPSR 0xa0000340\n", "SPSR 0xa00003400\n"),
        (f"ESR 0x18/{syndrome}\n", f"ESR 0x18/{syndrome}0\n"),
        (returns + "0x800000\n", returns + "0x800008\n"),
        (returns + "0x800000\n", returns + "0x800000\n" + returns + "0x810000\n"),
    )
    for old, new in changes:
        require(trace.count(old) == 1, f"missing or ambiguous control field {old.strip()}")
        reject(verify, log, trace.replace(old, new, 1), *args)
    print(f"PASS {case} synthetic rejection: wrong ELR, SPSR, ESR, EL0 return address and extra return")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("--smp", required=True, type=int, choices=(1, 2, 3, 4))
    parser.add_argument("--timeout", type=int, default=15)
    parser.add_argument("--debug-console", action="store_true")
    parser.add_argument("--privilege", choices=("timer", "daif"))
    parser.add_argument("--controls", action="store_true", help="exercise observation failures")
    args = parser.parse_args()
    require(1 <= args.timeout <= 120, "timeout must be in 1..120 seconds")
    require(not args.privilege or args.smp == 1, "privilege controls run on one CPU")
    llvm = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], cwd=ROOT, text=True).strip()).parent / "bin"
    dis = subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn",
                                   "--print-imm-hex", args.elf], text=True)
    check_frame(dis)
    if args.controls and not args.privilege:
        restore = dis.index("<tyrne_run_restore>:")
        reject(check_frame, dis[:restore] + dis[restore:].replace("q30, q31", "q28, q29", 1))
    args.failure, args.unimp, args.el2 = args.privilege, True, False
    with tempfile.TemporaryDirectory(prefix="tyrne-irq-") as tmp:
        if args.privilege:
            section = Path(tmp) / "image"
            copy = Path(tmp) / "private.elf"
            subprocess.run([llvm / "llvm-objcopy", f"--dump-section=.rodata={section}", args.elf, copy], check=True)
            data, rodata = args.elf.read_bytes(), section.read_bytes()
            print(f"input SHA256={hashlib.sha256(data).hexdigest()}")
            pulse = bytes.fromhex("00040091ffffff17")
            require(data.count(rodata) == 1 and rodata.count(pulse) == 1, "ambiguous test image")
            start = data.index(rodata) + rodata.index(pulse)
            # Only change the embedded EL0 instruction in the private file.
            # MSR CNTV_CTL_EL0, X0 or MSR DAIFSet, #2, followed by the loop.
            word = 0xd51be320 if args.privilege == "timer" else 0xd50342df
            copy.write_bytes(data[:start] + word.to_bytes(4, "little") + data[start + 4:])
            args.elf = copy
        observer = (privilege_controls if args.privilege else controls) if args.controls else verify
        guest.run(args, observer, (DONE,), trap_stop=PRIV if args.privilege else None,
                  extra_trace=GIC_EVENTS, inspect=check_failure)
        if args.controls and not args.privilege:
            # Withhold the completion trigger from the observer. Even a
            # successful masked park must not satisfy this deadline.
            args.timeout = 2
            try:
                guest.run(args, verify, ("never present",))
            except TimeoutError as error:
                require(str(error) == "guest did not reach expected stop", str(error))
                print("PASS: independent missing-completion timeout")
            else:
                raise ValueError("no missing-completion timeout")
    print(f"PASS: {args.smp} CPU(s), {args.privilege or 'IRQ preservation'}")


if __name__ == "__main__":
    main()
