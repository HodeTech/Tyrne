#!/usr/bin/env python3
"""T-082. Real timer rotation, owner progress, SVC, WFI and bounded stops."""

import argparse
from collections import Counter
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]


def module(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / f"tools/{name}.py")
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


irq = module("check-irq")
guest, require = irq.guest, irq.require
replace = module("test-core-bindings").replace
WIDTH = 15


def words(request, symbols, label, count=1):
    address = symbols[label] - guest.OFFSET
    require(0 <= address < 2**32 and address % 4 == 0, "unreserved observation word")
    data = request("human-monitor-command", **{"command-line": f"xp /{count}wx {address:#x}"})
    values = [int(w, 16) for w in re.findall(r"0x[0-9a-f]+", data)]
    require(len(values) == count, f"invalid observation {label}: {data}")
    return values


def snapshot(request, symbols):
    return {name: words(request, symbols, "TYRNE_" + name, count) for name, count in
            (("SETUP", 1), ("FAILED", 1), ("STOP", 1), ("STOPPED", 4), ("OBS", 4 * WIDTH))}


def ready(request, symbols, args):
    if args.failure == "no-timer":
        observed = words(request, symbols, "TYRNE_STOP") == [1]
    else:
        stopped = words(request, symbols, "TYRNE_STOPPED", args.smp)
        observed = stopped == ([1, 0] if args.failure == "missing" else [1] * args.smp)
    if not observed:
        return False
    before = snapshot(request, symbols)
    time.sleep(.075)
    require(before == snapshot(request, symbols), "observation changed after terminal publication")
    args.final = before
    return True


def inspect(request, symbols, args, version):
    final = snapshot(request, symbols)
    print("terminal snapshot", final)
    require(final == getattr(args, "final", None), "incomplete or unstable terminal state")
    symbols["terminal"] = final
    symbols["trace_spsr"] = version["major"] >= 9


def verify(log, trace, count, console, symbols, cpus, case):
    del console
    state = symbols["terminal"]
    require(state["SETUP"] == [count] and state["FAILED"] == [int(case in ("panic", "fault"))]
            and state["STOP"] == [int(case not in ("panic", "fault"))], "wrong terminal decision")
    expected = [int(i < count) for i in range(4)]
    if case == "missing":
        expected[1] = 0
    if case == "no-timer":
        expected[0] = 0
    require(state["STOPPED"] == expected, "incomplete acknowledgement set")
    records = [line for line in log.splitlines() if line.startswith("tyrne: core ")]
    require(len(records) == count and not any(word in log for word in
            (guest.DISPATCH, guest.HELLO, guest.FAILED, guest.UNSUPPORTED, "panic", "fault")),
            "unexpected admission or console access")
    banks = set()
    rows = [state["OBS"][i*WIDTH:(i+1)*WIDTH] for i in range(4)]
    require(not any(state["OBS"][count*WIDTH:]), "inactive CPU made progress")
    for i, record in enumerate(records):
        cpu = cpus[i]
        banks.add(guest.check_row(record, i, count, symbols, cpu, parked=False))
        low = symbols["TYRNE_IRQ_STACKS"] + 16384 * i
        require(low + 16 <= cpu["SP"] <= low + 16384 and cpu["SP"] % 16 == 0, "wrong run stack")
        if case == "no-timer":
            require(cpu["PC"] == symbols["tyrne_idle_delivery"] - 4 and cpu["PSTATE"] & 0x3cf == 0x3c5,
                    f"expected masked sleep, got {cpu}")
        else:
            guest.check_park(cpu, symbols["tyrne_reject_wait"])
    require(len(banks) == count, "aliased CPU banks")
    events = [line for line in trace.splitlines() if line.startswith("Taking exception")]
    calls = 0 if count == 1 else 3 * count + 1
    require(events[:calls] == [guest.HVC] * calls and trace.count("...handled as PSCI call") == calls,
            "firmware event mismatch")
    require(not any(word in trace for word in ("Abort", "fault", "unimplemented", "Undefined")),
            "unexpected exception diagnostic")
    if case in ("fault", "panic"):
        witness = ("Taking exception 7 [Breakpoint] on CPU 0" if case == "fault" else guest.SVC)
        require(events.count(witness) == 1 and
                all(e == witness or e in [irq.IRQ + str(i) for i in range(count)] for e in events[calls:]),
                "missing fault witness or unexpected event")
        require(rows[0][12] >= 2 and not any(row[6] for row in rows), "fault outside concurrent work")
        return
    totals = Counter()
    observations = irq.bank_events(trace, count)
    for i, row in enumerate(rows[:count]):
        ticks, a, b, rotations, yields, resumes, exits, idle, wakes, overlap, done_a, done_b, turns, adv_a, adv_b = row
        require(0 < a <= 2**26 and adv_a >= 2 and done_a == idle == 1, f"no forward progress on CPU {i}")
        if i == 0:
            require(0 < b <= 2**26 and adv_b >= 2 and turns >= 4 and rotations >= turns - 1 and
                    (yields, resumes, exits, done_b) == (1, 1, 3, 1), "incomplete A/B rotation, SVC or exit")
        else:
            require((b, rotations, yields, resumes, exits, done_b, turns, adv_b) == (0, 0, 0, 0, 1, 0, 0, 0),
                    "wrong peer task ownership")
        if count > 1:
            require(overlap > 0, f"no overlap with CPU {i}")
        require((wakes == 0 if case == "no-timer" else wakes > 0) and ticks > wakes, "missing idle wake")
        totals[irq.IRQ + str(i)] = ticks
        totals[guest.SVC[:-1] + str(i)] = 5 if i == 0 else 1
        cycle = [("level", 1), ("read", 12, 27), ("level", 0), ("write", 16, 27)]
        expected_ops = [("read", 12, 1023)] + cycle * ticks
        require(observations[i] in (expected_ops, expected_ops + [("level", 1), ("level", 0)]),
                f"wrong timer sequence on CPU {i}")
    require(Counter(events[calls:]) == totals, "extra, missing or misattributed exception")
    wake = sum(row[8] for row in rows)
    ticks = sum(row[0] for row in rows)
    vectors = symbols["tyrne_run_vectors"]
    for offset, expected_n in [(0x280, wake), (0x480, ticks - wake), (0x400, count + 4)]:
        require(trace.count(f"...to EL1 PC {vectors+offset:#x} PSTATE 0x3c5") == expected_n,
                f"incorrect vector count at {offset:#x}")
    require(trace.count("...from EL1 to EL1") == wake and
            trace.count("...from EL0 to EL1") == ticks - wake + count + 4, "wrong EL origin")
    require(trace.count("Exception return from AArch64 EL1 to AArch64 EL0 PC ") == ticks - wake + count + 4,
            "wrong number of user returns")


def private(tree, case):
    mode = tree / "bsp-qemu-virt/src/preempt.rs"
    vectors = tree / "bsp-qemu-virt/src/run_vectors.s"
    if case == "fault":
        replace(mode, "0x68, 0x00, 0x80, 0xd2,", "0x00, 0x00, 0x20, 0xd4,")
    elif case == "panic":
        anchor = "    let effect = syscall(&here, local, i, frame);"
        replace(mode, anchor, '    assert!(i != 2, "private panic during SVC");\n' + anchor)
    elif case == "no-timer":
        replace(vectors, "    wfi", "    msr cntv_ctl_el0, xzr\n    isb\n    wfi")
    elif case == "missing":
        replace(vectors, "    stlr w1, [x3]", "    cbnz x2, tyrne_rejected\n    stlr w1, [x3]")


def exercise(elf, n, console, case):
    args = argparse.Namespace(elf=elf, smp=n, debug_console=console, el2=False, unimp=True,
                              timeout=30, failure=case)
    def check(log, trace, count, enabled, symbols, cpus, failure):
        verify(log, trace, count, enabled, symbols, cpus, failure)
        if not failure and count == 2:
            for field, value in (("STOPPED", [1, 0, 0, 0]), ("FAILED", [1]),
                                 ("OBS", [0] * (4 * WIDTH))):
                changed = dict(symbols, terminal={**symbols["terminal"], field: value})
                irq.reject(verify, log, trace, count, enabled, changed, cpus, failure)
            irq.reject(verify, log, trace + "Taking exception 7 [Breakpoint] on CPU 0\n",
                       count, enabled, symbols, cpus, failure)
            print("Synthetic rejection: missing owner, failure, no progress, extra exception")

    guest.run(args, check, observed=ready, inspect=inspect, extra_trace=irq.GIC_EVENTS)
    print("PASS", elf.name, n, case or "pinned preemption", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, required=True)
    parser.add_argument("--case", choices=("normal", "panic", "fault", "no-timer", "missing"))
    args = parser.parse_args()
    dest = args.artifacts.resolve()
    dest.mkdir(parents=True, exist_ok=True)
    source = subprocess.check_output(["git", "write-tree"], cwd=ROOT, text=True).strip()
    print("Source tree", source, flush=True)
    archive = subprocess.check_output(["git", "archive", source], cwd=ROOT)
    llvm = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], cwd=ROOT, text=True).strip()).parent / "bin"
    for case in (None, "fault", "panic", "no-timer", "missing"):
        if args.case and args.case != (case or "normal"):
            continue
        with tempfile.TemporaryDirectory(prefix="tyrne-preempt-") as tmp:
            tree = Path(tmp)
            subprocess.run(["tar", "-xf", "-"], input=archive, cwd=tree, check=True)
            private(tree, case)
            target = tree / "target"
            env = dict(os.environ, CARGO_TARGET_DIR=str(target))
            for profile in ("debug", "release"):
                flags = ["--release"] if profile == "release" else []
                subprocess.run(["tools/build-userland.sh", *flags], cwd=tree, env=env, check=True)
                for console in ((False,) if case else (False, True)):
                    features = ["--features", "preempt,debug-console" if console else "preempt"]
                    if not case:
                        subprocess.run(["cargo", "clippy", "--target", "aarch64-unknown-none", "-p",
                                        "tyrne-bsp-qemu-virt", *flags, *features, "--", "-D", "warnings"],
                                       cwd=tree, env=env, check=True)
                    subprocess.run(["cargo", "kernel-build", *flags, *features], cwd=tree, env=env, check=True)
                    elf = dest / f"{profile}-{case or ('on' if console else 'off')}.elf"
                    shutil.copyfile(target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt", elf)
                    if not case:
                        dis = subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn",
                                                       "--print-imm-hex", elf], text=True)
                        irq.check_frame(dis, preempt=True)
                    for n in ((1,) if case == "no-timer" else (2,) if case else (1, 2, 4)):
                        exercise(elf, n, console, case)


if __name__ == "__main__":
    main()
