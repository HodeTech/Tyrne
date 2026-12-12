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

from qemu_source import extract_archive, head_archive

ROOT = Path(__file__).resolve().parents[1]


def module(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / f"tools/{name}.py")
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


irq = module("check-irq")
guest, require = irq.guest, irq.require
replace = module("test-core-bindings").replace
WIDTH = 16
TRAP_CASES = ("fault", "panic", "no-window", "no-table")
FAILURES = (*TRAP_CASES, "spurious", "wrong-window", "cutoff", "readback")
CASES = (*FAILURES, "sleep", "no-timer", "missing")


def words(request, symbols, label, count=1):
    address = symbols[label] - guest.OFFSET
    require(0 <= address < 2**32 and address % 4 == 0, "unreserved observation word")
    data = request("human-monitor-command", **{"command-line": f"xp /{count}wx {address:#x}"})
    values = [int(w, 16) for w in re.findall(r"0x[0-9a-f]+", data)]
    require(len(values) == count, f"invalid observation {label}: {data}")
    return values


def snapshot(request, symbols):
    return {name: words(request, symbols, "TYRNE_" + name, count) for name, count in
            (("SETUP", 1), ("FAILED", 1), ("STOP", 1), ("STOPPED", 4), ("CAUSE", 4), ("OBS", 4 * WIDTH))}


def terminal_cpus(request, symbols, count, sleepers=()):
    request("stop")
    try:
        registers = request("human-monitor-command", **{"command-line": "info registers -a"})
        cpus = guest.stopped_cpus(registers, count)
        park, sleep = symbols["tyrne_reject_wait"], symbols["tyrne_idle_delivery"] - 4
        return all(cpu["PSTATE"] & 0x3CF == 0x3C5 and
                   cpu["PC"] in ((sleep,) if i in sleepers else (park, park + 4))
                   for i, cpu in cpus.items())
    finally:
        request("cont")


def ready(request, symbols, args):
    if args.failure == "sleep":
        witness_sleep(request, symbols, args)
    if args.failure == "no-timer":
        observed = words(request, symbols, "TYRNE_STOP") == [1]
    else:
        stopped = words(request, symbols, "TYRNE_STOPPED", args.smp)
        observed = stopped == ([1, 0] if args.failure == "missing" else [1] * args.smp)
    sleepers = range(args.smp) if args.failure == "no-timer" else ()
    if not observed or not terminal_cpus(request, symbols, args.smp, sleepers):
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
    if args.failure == "sleep":
        check_sleep(args.samples, final)
    if args.failure in TRAP_CASES:
        symbols["irq_returns"] = words(request, symbols, "TYRNE_IRQ_RETURNS", 4)
        print("IRQ restore counts", symbols["irq_returns"])
    if args.failure == "readback":
        symbols["readback"] = words(request, symbols, "TYRNE_READBACK")
        print("readback witness", symbols["readback"])
    if args.failure in ("panic", "spurious"):
        symbols["probe"] = words(request, symbols, "TYRNE_PROBE")
        print("fault probe", symbols["probe"])


def verify(log, trace, count, console, symbols, cpus, case):
    del console
    state = symbols["terminal"]
    require(state["SETUP"] == [count] and state["FAILED"] == [int(case in FAILURES)]
            and state["STOP"] == [int(case not in FAILURES)], "wrong terminal decision")
    cause = {"panic": 3, "fault": 2, "no-table": 2, "no-window": 2,
             "spurious": 1, "wrong-window": 1, "readback": 1}.get(case, 0)
    causes = [0, 1, 0, 0] if case == "cutoff" else [cause, 0, 0, 0]
    require(state["CAUSE"] == causes, "incorrect failure owner or cause")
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
    if case == "cutoff":
        require(not events[calls:] and not any(state["OBS"]) and "Exception return" not in trace,
                "user entry after cutoff failure")
        return
    if case == "readback":
        require(symbols["readback"] == [2] and not events and not any(state["OBS"])
                and "Exception return" not in trace, "failed TTBR0 check allowed first entry")
        return
    if case == "wrong-window":
        require(not events and not any(state["OBS"]) and "Exception return" not in trace,
                "malformed window reached user execution")
        return
    if case == "spurious":
        require(events == [irq.IRQ + "0"] and not any(state["OBS"])
                and symbols["probe"] == [1] and trace.count("Exception return from AArch64 EL1 to AArch64 EL0 PC ") == 1,
                "spurious return failed to validate")
        return
    if case in FAILURES:
        panic = case == "panic"
        missing = case.startswith("no-")
        brk = "Taking exception 7 [Breakpoint] on CPU 0"
        traps = [e for e in events[calls:] if e not in [irq.IRQ + str(i) for i in range(count)]]
        require(traps == ([guest.SVC, brk] if missing else [guest.SVC] if panic else [brk]),
                "missing fault witness or unexpected event")
        for event in traps:
            tail = trace.split(event + "\n", 1)[1].split("...to EL1 PC ", 1)[0].splitlines()
            esr, pc = (("0x15/0x56000000", 8) if event == guest.SVC
                       else ("0x3c/0xf2000000", 20 if missing else 0))
            require("...from EL0 to EL1" in tail and f"...with ESR {esr}" in tail and
                    f"...with ELR {0x800000 + pc:#x}" in tail, "wrong private trap")
        # QEMU omits CPU ID on ERET. Count every authorized return using
        # independently captured per-CPU IRQ completions, first entries
        # and the sole successful SVC resume in the fallback fixtures.
        completions = symbols["irq_returns"]
        require(completions[0] == events.count(irq.IRQ + "0") and not any(completions[count:])
                and all(0 <= events.count(irq.IRQ + str(i)) - completions[i] <= 1
                        for i in range(1, count)), "wrong IRQ completion set")
        require(trace.count("Exception return from AArch64 EL1 to AArch64 EL0 PC ") ==
                count + sum(completions) + int(missing), "unexpected user return on fault")
        prior = events[:events.index(traps[0])]
        require(rows[0][12] >= 2 and not any(row[6] for row in rows)
                and all(rows[i][1] > 0 and irq.IRQ + str(i) in prior for i in range(1, count))
                and (count == 1 or any(row[9] for row in rows[:count])),
                "fault outside concurrent work")
        if panic:
            require(symbols["probe"] == [2], "panic handler not reached")
        if missing:
            require(rows[0][5] == 1 and rows[0][4] == 0, "missing NoCurrentTask resume")
        return
    totals = Counter()
    observations = irq.bank_events(trace, count)
    for i, row in enumerate(rows[:count]):
        ticks, a, b, rotations, yields, resumes, exits, idle, wakes, overlap, done_a, done_b, turns, adv_a, adv_b, expected_exit = row
        extra = int(case == "sleep" and i == 0)
        require(expected_exit == exits, "incorrect fixture exit values")
        require(0 < a <= 2**26 and adv_a >= 2 and done_a == idle == 1, f"no forward progress on CPU {i}")
        if i == 0:
            require(0 < b <= 2**26 and adv_b >= 2 and turns >= 4 and rotations >= turns - 1 and
                    (yields, resumes, exits, done_b) == ((3, 0, 3, 1) if extra else (1, 1, 3, 1)), "incomplete A/B rotation, SVC or exit")
        else:
            require((b, rotations, yields, resumes, exits, done_b, turns, adv_b) == (0, 0, 0, 0, 1, 0, 0, 0),
                    "wrong peer task ownership")
        if count > 1:
            require(overlap > 0, f"no overlap with CPU {i}")
        require((wakes == 0 if case == "no-timer" else wakes > 0) and ticks > wakes, "missing idle wake")
        totals[irq.IRQ + str(i)] = ticks
        totals[guest.SVC[:-1] + str(i)] = 5 + extra if i == 0 else 1
        cycle = [("level", 1), ("read", 12, 27), ("level", 0), ("write", 16, 27)]
        expected_ops = [("read", 12, 1023)] + cycle * ticks
        require(observations[i] in (expected_ops, expected_ops + [("level", 1), ("level", 0)]),
                f"wrong timer sequence on CPU {i}")
    require(Counter(events[calls:]) == totals, "extra, missing or misattributed exception")
    wake = sum(row[8] for row in rows)
    ticks = sum(row[0] for row in rows)
    vectors = symbols["tyrne_run_vectors"]
    svcs = count + 4 + int(case == "sleep")
    for offset, expected_n in [(0x280, wake), (0x480, ticks - wake), (0x400, svcs)]:
        require(trace.count(f"...to EL1 PC {vectors+offset:#x} PSTATE 0x3c5") == expected_n,
                f"incorrect vector count at {offset:#x}")
    require(trace.count("...from EL1 to EL1") == wake and
            trace.count("...from EL0 to EL1") == ticks - wake + svcs, "wrong EL origin")
    require(trace.count("Exception return from AArch64 EL1 to AArch64 EL0 PC ") == ticks - wake + svcs,
            "wrong number of user returns")


def sleep_fixture(mode):
    # Only this fixture suspends an explicit yield. Drive three real
    # returns to EL0, then request stop while CPU 1 sleeps. A longer
    # compare makes the two during-sleep snapshots externally observable.
    import struct
    ops = [0xd2800aa0, 0xd2800068, 0xd4000001, 0xb4000040, 0xd4200000] * 3
    ops += [0xd2800540, 0xd2800088, 0xd4000001, 0xd4200000]  # exit(42)
    binary = struct.pack(f"<{len(ops)}I", *ops)
    source = mode.read_text()
    start = source.index("pub(crate) const MIXED: &[u8] = &[")
    replace(mode, source[start:source.index("];", start)+2],
            f"pub(crate) const MIXED: &[u8] = &{list(binary)};")
    replace(mode, "require(state.ready.finish(i, transition));\n            increment(&here, YIELDS);",
            "let _ = transition; require(state.ready.finish(i, Transition::Block));\n            increment(&here, YIELDS);")
    hook = "        require(state.active.is_none());"
    replace(mode, hook, hook + """
        let stage = TYRNE_PROBE.load(Acquire);
        if here.id() == 0 && matches!(stage, 0 | 2 | 5) {
            require(state.ready.wake(2) && !state.ready.wake(2));
            TYRNE_PROBE.store(stage + 1, Release);
        }
""")
    hook = '    #[cfg(not(feature = "remote-ipc"))]\n    terminal_idle(&here);'
    replace(mode, hook, """
    let hz = CPU.get(&here).frequency_hz();
    let stage = TYRNE_PROBE.load(Acquire);
    if here.id() == 0 && stage != 6 {
        match stage {
            1 => TYRNE_PROBE.store(2, Release),
            3 => {
                arm(hz * 100);
                TYRNE_PROBE.store(4, Release);
            }
            _ => fail(),
        }
        return core::ptr::null_mut();
    }
    if here.id() == 1 && stage == 4 {
        arm(hz * 200);
        let start = super::count();
        while super::count().wrapping_sub(start) < hz / 6 { core::hint::spin_loop() }
        TYRNE_PROBE.store(5, Release);
    }
""" + hook)


def witness_sleep(request, symbols, args):
    phase = words(request, symbols, "TYRNE_PROBE")[0]
    if phase not in (4, 5, 6) or phase in args.samples:
        return
    request("stop")
    try:
        if words(request, symbols, "TYRNE_PROBE")[0] != phase:
            return
        registers = request("human-monitor-command", **{"command-line": "info registers -a"})
        cpus = guest.stopped_cpus(registers, 2)
        targets = {4: [0], 5: [0, 1], 6: [1]}[phase]
        if all(cpus[i]["PC"] == symbols["tyrne_idle_delivery"] - 4 and
               cpus[i]["PSTATE"] & 0x3cf == 0x3c5 for i in targets):
            sample = snapshot(request, symbols)
            if sample["STOP"] == [int(phase == 6)]:
                args.samples[phase] = sample
                print("masked WFI", phase, cpus, sample)
    finally:
        request("cont")


def check_sleep(samples, final):
    require(list(samples) == [4, 5, 6], "missing ordered WFI samples")
    before, after, stopped = samples.values()
    require(before["OBS"][:WIDTH] == after["OBS"][:WIDTH] and before["OBS"][8] > 0
            and before["OBS"][4] == 3 and before["OBS"][6] == 2
            and final["OBS"][8] >= after["OBS"][8] + 2, "work wake absent or premature")
    require(after["OBS"][WIDTH:] == stopped["OBS"][WIDTH:] and
            final["OBS"][WIDTH+8] == stopped["OBS"][WIDTH+8] + 1
            and stopped["STOPPED"][1] == 0, "missing timer wake after stop")


def inject_readback(directory, armed):
    # The private image changes only the expected value after a real
    # register readback. The common rejection path must stop the run.
    mmu = directory / "mmu.rs"
    replace(mmu, "fn switch_failure() -> ! {", """// SAFETY: Only the private image exports these atomic readback probe words.
// A stopped observer needs a stable symbol. Audit: UNSAFE-2026-0044.
#[unsafe(no_mangle)]
pub(crate) static TYRNE_READBACK: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(""" + str(int(armed)) + """);

fn switch_failure() -> ! {""")
    replace(mmu, "    if !installed(next) {", """    let next = if crate::run::started()
        && crate::cpu::affinity() == 0
        && TYRNE_READBACK.load(Ordering::Acquire) == 1
        && installed(next)
    {
        TYRNE_READBACK.store(2, Ordering::Release);
        next ^ 1
    } else {
        next
    };
    if !installed(next) {""")


# Keep CPU 1 at a known nonterminal PC after CPU 0 can acknowledge.
# The guest clock delay is long enough to exercise the early-snapshot
# regression, and the observer still waits for the independent park PC.
MISSING_ACK_TAIL = """    cbz x2, 5f
    mrs x5, cntfrq_el0
    lsr x5, x5, #3
    isb
    mrs x6, cntvct_el0
6:  isb
    mrs x7, cntvct_el0
    sub x7, x7, x6
    cmp x7, x5
    b.lo 6b
    b tyrne_rejected
5:  stlr w1, [x3]"""


def private(tree, case):
    mode = tree / "bsp-qemu-virt/src/preempt.rs"
    vectors = tree / "bsp-qemu-virt/src/run_vectors.s"
    run = mode.with_name("run.rs")
    if case in TRAP_CASES:
        # Peers retain an active EL0 task even if CPU 0 is descheduled.
        # Count up to the ordinary bound before spinning in place.
        replace(mode, "        let (program, actor) = (PULSE, false);", """
        const LIVE_PEER: &[u8] = &[
            0x00, 0x04, 0x00, 0x91, // add x0,x0,#1
            0xe0, 0xff, 0xd7, 0x36, // tbz x0,#26,.-4
            0x00, 0x00, 0x00, 0x14, // b .
        ];
        let (program, actor) = (if cpu == 0 { PULSE } else { LIVE_PEER }, false);""")
        anchor = "    mode::interrupt(&here, frame, timer);"
        replace(run, anchor, anchor + """
    // SAFETY: Only the private image exports these atomic per-owner counters words.
    // A stopped observer needs a stable symbol. Audit: UNSAFE-2026-0042.
    #[unsafe(no_mangle)]
    static TYRNE_IRQ_RETURNS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
    let completed = &TYRNE_IRQ_RETURNS[here.id()];
    completed.store(completed.load(Relaxed).wrapping_add(1), Release);
""")
        # TCG may schedule one vCPU late. Do not trigger the control
        # before every peer has made measurable progress under preemption.
        skew = """
            if n > 1 {
                let start = super::count();
                let delay = CPU.get(here).frequency_hz() / 10;
                while super::count().wrapping_sub(start) < delay {
                    check_stop();
                    require(within());
                    core::hint::spin_loop();
                }
            }""" if case == "fault" else ""
        anchor = "        state.active = Some(local.identity(i));"
        replace(mode, anchor, """
        if i == 2 {
            let n = TYRNE_SETUP.load(Acquire) as usize;
            let mut within = super::budget(CPU.get(here).frequency_hz());
            while TYRNE_OBS[1..n].iter().any(|row| row[FIRST].load(Acquire) == 0) {
                check_stop();
                require(within());
            }""" + skew + """
        }
""" + anchor)
    if case in ("sleep", "panic", "spurious"):
        replace(mode, "const SLOTS: usize = 3;", """const SLOTS: usize = 3;
// SAFETY: Only the private image exports these atomic local probe words.
// A stopped observer needs a stable symbol. Audit: UNSAFE-2026-0044.
#[unsafe(no_mangle)]
pub(crate) static TYRNE_PROBE: AtomicU32 = AtomicU32::new(0);""")
    if case == "readback":
        inject_readback(mode.parent, armed=True)
    elif case == "cutoff":
        # CPU 1 fails after publishing readiness. CPU 0 may see the
        # sticky word before or after deciding, but never enters EL0.
        anchor = "    match SETUP.acquire(&TYRNE_FAILED, budget(hz)) {"
        replace(run, anchor, """
    if id == 1 { fail(); }
    let mut within = budget(hz);
    while TYRNE_FAILED.load(Acquire) == 0 { require(within()); }
""" + anchor)
    elif case == "wrong-window":
        replace(mode, "    require(\n        local.tables[index]", "    if index != 0 {\n    require(\n        local.tables[index]")
        replace(mode, "    let binding = Binding {", "    }\n    let binding = Binding {")
        replace(mode, "top.0.wrapping_sub(entry.0))),", "PAGE_SIZE)),")
    elif case == "sleep":
        sleep_fixture(mode)
        replace(mode, "if completed && code == expected {", "if completed && code == (if i == 2 { 42 } else { expected }) {")
    elif case == "spurious":
        # No acknowledgement. The damaged bank sentinel must still
        # stop the no-switch return before any ERET or timer change.
        replace(run, "    let timer = matches!(service(&here), Delivery::Tick);", "    let timer = false;")
        replace(run, "    mode::interrupt(&here, frame, timer);", """
    mode::TYRNE_PROBE.store(1, Release);
    frame.bank = 0;
    mode::interrupt(&here, frame, timer);""")
    elif case in ("no-table", "no-window"):
        if case == "no-table":
            anchor = "    require(\n        local.tables[index]"
            replace(mode, anchor, "    if index != 2 {\n" + anchor)
            replace(mode, "    let binding = Binding {", "    }\n    let binding = Binding {")
        else:
            replace(mode, "window: Some(UserAccessWindow::new(",
                    "window: if index == 2 { None } else { Some(UserAccessWindow::new(")
            replace(mode, "top.0.wrapping_sub(entry.0))),", "top.0.wrapping_sub(entry.0))) },")
        # CMP X0,NoCurrentTask / B.EQ over wrong BRK / expected BRK
        replace(mode, "0x00, 0x01, 0x00, 0xb5,",
                "0x1f, 0x10, 0x00, 0xf1, 0x40, 0x00, 0x00, 0x54,"
                "0x00, 0x00, 0x20, 0xd4, 0x00, 0x00, 0x20, 0xd4,")
    elif case == "fault":
        replace(mode, "0x68, 0x00, 0x80, 0xd2,", "0x00, 0x00, 0x20, 0xd4,")
    elif case == "panic":
        anchor = "    let effect = syscall(&here, local, i, frame);"
        replace(mode, anchor, """    if i == 2 {
        TYRNE_PROBE.store(1, Release);
        panic!("private panic during SVC");
    }
""" + anchor)
        replace(run, "mod mode;\nuse crate", "mod mode;\npub(crate) use mode::TYRNE_PROBE;\nuse crate")
        replace(mode.with_name("main.rs"), "    if run::started() {\n        run::panic_stop();", """
    if run::started() {
        run::TYRNE_PROBE.fetch_add(1, core::sync::atomic::Ordering::Release);
        run::panic_stop();""")
    elif case == "no-timer":
        replace(vectors, "    wfi", "    msr cntv_ctl_el0, xzr\n    isb\n    wfi")
    elif case == "missing":
        replace(vectors, "    stlr w1, [x3]", MISSING_ACK_TAIL)


def exercise(elf, n, console, case):
    args = argparse.Namespace(elf=elf, smp=n, debug_console=console, el2=False, unimp=True,
                              timeout=30, failure=case, samples={})
    def check(log, trace, count, enabled, symbols, cpus, failure):
        verify(log, trace, count, enabled, symbols, cpus, failure)
        if failure in TRAP_CASES:
            irq.reject(verify, log, trace + "Exception return from AArch64 EL1 to AArch64 EL0 PC 0x800000\n",
                       count, enabled, symbols, cpus, failure)
            corrupted = re.sub(r"(\.\.\.with ELR 0x[0-9a-f]+)\n", r"\g<1>0\n", trace)
            irq.reject(verify, log, corrupted, count, enabled, symbols, cpus, failure)
            print("Synthetic rejection: resumed fault and incorrect trap PC")
        if not failure:
            for field, value in (("STOPPED", [0, 0, 0, 0]), ("FAILED", [1]),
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
    parser.add_argument("--case", choices=("normal", *CASES))
    args = parser.parse_args()
    archive = head_archive(ROOT)
    dest = args.artifacts.resolve()
    dest.mkdir(parents=True, exist_ok=True)
    llvm = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], cwd=ROOT, text=True).strip()).parent / "bin"
    for case in (None, *CASES):
        if args.case and args.case != (case or "normal"):
            continue
        with tempfile.TemporaryDirectory(prefix="tyrne-preempt-") as tmp:
            tree = Path(tmp)
            extract_archive(archive, tree)
            private(tree, case)
            target = tree / "target"
            env = dict(os.environ, CARGO_TARGET_DIR=str(target))
            for profile in ("debug", "release"):
                flags = ["--release"] if profile == "release" else []
                subprocess.run(["tools/build-userland.sh", *flags], cwd=tree, env=env, check=True)
                for console in ((False, True) if case in (None, "fault", "panic", "missing") else (False,)):
                    features = ["--features", "preempt,debug-console" if console else "preempt"]
                    if not case:
                        subprocess.run(["cargo", "clippy", "--target", "aarch64-unknown-none", "-p",
                                        "tyrne-bsp-qemu-virt", *flags, *features, "--", "-D", "warnings"],
                                       cwd=tree, env=env, check=True)
                    subprocess.run(["cargo", "kernel-build", *flags, *features], cwd=tree, env=env, check=True)
                    label = (case + ("-on" if console else "")) if case else ("on" if console else "off")
                    elf = dest / f"{profile}-{label}.elf"
                    shutil.copyfile(target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt", elf)
                    if not case:
                        dis = subprocess.check_output([llvm / "llvm-objdump", "-d", "--no-show-raw-insn",
                                                       "--print-imm-hex", elf], text=True)
                        irq.check_frame(dis, preempt=True)
                    counts = (1,) if case in ("no-timer", "spurious", "wrong-window", "readback") else (2,)
                    if not case:
                        counts = (1, 2, 3, 4)
                    elif case in ("fault", "panic"):
                        counts = (1, 2, 4)
                    for n in counts:
                        exercise(elf, n, console, case)


if __name__ == "__main__":
    main()
