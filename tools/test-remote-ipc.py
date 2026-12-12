#!/usr/bin/env python3
"""T-083. Pair real EL0 IPC and terminal decisions with per-bank GIC evidence."""

import argparse
from collections import Counter
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import tempfile
import time

from qemu_source import extract_archive, head_archive

ROOT = Path(__file__).resolve().parents[1]
pre = runpy.run_path(str(ROOT / "tools/test-preempt.py"))
irq, guest, replace, require, words = (pre[k] for k in ("irq", "guest", "replace", "require", "words"))
CASES = ("normal", "sleep", "no-work", "panic", "fault", "no-stop", "late", "missing", "retry", "early", "setup", "readback")
DORMANT = ("sleep", "no-work", "panic", "fault", "no-stop", "readback")
FAULTS = ("panic", "fault", "no-stop", "late", "early", "setup", "readback")
MARKER = b"TYRNE_IPC_PROOF\0"


def private(tree):
    directory = tree / "bsp-qemu-virt/src"
    pre["inject_readback"](directory, armed=False)
    mode = directory / "remote.rs"
    vectors = directory / "run_vectors.s"
    run = directory / "run.rs"
    sched = directory / "preempt.rs"
    shutil.copyfile(tree / "tools/remote-proof.rs", directory / "proof.rs")
    replace(mode, "const CLIENT_SLOT:", 'include!("proof.rs");\nconst CLIENT_SLOT:')
    # Start the same disposable programs in an alternate register-only
    # path for early exit. The ordinary images have no such selector.
    programs = directory / "ipc_users.s"
    replace(sched, "        frame.x[8] = 4;", """        frame.x[8] = 4;
        if self.actor && remote::case() == 9 { frame.x[0] = 0x99; }""")
    replace(programs, "tyrne_ipc_server:", """tyrne_ipc_server:
    cmp x0, #0x99
    b.ne 7f
    mov x0, #0
    mov x8, #2
    svc #0
    cbnz x0, 99f
    cmp x1, #1
    b.ne 99f
    finish
7:""")
    replace(programs, "tyrne_ipc_client:", """tyrne_ipc_client:
    cmp x0, #0x99
    b.ne 7f
    mov x0, #0
    mov x5, #2
    mov x8, #1
    svc #0
    cmp x0, #0x201
    b.ne 99f
    finish
7:""")
    for anchor, hook in [
        ("        GIC.get(here).send(here, 0, Signal::Probe);", "        before_probe(here);"),
        ("    match preflight_pinned", "    before_check(here, args.number);"),
        ("        core::hint::spin_loop();", "        if on_busy(here) { break; }"),
        ("    mark(here.id(), 4);", """    if case() == 9 && r == 0 {
        require(owns_ticket(&table, CapHandle::from_raw(2, 0), owner));
        TYRNE_PROOF[0].store(1, Release);
    }"""),
        ("    let (effect, destination) = transaction", "    before_send(here);"),
        ("        let (effect, target) = dispatch_pinned", "        inside(here);"),
        ("    for slot in 0..SLOTS {", "    witness(here, tick);\n    if tick && TYRNE_REMOTE[here.id()][6].load(Relaxed) != 0 { contend(here); }"),
        ("            mark(here.id(), 3);", "            resume(here, tick);"),
    ]:
        replace(mode, anchor, hook + "\n" + anchor)
    replace(mode, "if target.cpu != here.id() {", "if target.cpu != here.id() && after_commit(here) {")
    replace(sched, "        remote::poll(&here, &mut state, false);",
            "        remote::disable(&here, &state);\n        remote::poll(&here, &mut state, false);")
    activation = "        mmu::activate_run(here, Some(&b.root));"
    replace(sched, activation, "        remote::before_activation(here, i);\n" + activation)
    replace(sched, "mod remote;", "pub(super) mod remote;")
    sample = "    require(matches!(service(&here), Delivery::Empty));"
    replace(run, sample, "    mode::remote::setup_signal(&here, false);\n" + sample
            + "\n    mode::remote::setup_signal(&here, true);")
    stop = "if TYRNE_FAILED.load(Acquire) != 0 || TYRNE_STOP.load(Acquire) != 0 {"
    replace(sched, stop, stop + "\n        remote::late_failure();")
    load = """    adrp x5, TYRNE_PRIVATE
    add x5, x5, :lo12:TYRNE_PRIVATE
    ldrb w5, [x5, #15]
"""
    replace(vectors, "    str w1, [x3, #0xf00]",
            load + "    cmp w5, #5\n    b.eq tyrne_run_stop\n    str w1, [x3, #0xf00]")
    replace(vectors, "    stlr w1, [x3]", load + """    cmp w5, #7
    b.ne 5f
""" + pre["MISSING_ACK_TAIL"])


def snapshot(req, symbols, case):
    state = pre["snapshot"](req, symbols)
    for label, size in (("REMOTE", 32), ("COMPLETE", 4), ("BUSY", 4)):
        state[label] = words(req, symbols, "TYRNE_" + label, size)
    if case == "readback":
        state["READBACK"] = words(req, symbols, "TYRNE_READBACK")
    if case != "normal":
        state["PROOF"] = words(req, symbols, "TYRNE_PROOF", 6)
    return state


def sleeping(cpu, symbols):
    wfi = symbols["tyrne_run_idle"] + 20
    delivery = symbols["tyrne_idle_delivery"]
    return cpu["PC"] in (wfi, delivery - 4, delivery) and cpu["PSTATE"] & 0x3cf == 0x3c5


def observed(req, symbols, args):
    case = args.failure
    if case in DORMANT and not hasattr(args, "asleep"):
        if words(req, symbols, "TYRNE_PROOF")[0]:
            req("stop")
            try:
                regs = req("human-monitor-command", **{"command-line": "info registers -a"})
                peer = guest.stopped_cpus(regs, args.smp)[1]
                before = snapshot(req, symbols, case)
                if sleeping(peer, symbols) and before["PROOF"] == [1, 0, 0, 0, 0, 0]:
                    args.asleep = before
                    print("pre-commit WFI", peer, before)
            finally:
                req("cont")
        return False
    if case == "no-work":
        if words(req, symbols, "TYRNE_PROOF", 6)[5] != 4:
            return False
        args.final = snapshot(req, symbols, case)
        return True
    expected = [1] * args.smp
    if case in ("no-stop", "missing"):
        expected[1] = 0
    if words(req, symbols, "TYRNE_STOPPED", args.smp) != expected:
        return False
    if case == "no-stop":
        cpus = guest.sample_cpus(req, args.smp)
        if not sleeping(cpus[1], symbols) or any(
                not guest.is_parked(cpu, symbols["tyrne_reject_wait"]) for i, cpu in cpus.items() if i != 1):
            return False
    elif not pre["terminal_cpus"](req, symbols, args.smp):
        return False
    args.final = snapshot(req, symbols, case)
    time.sleep(.075)
    return True


def inspect(req, symbols, args, _version):
    state = snapshot(req, symbols, args.failure)
    print("terminal snapshot", state)
    require(state == args.final, "unstable terminal publication")
    symbols["final"] = state
    symbols["asleep"] = getattr(args, "asleep", None)


def lifecycle(trace, n, setup):
    # SOURCE bits are part of the acknowledgement even for identical IDs.
    writes = Counter(int(val, 16) for val in re.findall(
        r"^gic_dist_write dist write at 0x0*f00 size 4: (0x[0-9a-f]+)$", trace, re.M))
    pairs = []
    for i, events in enumerate(irq.bank_events(trace, n)):
        sequence = [event for event in events if event[0] != "level"]
        if not (setup and i == 1):
            require(sequence and sequence.pop(0) == ("read", 12, 1023), "no empty IAR sample")
        require(len(sequence) % 2 == 0, "unpaired acknowledgement")
        bank = Counter()
        for read, eoi in zip(sequence[::2], sequence[1::2]):
            raw = read[2]
            line, source = raw & 1023, raw >> 10
            require(read[:2] == ("read", 12) and eoi == ("write", 16, raw), "wrong EOIR token")
            require(raw == 27 or (line in (1, 2, 3) and source < n and source != i),
                    "invalid line or source")
            bank[raw] += 1
        pairs.append(bank)
    return writes, pairs


def busy_deliveries(trace, n, vectors):
    """Pair each IRQ entry with the next acknowledged interrupt on its vCPU."""
    busy = [0] * 4
    pending = {}
    entry_cpu = None
    origin = None
    for line in trace.splitlines():
        if line.startswith("Taking exception"):
            require(entry_cpu is None, "overlapping IRQ entry fields")
            cpu = int(line.rsplit(" ", 1)[1])
            require(0 <= cpu < n and cpu not in pending, "exception before IRQ acknowledgement")
            if line.startswith(irq.IRQ):
                entry_cpu, origin = cpu, None
        elif entry_cpu is not None and line.startswith("...from EL"):
            match = re.fullmatch(r"\.\.\.from EL([01]) to EL1", line)
            require(match and origin is None, "invalid IRQ origin")
            origin = int(match[1])
        elif entry_cpu is not None and line.startswith("...to EL"):
            match = re.fullmatch(r"\.\.\.to EL1 PC (0x[0-9a-f]+) PSTATE (0x[0-9a-f]+)", line)
            require(match and origin is not None, "missing IRQ origin or vector")
            vector, status = (int(word, 0) for word in match.groups())
            require(vector == vectors + (0x280 if origin else 0x480) and status & 0x3CF == 0x3C5,
                    "IRQ vector or handler mask disagrees with entry")
            pending[entry_cpu] = origin
            entry_cpu = None
        elif line.startswith("gic_cpu_read "):
            match = irq.GIC_INTERFACE.fullmatch(line)
            require(match, "invalid GIC read")
            _, cpu, address, value = match.groups()
            cpu, address, raw = int(cpu), int(address, 0), int(value, 0)
            if address == 12 and raw != 1023:
                require(cpu in pending, f"CPU {cpu} acknowledged an interrupt without an IRQ entry")
                if pending.pop(cpu) == 0 and raw & 1023 == 1:
                    busy[cpu] += 1
    require(entry_cpu is None and not pending, "IRQ without acknowledgement")
    return busy


def check_busy(trace, n, symbols):
    busy = busy_deliveries(trace, n, symbols["tyrne_run_vectors"])
    require(symbols["final"]["BUSY"] == busy,
            f"EL0 work delivery counts {symbols['final']['BUSY']} disagree with IRQ and IAR trace {busy}")
    return sum(busy)


def busy_controls(trace, n, symbols):
    final = symbols["final"]
    for index in (0, 3):
        spoofed = final["BUSY"].copy()
        spoofed[index] += 1
        irq.reject(check_busy, trace, n, dict(symbols, final={**final, "BUSY": spoofed}))
    if any(final["BUSY"]):
        # Keep a valid EL1 vector for the changed origin. A witness must still
        # fail if a real EL0 delivery is reassigned to an idle IRQ.
        vectors = symbols["tyrne_run_vectors"]
        changed = trace.replace("...from EL0 to EL1", "...from EL1 to EL1").replace(
            f"...to EL1 PC {vectors + 0x480:#x}", f"...to EL1 PC {vectors + 0x280:#x}")
        require(busy_deliveries(changed, n, vectors) == [0] * 4, "invalid idle-only control")
        irq.reject(check_busy, changed, n, symbols)
    print("Synthetic rejection: fabricated per-CPU work counts and idle-only delivery")


def success(state, n):
    return (state["STOPPED"] == state["COMPLETE"] == [int(i < n) for i in range(4)]
            and state["STOP"] == [1] and state["FAILED"] == [0] and not any(state["CAUSE"]))


def first_wake(raws, ticks):
    # The sole probe and all pre-sleep timer interrupts are complete.
    prefix = raws[:ticks + 1]
    require(prefix.count(27) == ticks and prefix.count(3) == 1 and raws[ticks + 1:ticks + 2] == [1],
            "first wake was not CPU 0 work")


def verify(log, trace, n, console, symbols, cpus, case):
    state, before = symbols["final"], symbols["asleep"]
    mask = [int(i < n) for i in range(4)]
    expected = mask.copy()
    if case in ("missing", "no-stop"):
        expected[1] = 0
    if case == "no-work":
        expected = [0] * 4
    require(state["SETUP"] == [n] and state["STOPPED"] == expected, "wrong acknowledgement set")
    normal = case in ("normal", "sleep", "retry")
    require(success(state, n) == normal, "unexpected normal verdict")
    require(state["FAILED"] == [int(case in FAULTS)]
            and state["STOP"] == [int(normal or case in ("missing", "late"))], "wrong outcome")
    cause = {"panic": 3, "no-stop": 3, "fault": 2, "early": 1, "readback": 1}.get(case, 0)
    require(state["CAUSE"] == [cause, int(case in ("late", "setup")), 0, 0], "wrong initiating CPU")
    records = [line for line in log.splitlines() if line.startswith("tyrne: core ")]
    require(len(records) == n and all(x not in log for x in
            (guest.HELLO, guest.DISPATCH, guest.UNSUPPORTED, guest.FAILED, "panic", "fault")),
            "unexpected UART or incomplete admission")
    banks = set()
    for cpu, record in enumerate(records):
        banks.add(guest.check_row(record, cpu, n, symbols, cpus[cpu], parked=False))
        if cpu == 1 and case in ("no-work", "no-stop"):
            require(sleeping(cpus[cpu], symbols), "withheld signal did not strand receiver")
        elif case != "no-work":
            guest.check_park(cpus[cpu], symbols["tyrne_reject_wait"])
    require(len(banks) == n, "bank alias")
    events = [e for e in trace.splitlines() if e.startswith("Taking exception")]
    hvc = 0 if n == 1 else 3 * n + 1
    require(events[:hvc] == [guest.HVC] * hvc and trace.count("...handled as PSCI call") == hvc,
            "unexpected firmware entry")
    fault = "Taking exception 7 [Breakpoint] on CPU 0"
    require(events.count(fault) == int(case == "fault") and not any(
        word in trace for word in ("Abort", "Undefined", "fault", "unimplemented")), "unexpected trap")
    require(all(e == fault or any(e in (irq.IRQ + str(i), guest.SVC[:-1] + str(i)) for i in range(n))
                for e in events[hvc:]), "unexpected event")
    writes, pairs = lifecycle(trace, n, case == "setup")
    if case == "setup":
        require(not events[hvc:] and not any(state["OBS"] + state["COMPLETE"])
                and not any(state["BUSY"])
                and state["PROOF"] == [1, 0, 0, 0, 0, 0] and pairs == [{}, {1: 1}]
                and writes == {0x20001: 1, 0x10002: 1}, "unexpected startup delivery")
        return 0
    busy = check_busy(trace, n, symbols)
    rows = [state["REMOTE"][i*8:i*8+8] for i in range(n)]
    stats = [state["OBS"][i*16:i*16+16] for i in range(n)]
    for i in range(n):
        require(sum(pairs[i].values()) == events.count(irq.IRQ + str(i)), "wrong IRQ count")
        for source in range(n):
            # The readback control deliberately sends this one probe
            # after CPU 0 has masked IRQs for the fatal root transition.
            pending = case == "readback" and (source, i) == (1, 0)
            delivered = i != source and (i == 0 or source == 0) and not pending
            require(pairs[i][3 | (source << 10)] == int(delivered),
                    "missing, premature or duplicated transport probe")
        require(all((raw & 1023) != 1 or {i, raw >> 10} == {0, 1} for raw in pairs[i]),
                "work outside the actor pair")
        require(rows[i][5:] == [sum(v for raw, v in pairs[i].items() if raw & 1023 == line)
                                for line in (1, 3, 2)], "incorrect signal observation")
    probes = Counter((1 << (16 + i)) | 3 for i in range(1, n))
    if n > 1:
        probes[0x10003] = n - 1
    expected_writes = probes.copy()
    if case in DORMANT:
        # Before masking the timer the receiver may already have
        # retried Pending. Exactly one deferral must still be live.
        pending = before["REMOTE"][8:16]
        require(pending == [0, 0, pending[3] + 1, pending[3], 0, 0, 1, 0],
                "receiver not waiting for first delivery")
        proof = state["PROOF"]
        require(proof == [1, 1, int(case in ("panic", "no-stop")), int(case == "panic" and n == 4),
                          int(case in ("sleep", "no-work", "fault")), 4 if case == "no-work" else int(case == "sleep")],
                "wrong injection or resume point")
        if case == "sleep":
            raws = [entry[2] for entry in irq.bank_events(trace, n)[1]
                    if entry[0] == "read" and entry[2] != 1023]
            ticks = before["OBS"][16]
            first_wake(raws, ticks)
            irq.reject(first_wake, raws[:ticks + 1] + [27] + raws[ticks + 1:], ticks)
        else:
            require(state["REMOTE"][8:15] == before["REMOTE"][8:15] and
                    stats[1][0] == before["OBS"][16], "receiver made unexpected progress")
        if case == "readback":
            require(before["READBACK"] == [1] and state["READBACK"] == [2] and not any(state["COMPLETE"])
                    and not any(rows[0][:5]) and guest.SVC not in events,
                    "missing root rejection or resumed client")
        if case in ("panic", "fault", "readback"):
            require(pairs[1][2] == 1, "stop was not an SGI wake")
    if case == "retry":
        require(state["PROOF"] == [1, 1, 1, 0, 0, 0], "missing healthy retry")
    if case == "early":
        require(state["PROOF"] == [1, 0, 0, 0, 0, 0] and not any(state["COMPLETE"])
                and [row[6] for row in stats] == [3, 1] and [row[15] for row in stats] == [2, 0]
                and all(row[:6] == [0, 0, 0, 0, 1, 0] for row in rows),
                "early retirement failed to preserve ownership")
    if normal or case in ("late", "missing"):
        require(state["COMPLETE"] == mask and rows[0][0] == 1, "missing completion or typed rejection")
        for i, (row, stat) in enumerate(zip(rows, stats)):
            actors = 2 if n == 1 else int(i <= 1)
            require(row[1] == actors * 2 and row[2] == row[3] and row[4] == actors,
                    "duplicate wake, wrong send or actor count")
            require(stat[6] == stat[15] == (3 if i == 0 else 1), "unexpected exit")
            require(stat[0] == pairs[i][27] and stat[4] + stat[5] + stat[6] ==
                    events.count(guest.SVC[:-1] + str(i)), "wrong user or timer totals")
        if n > 1:
            expected_writes.update({0x20001: 2, 0x10001: 2})
            require(1 <= pairs[1][1] <= 2 and 1 <= pairs[0][1025] <= 2, "missing directed work")
    if case == "no-work":
        require(rows[0][1] == 1 and stats[0][0] >= before["OBS"][0] + 4, "no progress on sender")
    if n > 1 and case not in ("no-stop", "no-work"):
        expected_writes[(((1 << n) - 2) << 16) | 2] += 1
        if case == "late":
            expected_writes[0x10002] += 1
    require(writes == expected_writes, f"wrong SGIR writes {writes} expected {expected_writes}")
    return busy


def exercise(elf, n, console, case):
    args = argparse.Namespace(elf=elf, smp=n, debug_console=console, el2=False, unimp=True,
                              timeout=20, failure=case)
    def check(log, trace, count, enabled, symbols, cpus, failure):
        args.busy = verify(log, trace, count, enabled, symbols, cpus, failure)
        if failure == "normal" and count > 1:
            busy_controls(trace, count, symbols)
            bad = re.sub(r"(gic_cpu_write cpu 0 iface write at 0x00000010 )0x00000403",
                         r"\g<1>0x00000003", trace, count=1)
            irq.reject(verify, log, bad, count, enabled, symbols, cpus, failure)
            for word in ("FAILED", "STOPPED", "REMOTE"):
                final = symbols["final"]
                changed = dict(symbols, final={**final, word: [1] if word == "FAILED" else [0]*len(final[word])})
                irq.reject(verify, log, trace, count, enabled, changed, cpus, failure)
            print("Synthetic rejection: truncated EOI, failure, missing report and missing work")
    guest.run(args, check, observed=observed, inspect=inspect, extra_trace=(*irq.GIC_EVENTS, "gic_dist_write"))
    print("PASS", elf.name, n, case, "busy deliveries", args.busy, flush=True)
    return args.busy


def matrix(description, feature, cases_all, marker, inject, trial, check_image, members,
           check_private=None, console_controls=()):
    """Build clean guests and single-byte-selected controls in separate exports."""
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--artifacts", type=Path, required=True)
    parser.add_argument("--case", choices=cases_all)
    args = parser.parse_args()
    archive = head_archive(ROOT)
    dest = args.artifacts.resolve()
    dest.mkdir(parents=True, exist_ok=True)
    llvm = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], cwd=ROOT, text=True).strip()).parent / "bin"
    for controls in (False, True):
        cases = [case for case in (cases_all[1:] if controls else cases_all[:1])
                 if not args.case or args.case == case]
        if not cases:
            continue
        with tempfile.TemporaryDirectory(prefix="tyrne-run-") as tmp:
            tree = Path(tmp)
            extract_archive(archive, tree)
            if controls:
                inject(tree)
            target = tree / "target"
            env = dict(os.environ, CARGO_TARGET_DIR=str(target))
            for profile in ("debug", "release"):
                flags = ["--release"] if profile == "release" else []
                subprocess.run(["tools/build-userland.sh", *flags], cwd=tree, env=env, check=True)
                for console in (False, True):
                    selected = [case for case in cases if not controls or not console or case in console_controls]
                    if not selected:
                        continue
                    features = ["--features", feature + (",debug-console" if console else "")]
                    if not controls:
                        subprocess.run(["cargo", "clippy", "--target", "aarch64-unknown-none", "-p",
                                        "tyrne-bsp-qemu-virt", *flags, *features, "--", "-D", "warnings"],
                                       cwd=tree, env=env, check=True)
                    subprocess.run(["cargo", "kernel-build", *flags, *features], cwd=tree, env=env, check=True)
                    built = target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt"
                    if controls and check_private:
                        # One linked image per profile. Only a read-only selector
                        # byte changes between private runs.
                        check_private(subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn",
                                                               "--print-imm-hex", built], text=True))
                    for case in selected:
                        label = case + ("-on" if console else "") if controls else ("on" if console else "off")
                        elf = dest / f"{profile}-{label}.elf"
                        if controls:
                            data = built.read_bytes()
                            require(data.count(marker) == 1, "private selector not unique")
                            elf.write_bytes(data.replace(marker, marker[:-1] + bytes([cases_all.index(case)])))
                            trial(elf, members(case), console, case)
                        else:
                            shutil.copyfile(built, elf)
                            dis = subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn",
                                                           "--print-imm-hex", elf], text=True)
                            check_image(dis, elf, console)


def check_remote_frame(dis):
    irq.check_frame(dis, preempt=True, remote=True)
    for tail in ("tyrne_run_failure", "tyrne_notify_stop", "tyrne_run_stop"):
        prefix, label, body = dis.partition(f"<{tail}>:")
        changed, count = re.subn(r"(ubfx\s+x3, x2, #32, #)8\b", r"\g<1>7", body, count=1)
        require(label and count == 1, f"missing affinity control in {tail}")
        irq.reject(lambda disassembly: irq.check_frame(disassembly, preempt=True, remote=True),
                   prefix + label + changed)
    print("Synthetic rejection: incomplete affinity in failure, notification and stop paths")


def check_image(dis, elf, console):
    check_remote_frame(dis)
    for count in (1, 2, 3, 4):
        busy = sum(exercise(elf, count, console, "normal") for _ in range(1 if count == 1 else 3))
        require(count == 1 or busy > 0, "no work SGI during EL0 execution")


if __name__ == "__main__":
    matrix(__doc__, "remote-ipc", CASES, MARKER, private, exercise, check_image,
           lambda case: 4 if case == "panic" else 2, console_controls=("panic", "missing"))
