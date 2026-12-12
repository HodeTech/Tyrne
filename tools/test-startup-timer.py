#!/usr/bin/env python3
"""Check C1 rejection, setup stop and the peer Timer HAL in disposable guests."""

import argparse
from importlib import import_module
import os
from pathlib import Path
import subprocess
import tempfile

from qemu_source import extract_archive, head_archive

preempt = import_module("test-preempt")
irq, guest, require = preempt.irq, preempt.guest, preempt.require
replace, words = preempt.replace, preempt.words
ROOT = Path(__file__).resolve().parents[1]
PROFILES = ("normal", "irq-check", "preempt", "remote-ipc", "memory-check")


def build(tree, profile, release):
    flags = ["--release"] if release else []
    env = {**os.environ, "CARGO_TARGET_DIR": str(tree / "target")}
    if profile == "normal":
        subprocess.run(["bash", "tools/build-userland.sh", *flags], cwd=tree, env=env, check=True)
    features = ["--features", profile] if profile != "normal" else []
    subprocess.run(["cargo", "build", "--locked", "--target", "aarch64-unknown-none",
                    "-p", "tyrne-bsp-qemu-virt", *features, *flags], cwd=tree, env=env, check=True)
    return tree / "target/aarch64-unknown-none" / ("release" if release else "debug") / "tyrne-bsp-qemu-virt"


def inject_timer(src):
    replace(src / "gic.rs", "    fn set_bit_register(", """    pub(crate) fn test_timer_enabled(&self) -> bool {
        // SAFETY: The disposable control reads the banked register through
        // the admitted CPU's initialized GIC handle. Audit: UNSAFE-2026-0019.
        unsafe { self.read_distributor(GICD_ISENABLER_BASE) & (1 << 27) != 0 }
    }

    fn set_bit_register(""")
    replace(src / "run.rs", "    GIC.get(&here).enable(cpu::TIMER_IRQ);", """    if id == 1 {
        mode::test_timer(&here);
    }
    GIC.get(&here).enable(cpu::TIMER_IRQ);""")
    replace(src / "run.rs", "    arm(hz);", """    if id == 1 {
        mode::test_timer_arm(&here);
    } else {
        arm(hz);
    }""")
    with (src / "qualification.rs").open("a") as mode:
        mode.write("""

#[unsafe(no_mangle)]
static TYRNE_TIMER_PROOF: AtomicU32 = AtomicU32::new(0);

fn timer_readback() -> (u64, u64) {
    let (compare, control);
    // SAFETY: Read only this admitted EL1 CPU's timer registers. The
    // Timer trait does not expose readback. Audit: UNSAFE-2026-0021.
    unsafe {
        core::arch::asm!("isb", "mrs {}, cntv_cval_el0", "mrs {}, cntv_ctl_el0",
            out(reg) compare, out(reg) control, options(nostack));
    }
    (compare, control)
}

pub(super) fn test_timer(here: &Local) {
    use tyrne_hal::Timer;
    let timer = CPU.get(here);
    let gic = crate::GIC.get(here);
    require(!gic.test_timer_enabled());
    let deadline = timer.now_ns() + 1_000_000_000;
    let ticks = tyrne_hal::timer::ns_to_ticks(deadline, timer.frequency_hz());
    timer.arm_deadline(deadline);
    require(timer_readback() == (ticks, 1) && gic.test_timer_enabled());
    TYRNE_TIMER_PROOF.store(1, Relaxed);
    timer.cancel_deadline();
    let (compare, control) = timer_readback();
    require(compare == ticks && control & 3 == 2 && !gic.test_timer_enabled());
    TYRNE_TIMER_PROOF.store(2, Relaxed);
}

pub(super) fn test_timer_arm(here: &Local) {
    use tyrne_hal::Timer;
    let timer = CPU.get(here);
    require(TYRNE_TIMER_PROOF.load(Relaxed) == 2);
    timer.arm_deadline(timer.now_ns() + 5_000_000);
    TYRNE_TIMER_PROOF.store(3, Relaxed);
}
""")


def inspect_boot(request, symbols, args, _version):
    state = {"boot": words(request, symbols, "TYRNE_BOOT", 7)}
    if args.profile != "normal":
        state["setup"] = words(request, symbols, "TYRNE_SETUP")
        state["failed"] = words(request, symbols, "TYRNE_FAILED")
        state["causes"] = words(request, symbols, "TYRNE_CAUSE", 4)
    if args.profile in PROFILES[2:]:
        state["stopped"] = words(request, symbols, "TYRNE_STOPPED", 4)
        state["work"] = words(request, symbols, "TYRNE_OBS", 4 * preempt.WIDTH)
    if args.failure.startswith("foreign-"):
        require(words(request, symbols, "TEST_UPDATE") == [0], "foreign update reached hardware path")
    print("terminal startup state", state)
    symbols["startup_state"] = state


def verify_boot(log, trace, count, _console, symbols, cpus, case):
    state = symbols["startup_state"]
    lines = log.splitlines()
    records = [line for line in lines if line.startswith("tyrne: core ")]
    events = [line for line in trace.splitlines() if line.startswith("Taking exception")]
    require(not any(marker in log for marker in (guest.DISPATCH, guest.EXIT, guest.COMPLETE,
                                                guest.HELLO, irq.DONE, "panic", "tyrne: irq cpu="))
            and "Exception return" not in trace, "boot failure admitted work")
    if case in ("setup", "ready", "foreign-arm", "foreign-cancel"):
        require(lines.count(guest.FAILED) == 0 and len(records) == count
                and state["boot"] == [2, 0, 0, 3, 0, 0, 1],
                "masked setup did not follow C1 admission")
        for cpu, row in enumerate(records):
            guest.check_row(row, cpu, count, symbols, cpus[cpu], parked=False)
        require(state["setup"] == [0 if case == "ready" else 2] and state["causes"] == [0, 1, 0, 0]
                and state["stopped"] == [1, 1, 0, 0], "setup fault failed to stop both waiters")
        completed, calls = 2, 7
    else:
        require(lines.count(guest.FAILED) == 1 and not records,
                "startup failure diagnostic or membership was incorrect")
        require(state.get("setup", [0]) == [0] and state.get("causes", [0] * 4) == [0] * 4,
                "C1 failure released setup or masqueraded as a run fault")
        if case == "claim":
            require(state["boot"] == [2, 1, 0, 1, 0, 0, 2], "post-map rejection did not set sticky word")
            completed, calls = 2, 6
        elif count == 2:
            require(state["boot"] == [2, 0, 0, 0, 0, 0, 2], "permuted primary admitted a peer")
            completed, calls = 1, 0
        else:
            require(state["boot"] == [4, 0, 0, 3, 3, 0, 2], "permuted peer published membership")
            require(state["stopped"] == [0, 1, 1, 0], "ready peers did not observe C1 abort")
            completed, calls = 3, 10
    require(state.get("failed", [1]) == [1] and not any(state.get("work", ())),
            "failure missing or task progress observed")
    require(events == [guest.HVC] * calls and trace.count("...handled as PSCI call") == calls,
            "unexpected firmware or exception trace")
    for cpu in range(completed):
        guest.check_park(cpus[cpu], symbols["tyrne_reject_wait"])


def inspect_timer(request, symbols, args, version):
    irq.check_failure(request, symbols, args, version)
    require(words(request, symbols, "TYRNE_TIMER_PROOF") == [3], "peer Timer HAL proof did not finish")


def exercise(archive, args, case, profile, count):
    print(f"Case {case} profile {profile} CPUs {count}", flush=True)
    with tempfile.TemporaryDirectory(prefix="tyrne-startup-timer-") as work:
        tree = Path(work)
        extract_archive(archive, tree)
        src = tree / "bsp-qemu-virt/src"
        if case == "claim":
            replace(src / "secondary.s", "    ldar w5, [x4]", "    ldar w5, [x4]\n    mov w5, wzr")
        elif case == "permutation":
            replace(src / "startup.rs", "            protocol::pinned_target(id, target)", """            let count = TYRNE_BOOT.count.load(Ordering::Relaxed);
            let target = if id >= count - 2 && target == 1 << id {
                1 << (id ^ 1)
            } else {
                target
            };
            protocol::pinned_target(id, target)""")
        elif case in ("setup", "ready", "foreign-arm", "foreign-cancel"):
            if case.startswith("foreign-"):
                # The initialized immutable primary handle is published
                # before release. This private accessor never reads any
                # mutable bank or manufactures another CPU context.
                with (src / "primary.rs").open("a") as file:
                    file.write("""
impl PerCore<crate::cpu::QemuVirtCpu> {
    pub(crate) fn test_primary_timer(&'static self) -> &'static crate::cpu::QemuVirtCpu {
        self.0[0].get().unwrap_or_else(|| crate::run::fail())
    }
}
""")
                call = "arm_deadline(u64::MAX)" if case == "foreign-arm" else "cancel_deadline()"
                replace(src / "run.rs", "    protect(id);", """
    if id == 1 {
        use tyrne_hal::Timer;
        CPU.test_primary_timer().""" + call + """;
    }
    protect(id);""")
                # Any entry to the requested update closure on this CPU
                # poisons the witness even if the CPU subsequently stops.
                replace(src / "cpu.rs", "        self.with_timer_gic(|gic| {" + (
                    "\n            // SAFETY: The validated owner" if case == "foreign-arm"
                    else "\n            // SAFETY: The validated EL1 owner"),
                    """        self.with_timer_gic(|gic| {
            crate::run::TEST_UPDATE.store(1, core::sync::atomic::Ordering::Release);
            // SAFETY: The validated EL1 owner""")
                with (src / "run.rs").open("a") as file:
                    file.write("""
#[unsafe(no_mangle)]
pub(crate) static TEST_UPDATE: AtomicU32 = AtomicU32::new(0);
""")
            elif case == "ready":
                # CPU 1 initiates a failure after Ready. Keep the primary
                # before release until this publication is visible.
                ready = '"mov w1, #3", "stlr w1, [x0]",'
                replace(src / "run.rs", ready, ready + ' "mov w4, #1", "b tyrne_run_failure",')
                anchor = "fn release(count: u32) -> ! {"
                replace(src / "run.rs", anchor, anchor + """
    let mut within = budget(CPU.get(&crate::primary::require_primary()).frequency_hz());
    while TYRNE_FAILED.load(Acquire) == 0 { require(within()); }
""")
            else:
                replace(src / "run.rs", "    protect(id);", "    require(id != 1);\n    protect(id);")
        else:
            inject_timer(src)
        elf = build(tree, profile, args.release)
        options = argparse.Namespace(elf=elf, smp=count, el2=False, unimp=True, timeout=args.timeout,
                                     debug_console=False, failure=case, profile=profile, privilege=None)
        if case == "timer":
            options.failure = None
            guest.run(options, irq.verify, (irq.DONE,), extra_trace=irq.GIC_EVENTS, inspect=inspect_timer)
        else:
            observed = None
            if case in ("setup", "ready", "foreign-arm", "foreign-cancel"):
                def observed(request, symbols, args):
                    return (words(request, symbols, "TYRNE_STOPPED", args.smp) == [1, 1]
                            and preempt.terminal_cpus(request, symbols, args.smp))
            guest.run(options, verify_boot, inspect=inspect_boot, observed=observed)
    print(f"PASS {case} {profile} {count} CPU(s)", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--timeout", type=int, default=15)
    args = parser.parse_args()
    require(1 <= args.timeout <= 120, "timeout must be in 1..120 seconds")
    archive = head_archive(ROOT)
    for profile in PROFILES:
        exercise(archive, args, "claim", profile, 2)
    for count in (2, 4):
        exercise(archive, args, "permutation", "remote-ipc", count)
    exercise(archive, args, "ready", "preempt", 2)
    exercise(archive, args, "setup", "preempt", 2)
    for case in ("foreign-arm", "foreign-cancel"):
        exercise(archive, args, case, "preempt", 2)
    exercise(archive, args, "timer", "irq-check", 2)


if __name__ == "__main__":
    main()
