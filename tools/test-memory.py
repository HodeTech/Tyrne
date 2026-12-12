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
CASES = ("normal", "cached", "break", "permission", "data", "rights", "delay", "missing", "before", "after",
         "stale", "races", "backing", "mismatch", "writer")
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
        && (case() == 5 || (matches!(case(), 4 | 12) && expected == 0xaabb_ccdd));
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
    # Drive both committed-result fallback branches using a different
    # live root. Preserve the original full obligation in the same scope.
    kernel = tree / "kernel/src/mm/address_space.rs"
    anchor = "fn flush_after_mutation<M: Mmu>"
    replace(kernel, anchor, """/// Disposable post-commit target disagreement.
pub static WRONG_TARGET: core::sync::atomic::AtomicUsize =
        core::sync::atomic::AtomicUsize::new(0);
""" + anchor)
    anchor = "    if let Err(pending) = token.flush(mmu, target) {"
    replace(kernel, anchor, """    let wrong = WRONG_TARGET.load(core::sync::atomic::Ordering::Acquire);
    let token = if wrong != 0 {
        let va = token.virt_addr();
        token.ignore();
        MapperFlush::new(va, PhysFrame::from_aligned(tyrne_hal::PhysAddr(wrong)).unwrap())
    } else { token };
""" + anchor)
    start = "    first.remove(store);\n" + downgrade
    replace(owner, start, "    super::mismatch(other.space.root.as_usize());\n" + start + "\n    super::mismatch(0);")
    anchor = "        if as_.generation != 0 || self.permit.is_some() {"
    replace(directory / "mmu.rs", anchor, anchor + "\n            shared::rejected();")
    anchor = """    fn invalidate_tlb_all(&self) {
        #[cfg(feature = "memory-check")]
        if let Some(permit) = self.permit {
            permit.complete();"""
    replace(directory / "mmu.rs", anchor, anchor + "\n            shared::recovery();")
    anchor = "    fn writer(self) -> bool {"
    replace(shared, anchor, anchor + "\n        await_abort(self);")
    anchor = "    require(GATE.report(id, epoch));"
    replace(shared, anchor, anchor + "\n    abort_writer(here, epoch);")
    stop = "if TYRNE_FAILED.load(Acquire) != 0 || TYRNE_STOP.load(Acquire) != 0 {"
    replace(directory / "preempt.rs", stop, stop +
            "\n        if TYRNE_STOP.load(Acquire) != 0 { crate::mmu::shared::after_release(); }")
    replace(owner, "    super::RETIRED.init(old);", "    super::stale(&old);\n    super::RETIRED.init(old);")
    replace(shared, "    require(GATE.next(here.id()) == Some(epoch));",
            "    require(GATE.next(here.id()) == Some(epoch));\n    closing(here, epoch);")
    other = "    let other = Tree::create(&here, store, 2, OTHER);"
    replace(owner, other, other + "\n    super::ALTERNATE.store(other.pages[6].as_usize(), Release);")
    leaf = "        let descriptor = page_descriptor(pa.as_usize() as u64, bits);"
    replace(directory / "mmu.rs", leaf, "        let pa = shared::backing(root, va, pa);\n" + leaf)
    read = "            let read = probe(false);"
    replace(shared, read, read + """
            if wrong && case() == 12 && read & (super::PAGE_OA_MASK_L3 | 1) == ALTERNATE.load(Acquire) as u64 {
                witness(0, case().into());
                witness(2, u32::from(value == expected));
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
    if case == "races" and len(args.races) < 4:
        epoch = (6, 7, 8, 11)[len(args.races)]
        if words(req, symbols, "TYRNE_PROOF", 3)[1] == epoch:
            req("stop")
            try:
                sample = snapshot(req, symbols, case)
                print("admission closed", sample)
                paused(sample, epoch)
                changed = sample["MEMORY"].copy()
                changed[16] = epoch
                irq.reject(paused, dict(sample, MEMORY=changed), epoch)
                args.races.append(epoch)
            finally:
                req("cont")
        return False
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
    if not remote["pre"]["terminal_cpus"](req, symbols, args.smp):
        return False
    args.final = snapshot(req, symbols, case)
    time.sleep(.04)
    return True


def inspect(req, symbols, args, _version):
    state = snapshot(req, symbols, args.failure)
    print("terminal snapshot", state)
    require(state == args.final, "unstable terminal publication")
    symbols["races"] = args.races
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


def paused(state, epoch):
    expected = {
        6: [5, 0, 0, 0, 0, 0, 0, 0, 0, 1],
        7: [6, 0, 0, 0, 1, 0, 0, 0, 0, 1],
        8: [7, 1, 0, 0, 1, 1, 0, 0, 0, 1],
        11: [10, 2, 1, 0, 1, 1, 1, 1, 0, 1],
    }
    rows = state["MEMORY"]
    require(state["HANDOFF"] == [0] and state["PROOF"] == [11, epoch, {6: 0, 7: 6, 8: 7, 11: 8}[epoch]]
            and rows[0] == epoch and rows[10:16] == [0, 4, 0, 0, 0, 0] and rows[16:26] == expected[epoch]
            and not any(state["STOPPED"] + state["CAUSE"] + state["FAILED"] + state["OBS"]),
            "missing hold or premature report during close")


def held(state, controller, broadcasts, peer=None):
    # Last publication at the terminal snapshot or while paused. No
    # participant can reach a later operation or return any allocation.
    row = state["MEMORY"]
    require(row[0] == controller and row[16] == (peer or controller - 1) and row[10:16] == [0, broadcasts, 0, 0, 0, 0]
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
    if case == "races":
        require(symbols["races"] == [6, 7, 8, 11] and state["PROOF"] == [11, 11, 11], "missing access samples")
    elif case == "writer":
        require(state["PROOF"] == [14, 1, 1], "no abort at the permit load")
    elif case == "mismatch":
        require(state["PROOF"] == [13, 2, 13], "missing committed mismatch recovery")
    elif case != "normal":
        value = {"stale": 1, "backing": 1, "data": 0x11335577, "rights": 1, "before": 1}.get(case, 0)
        require(state["PROOF"] == [CASES.index(case), int(case in ("cached", "delay", "before", "after")), value],
                "wrong injection point or observed value")
    if case == "after":
        require(state["HANDOFF"] == [1], "released state survived application failure")
        successful(state, n)
        return remote["verify"](log, trace, n, console, symbols, cpus, "late")
    if case in ("normal", "delay", "races", "mismatch"):
        require(state["HANDOFF"] == [2], "no transfer to applications")
        successful(state, n)
        busy = remote["verify"](log, trace, n, console, symbols, cpus, "normal")
        if case == "normal":
            for index in (0, 1, 2, 11, 12, 14, 15, 19):
                changed = state["MEMORY"].copy()
                changed[index] ^= 1
                irq.reject(successful, dict(state, MEMORY=changed), n)
        return busy
    initiator = int(case not in ("missing", "stale"))
    trap = case in ("break", "permission")
    causes = [0] * 4
    causes[initiator] = 2 if trap else 1
    require(state["HANDOFF"] == state["FAILED"] == [1] and state["SETUP"] == [n]
            and state["CAUSE"] == causes and state["STOPPED"] == [int(i < n) for i in range(4)]
            and not any(state["OBS"] + state["REMOTE"] + state["COMPLETE"] + state["STOP"] + state["BUSY"]),
            "wrong abort or application entry")
    if case == "before":
        successful(state, n)
    elif case == "writer":
        held(state, 11, 4, peer=11)
    elif case == "stale":
        require(state["MEMORY"] == [22, 3, 6, 0, 0, 0, 0, 1, 1, 2, 12, 0, 1, 1, 0, 0] + [0] * 48,
                "wrong point of stale generic activation")
    else:
        held(state, *{"cached": (13, 4), "break": (13, 5), "permission": (14, 6),
                      "backing": (18, 8), "data": (18, 8), "rights": (14, 6), "missing": (12, 5)}[case])
    records = [line for line in log.splitlines() if line.startswith("tyrne: core ")]
    require(len(records) == n and all(word not in log for word in
            (guest.HELLO, guest.DISPATCH, guest.UNSUPPORTED, guest.FAILED, "panic", "fault")), "unexpected UART")
    banks = set()
    for i, record in enumerate(records):
        banks.add(guest.check_row(record, i, n, symbols, cpus[i], parked=False))
        guest.check_park(cpus[i], symbols["tyrne_reject_wait"])
    require(len(banks) == n, "bank alias")
    events = [e for e in trace.splitlines() if e.startswith("Taking exception")]
    hvc = 0 if n == 1 else 3 * n + 1
    require(events == [guest.HVC] * hvc + ["Taking exception 4 [Data Abort] on CPU 1"] * trap
            and trace.count("...handled as PSCI call") == hvc and "unimplemented" not in trace,
            "unexpected trap or application interrupt")
    if trap:
        fault(trace, symbols, case == "permission")
        irq.reject(fault, trace, symbols, case != "permission")
    writes, pairs = remote["lifecycle"](trace, n, False)
    target = ((1 << n) - 1) ^ (1 << initiator)
    require(writes == ({(target << 16) | 2: 1} if target else {}) and not any(pairs), "unexpected SGI or IAR")
    return 0


def maintenance(dis):
    # Reject even one unrelated local invalidation in peer code. The
    # controller-only boot, mapping and retirement helpers may inline the
    # generic HAL fallbacks. The live switch has a separate operand check.
    owner = ""
    for line in dis.splitlines():
        if line.endswith(">:"):
            owner = line.partition("<")[2][:-2]
        match = re.search(r"\btlbi\s+(\w+)", line, re.I)
        if not match:
            continue
        opcode = match[1].lower()
        if owner in ("tyrne_secondary", "tyrne_secondary_high", "kernel_main_high") or any(
                tag in owner for tag in ("13mmu_bootstrap13mmu_bootstrap", "3mmu10switch_low",
                                         "10unmap_pair", "4Tree6retire")):
            allowed = ("vmalle1",)
        elif "6Permit8complete" in owner:
            allowed = ("vmalle1", "vmalle1is")
        elif any(tag in owner for tag in ("13address_space7cap_map", "13address_space9cap_unmap",
                                          "13address_space20flush_after_mutation")):
            allowed = ("vmalle1", "vae1")
        else:
            allowed = ()
        require(opcode in allowed, f"unexpected {opcode} in {owner}")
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
                              timeout=20, failure=case, races=[])
    def check(log, trace, count, enabled, symbols, cpus, failure):
        args.busy = verify(log, trace, count, enabled, symbols, cpus, failure)
        if failure == "normal" and count > 1:
            remote["busy_controls"](trace, count, symbols)
    guest.run(args, check, observed=observed, inspect=inspect, extra_trace=(*irq.GIC_EVENTS, "gic_dist_write"))
    print("PASS", elf.name, n, case, "busy deliveries", args.busy, flush=True)
    return args.busy


def claim_bound(dis):
    """Require the pinned LLVM lowering to have an acyclic 16-store claim."""
    inside = False
    body = {}
    for line in dis.splitlines():
        label = re.fullmatch(r"[0-9a-f]+ <(.*)>:", line)
        if label:
            inside = "17claim_boot_domain" in label[1] and "8isolated" in label[1]
        elif inside and line.strip():
            match = re.fullmatch(r"([0-9a-f]+):\s+(\S+)(.*)", line)
            require(match is not None, "unknown linked claim instruction")
            body[int(match[1], 16)] = match[2], match[3]
    for op in ("ldxrb", "stxrb"):
        require(sum(m == op for m, _ in body.values()) == 16, f"unexpected {op} count")
    # Follow the pinned frame save/restore, including the debug tail call.
    # Every reachable return must use the restored link register.
    depth = {min(body): 0}
    for pc, (op, args) in sorted(body.items()):
        require(pc in depth, "unreachable instruction in boot claim")
        saved = depth[pc]
        edges = [] if op in ("b", "ret") else [pc + 4]
        operands = " ".join(args.split())
        if op in ("b", "cbnz", "cbz", "tbnz", "tbz") or op.startswith("b."):
            target = re.search(r"(?:^|\s)0x([a-f0-9]+)\s+<", args)
            require(target and int(target[1], 16) in body and int(target[1], 16) > pc,
                    "back edge or escape in boot claim")
            edges.append(int(target[1], 16))
        elif op == "stp":
            require(not saved and operands == "x29, x30, [sp, #-0x10]!", "unexpected claim prologue")
            saved = 1
        elif op == "ldp":
            require(saved and operands == "x29, x30, [sp], #0x10", "unexpected claim epilogue")
            saved = 0
        elif op == "ret":
            require(not operands and not saved, "unexpected boot claim return")
        else:
            require(op in ("adr", "adrp", "add", "ldxrb", "stxrb", "cmp", "csel", "csetm",
                           "tst", "clrex", "mov", "nop"), f"unrecognized boot claim instruction {op}")
            require(not re.match(r"(?:[wx]30|lr|w?sp)\b", operands) and "[sp" not in operands,
                    "unexpected claim frame or link register access")
        for dest in edges:
            require(dest in body and depth.setdefault(dest, saved) == saved, "invalid boot claim path")
    return tuple(next(pc for pc, (op, _) in body.items() if op == wanted)
                 for wanted in ("stxrb", "ret"))


def check_image(dis, elf, console):
    store, exit_pc = claim_bound(dis)
    back_edge = re.sub(rf"^{store+4:x}:.*$", f"{store+4:x}: b 0x{store:x} <retry>", dis, flags=re.M)
    irq.reject(claim_bound, back_edge)
    for instruction in ("ret x12", "mov x30, x8", "mov sp, x8"):
        altered = re.sub(rf"^{exit_pc:x}:.*$", f"{exit_pc:x}: {instruction}", dis, flags=re.M)
        irq.reject(claim_bound, altered)
    print("PASS bounded exclusive claim", elf.name)
    remote["check_remote_frame"](dis)
    maintenance(dis)
    irq.reject(maintenance, dis.replace("vmalle1is", "vmalle1"))
    irq.reject(maintenance, dis + "\n1234 <peer>:\n1234: tlbi vae1, x1")
    for count in (1, 2, 3, 4):
        busy = sum(exercise(elf, count, console, "normal") for _ in range(1 if count == 1 else 3))
        require(count == 1 or busy > 0, "no work SGI during EL0 execution")


if __name__ == "__main__":
    remote["matrix"](__doc__, "memory-check", CASES, MARKER, private, exercise, check_image,
                     lambda case: {"delay": 4, "races": 4, "stale": 1}.get(case, 2), maintenance,
                     console_controls=("delay", "missing"))
