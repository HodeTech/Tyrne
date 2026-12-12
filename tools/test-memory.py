#!/usr/bin/env python3
"""T-084. Verify live translation replacement, completion and physical reuse."""

import argparse
from pathlib import Path
import re
import runpy
import shutil
import time

remote = runpy.run_path(str(Path(__file__).with_name("test-remote-ipc.py")))
irq, guest, replace, require, words = (remote[k] for k in ("irq", "guest", "replace", "require", "words"))
CASES = ("normal", "cached", "break", "permission", "data", "rights", "delay", "missing", "before", "after")
MARKER = b"TYRNE_MEM_PROOF\0"


def private(tree):
    directory = tree / "bsp-qemu-virt/src"
    shared = directory / "mmu/shared.rs"
    owner = directory / "mmu/shared/owner.rs"
    shutil.copyfile(tree / "tools/memory-proof.rs", directory / "mmu/proof.rs")
    replace(shared, "mod owner;", 'mod owner;\ninclude!("proof.rs");')
    replace(shared, "        SYNC => {}", "        PROBE => control(here),\n        SYNC => {}")
    replace(shared, "        let here = require_primary();",
            "        let here = require_primary();\n        pending(&here, self, false);")
    replace(shared, "        round(&here, SYNC);",
            "        round(&here, SYNC);\n        pending(&here, self, true);")
    downgrade = "    first.map(store, &mut Tables([None; 3]), first.pages[4], FIRST, false);"
    replace(owner, downgrade, downgrade + "\n    if super::case() == 3 { round(&here, super::PROBE); }")
    # Keep the live, initialized replacement and the real downgraded PA.
    # Change just its data or descriptor and retain the original expectations.
    replace(owner, "Some(NEW),", "Some(if super::case() == 4 { FIRST } else { NEW }),")
    replace(directory / "mmu.rs", "        let bits = flags_to_descriptor_bits(flags);",
            "        let bits = flags_to_descriptor_bits(shared::descriptor_for(root, va, flags));")
    replace(shared, "    let leaf = frame(PAGE.load(Acquire));", """    let leaf = frame(PAGE.load(Acquire));
    let wrong = op == INSPECT && space.generation == 1 && !flags().contains(MappingFlags::WRITE)
        && (case() == 5 || (case() == 4 && expected == 0xaabb_ccdd));
    if wrong && id != 1 { return; }""")
    for anchor, expression in [("require(value == expected);", "value as u32"),
                               ("require(write & 0x7f == 31);", "1 + (write as u32 & 1)")]:
        when = 4 if "value" in expression else 5
        replace(shared, anchor, f"""if wrong && case() == {when} {{
                witness(0, case().into());
                witness(2, {expression});
            }}
            {anchor}""")
    for anchor, hook in [
        ("    TYRNE_MEMORY[id][0].store(epoch, Release);", "    delay(here, op, epoch);"),
        ("        match rendezvous::release", "        before_release(hz);"),
        ("                break;", "                last_report(here);"),
    ]:
        replace(shared, anchor, hook + "\n" + anchor)
    replace(shared, "            RELEASED => {}", """            RELEASED => {
                if case() == 9 { wait(here, || false); }
            }""")


def snapshot(req, symbols, case):
    state = remote["snapshot"](req, symbols, "normal")
    for name, size in (("MEMORY", 64), ("HANDOFF", 1), ("COST", 6)):
        state[name] = words(req, symbols, "TYRNE_" + name, size)
    if case != "normal":
        state["PROOF"] = words(req, symbols, "TYRNE_PROOF", 3)
    return state


def observed(req, symbols, args):
    case = args.failure
    if case in ("delay", "missing") and not hasattr(args, "pending"):
        if words(req, symbols, "TYRNE_PROOF")[0]:
            req("stop")
            try:
                state = snapshot(req, symbols, case)
                if state["MEMORY"][0] == 12:
                    args.pending = state
                    print("awaiting CPU 1", state)
            finally:
                req("cont")
        return False
    if words(req, symbols, "TYRNE_STOPPED", args.smp) != [1] * args.smp:
        return False
    args.final = snapshot(req, symbols, case)
    time.sleep(.04)
    return True


def inspect(req, symbols, args, _version):
    state = snapshot(req, symbols, args.failure)
    print("terminal snapshot", state)
    require(state == args.final, "unstable terminal publication")
    symbols["final"] = state
    symbols["asleep"] = None
    symbols["pending"] = getattr(args, "pending", None)


def successful(state, n):
    rows = state["MEMORY"]
    for i in range(4):
        focused = int(i == 1)
        expected = [34 if n > 1 else 30, 4 + focused, 7] + [focused] * 4
        expected += [int(i == (1 if n > 1 else 0)), 1, 5]
        expected += ([16, 0] if n == 1 else [0, 16]) + [1, 3, 1, 1] if not i else [0] * 6
        require(rows[i*16:i*16+16] == (expected if i < n else [0]*16), f"incomplete memory checks on {i}")
    raw = state["COST"]
    total, maintenance, synchronized = [raw[i] + (raw[i+1] << 32) for i in (0, 2, 4)]
    require(total > synchronized >= maintenance > 0, "inconsistent counter samples")
    print("counter ticks total, maintenance, including reports", total, maintenance, synchronized)


def held(state, controller, broadcasts):
    # Last publication at the terminal snapshot or while paused. No
    # participant can reach a later operation or return any allocation.
    row = state["MEMORY"]
    require(row[0] == controller and row[16] == controller - 1 and row[10:16] == [0, broadcasts, 0, 0, 0, 0]
            and row[17:24] == [2, row[18], 1, 1, 1, 1, 1] and row[18] == 1 + int(controller == 18)
            and not any(state["COST"][:2]), "wrong edit or premature reuse")


def fault(trace, symbols, store):
    syndrome = "9600004f" if store else "96000007"
    pc = symbols["tyrne_proof_write" if store else "tyrne_proof_read"]
    # QEMU 8.2 omits SPSR from its trace.
    pattern = (r"Taking exception 4 \[Data Abort\] on CPU 1\n\.\.\.from EL1 to EL1\n"
               rf"\.\.\.with ESR 0x25/0x{syndrome}\n\.\.\.with FAR 0x800000\n"
               rf"(?:\.\.\.with SPSR 0x[0-9a-f]+\n)?\.\.\.with ELR {pc:#x}\n"
               rf"\.\.\.to EL1 PC {symbols['tyrne_run_vectors'] + 0x200:#x} ")
    match = re.search(pattern, trace)
    require(match, "wrong fault direction, level, VA, PC or vector")
    print(match[0])


def verify(log, trace, n, console, symbols, cpus, case):
    state = symbols["final"]
    if case in ("delay", "missing"):
        pending = symbols["pending"]
        require(pending and pending["HANDOFF"] == [0] and pending["PROOF"] == [CASES.index(case), 0, 0]
                and not any(pending[key][i] for key in ("OBS", "REMOTE", "STOPPED", "FAILED", "CAUSE")
                            for i in range(len(pending[key]))), "no independent pending sample")
        held(pending, 12, 5)
    if case != "normal":
        value = {"data": 0x11335577, "rights": 1, "before": 1}.get(case, 0)
        require(state["PROOF"] == [CASES.index(case), int(case in ("cached", "delay", "before", "after")), value],
                "wrong injection point or observed value")
    if case in ("normal", "delay"):
        require(state["HANDOFF"] == [2], "no transfer to applications")
        successful(state, n)
        remote["verify"](log, trace, n, console, symbols, cpus, "normal")
        if case == "normal":
            for index in (0, 1, 2, 11, 12, 14, 15, 19):
                changed = state["MEMORY"].copy()
                changed[index] ^= 1
                irq.reject(successful, dict(state, MEMORY=changed), n)
        return
    initiator = int(case != "missing")
    trap = case in ("break", "permission")
    causes = [0] * 4
    causes[initiator] = 2 if trap else 1
    require(state["HANDOFF"] == state["FAILED"] == [1] and state["SETUP"] == [n]
            and state["CAUSE"] == causes and state["STOPPED"] == [int(i < n) for i in range(4)]
            and not any(state["OBS"] + state["REMOTE"] + state["COMPLETE"] + state["STOP"] + state["BUSY"]),
            "wrong abort or application entry")
    if case in ("before", "after"):
        successful(state, n)
    else:
        held(state, *{"cached": (12, 4), "break": (13, 5), "permission": (14, 6),
                      "data": (18, 8), "rights": (14, 6), "missing": (12, 5)}[case])
    records = [line for line in log.splitlines() if line.startswith("tyrne: core ")]
    require(len(records) == n and all(word not in log for word in
            (guest.HELLO, guest.DISPATCH, guest.UNSUPPORTED, guest.FAILED, "panic", "fault")), "unexpected UART")
    banks = set()
    for i, record in enumerate(records):
        banks.add(guest.check_row(record, i, n, symbols, cpus[i], parked=False))
        guest.check_park(cpus[i], symbols["tyrne_reject_wait"])
    require(len(banks) == n, "bank alias")
    events = [e for e in trace.splitlines() if e.startswith("Taking exception")]
    hvc = 3 * n + 1
    require(events == [guest.HVC] * hvc + ["Taking exception 4 [Data Abort] on CPU 1"] * trap
            and trace.count("...handled as PSCI call") == hvc and "unimplemented" not in trace,
            "unexpected trap or application interrupt")
    if trap:
        fault(trace, symbols, case == "permission")
        irq.reject(fault, trace, symbols, case != "permission")
    writes, pairs = remote["lifecycle"](trace, n, False)
    target = ((1 << n) - 1) ^ (1 << initiator)
    require(writes == {(target << 16) | 2: 1} and not any(pairs), "unexpected SGI or IAR")


def maintenance(dis):
    ops = [" ".join(line.split(":", 1)[1].lower().split()) for line in dis.splitlines()
           if re.match(r"^[0-9a-f]+:\s+", line)]
    for line in ("tlbi vmalle1is", "tlbi vmalle1"):
        require(sum(ops[i-1:i+3] == ["dsb ish", line, "dsb ish", "isb"] for i in range(1, len(ops))) == 1,
                "missing or duplicated completion sequence")
    require(ops.count("tlbi vmalle1is") == 1, "unrelated broadcast")
    probes = [i for i, op in enumerate(ops) if op.startswith("at s1e0")]
    require({ops[i].split(",")[0] for i in probes} == {"at s1e0r", "at s1e0w"} and all(
            ops[i+1] == "isb" and re.fullmatch(r"mrs x\d+, par_el1", ops[i+2]) for i in probes),
            "unserialized AT query")


def exercise(elf, n, console, case):
    args = argparse.Namespace(elf=elf, smp=n, debug_console=console, el2=False, unimp=True,
                              timeout=20, failure=case)
    guest.run(args, verify, observed=observed, inspect=inspect, extra_trace=(*irq.GIC_EVENTS, "gic_dist_write"))
    print("PASS", elf.name, n, case, flush=True)


def check_image(dis, elf, console):
    irq.check_frame(dis, preempt=True)
    maintenance(dis)
    irq.reject(maintenance, dis.replace("vmalle1is", "vmalle1"))
    for count in (1, 2, 4):
        exercise(elf, count, console, "normal")


if __name__ == "__main__":
    remote["matrix"](__doc__, "memory-check", CASES, MARKER, private, exercise, check_image,
                     lambda case: 4 if case in ("delay", "after") else 2)
