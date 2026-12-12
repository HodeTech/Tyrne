#!/usr/bin/env python3
"""Synthetic parser controls only. Actual boot tests run check-smp.py."""
import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location("observer", Path(__file__).with_name("check-smp.py"))
observer = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(observer)


class WitnessTests(unittest.TestCase):
    def setUp(self):
        base = observer.OFFSET
        self.sym = {"__bss_start": base + 256, "__boot_pt_start": base + 4096, "__text_start": base, "__text_end": base + 256, "__boot_pt_l0_hh": base + 4096,
                    "__secondary_stacks": base + 8192, "__stack_top": base + 122880,
                    "tyrne_record_pc": base + 8, "tyrne_peer_park": base + 128, "tyrne_reject_wait": base + 144}
        self.cpus = {0: {"PSTATE": 0x3c5}, 1: {"PSTATE": 0x3c5, "PC": base + 132, "SP": base + 16384}}
        self.rows = []
        for index, lo, hi in [(0, 57344, 122880), (1, 8192, 24576)]:
            self.rows.append(f"tyrne: core {index} ready aff={index} target={index + 1} pc={base + 8} "
                             f"sp={base + lo + 16} stack={base + lo}..{base + hi} el=1 daif=0x3c0 "
                             "tcr=0x2b5103590 ttbr0=0 ttbr1=4096 mair=0xff00 sctlr=0x5101d"
                             f" bank={base + 256 + 512 * index} present=3 online=3")
        self.log = "\n".join(self.rows + [observer.DISPATCH, observer.EXIT, observer.COMPLETE])
        self.trace = (observer.HVC + "\n...from EL1 to EL2\n...with ESR 0x16/0x5a000000\n...handled as PSCI call\n") * 7
        self.trace += (observer.SVC + "\n...from EL0 to EL1\n") * 2

    def check(self, log=None, trace=None):
        observer.traces(self.log if log is None else log, self.trace if trace is None else trace,
                        2, False, self.sym, self.cpus)

    def test_independent_writer_inventory(self):
        def write(name, reg="x8"):
            return f"1000 <{name}>:\n1000: msr TTBR0_EL1, {reg}\n"
        base = (write("tyrne_secondary") + write("tyrne_secondary_high", "xzr")
                + write("13mmu_bootstrap13mmu_bootstrap") + write("kernel_main_high", "xzr")
                + write("3mmu10switch_low") * 2)
        observer.validate_writers(base, False)
        observer.validate_writers(base + write("kernel_main_high", "xzr"), True)
        for bad in [base + write("unexpected"), base + write("3mmu10switch_low"),
                    base.replace("xzr", "x9"), base + write("kernel_main_high", "xzr")]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                observer.validate_writers(bad, False)

    def test_switch_requires_empty_root_before_next(self):
        empty = observer.OFFSET + 4096
        seq = (f"adrp x9, {empty:#x} <__empty_l0>;and x9, x9, #0xffffffff;dsb ish;"
               "msr ttbr0_el1, x9;isb;tlbi vmalle1;dsb ish;isb;msr ttbr0_el1, x11;"
               "mrs x8, tcr_el1;and x8, x8, #0xffffffffffffff7f;msr tcr_el1, x8;isb")
        observer.validate_switch(seq.split(";"), empty)
        for bad in (seq.replace("el1, x9", "el1, x11"), seq.replace("x11", "x9"),
                    seq.replace(f"{empty:#x}", f"{empty + 4096:#x}"),
                    seq.replace("and x9, x9", "and x9, x8"), seq.replace("isb;tlbi", "tlbi"),
                    seq + ";msr ttbr0_el1, x8"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                observer.validate_switch(bad.split(";"), empty)

    def test_unmasked_primary_rejected(self):
        self.cpus[0]["PSTATE"] = 0x345
        with self.assertRaisesRegex(ValueError, "primary did not stop"):
            self.check()

    def test_complete_synthetic_trace(self):
        self.check()

    def test_missing_reordered_or_malformed_data(self):
        for log in [self.log.replace("sctlr=0x5101d", "sctlr=0x5121d"),
                    self.log.replace("online=3", "online=1"), self.log.replace("bank=", "bank=0"),
                    self.log.replace(f"pc={observer.OFFSET + 8}", f"pc={observer.OFFSET + 12}"),
                    self.log.replace(str(observer.OFFSET + 768), str(observer.OFFSET + 256)),
                    self.log.replace(self.rows[0], ""), self.log + "\n" + self.rows[1],
                    self.log.replace("target=2", "target=1"), self.log.replace("aff=1", "aff=256"),
                    self.log.replace(self.rows[1], self.rows[0]), self.log.replace("el=1", "el=2"),
                    self.log.replace("ttbr1=4096", "ttbr1=0"), self.log.replace("daif=0x3c0", "daif=0"),
                    self.log.replace(observer.EXIT, ""), self.log + "\n" + observer.FAILED,
                    self.log.replace("stack=", "stack=0.."), self.log.replace(observer.COMPLETE, observer.EXIT)]:
            with self.subTest(log=log), self.assertRaises(ValueError):
                self.check(log=log)

    def test_firmware_call_and_el0_origin(self):
        for bad in [self.trace.replace("PSCI", "other", 1), self.trace.replace("EL0", "EL1"),
                    self.trace + observer.SVC, self.trace.replace("CPU 0", "CPU 1", 1),
                    self.trace + "Taking exception 4 [Data Abort] on CPU 0"]:
            with self.subTest(trace=bad), self.assertRaises(ValueError):
                self.check(trace=bad)

    def test_standalone_fault_diagnostics(self):
        for fault in ("tyrne panic", "Translation fault", "Permission fault", "Data Abort",
                      "Prefetch Abort", "Undefined Instruction"):
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.check(trace=self.trace + fault + "\n")
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.check(log=self.log + "\n" + fault)

    def test_uart_cannot_substitute_for_park(self):
        for wrong in [{"PC": 0x40080000}, {"PSTATE": 5}, {"SP": observer.OFFSET + 100000}]:
            original = self.cpus[1].copy()
            self.cpus[1].update(wrong)
            with self.assertRaises(ValueError):
                self.check()
            self.cpus[1] = original

    def test_rejection_classes_and_power(self):
        pc = self.sym["tyrne_reject_wait"]
        cpus = {0: {"PC": pc, "PSTATE": 0x3c5}, 1: {"PC": pc - observer.OFFSET, "PSTATE": 0x3c5}}
        wrong = observer.UNSUPPORTED
        failed = observer.POWERED + "\n" + observer.FAILED
        firmware = self.trace.split(observer.SVC)[0]
        for log, events, mode in [(wrong, "", observer.UNSUPPORTED), (failed, firmware, observer.FAILED)]:
            observer.traces(log, events, 2, False, self.sym, cpus, mode)
            for mixed in [log + "\n" + observer.FAILED, log + "\n" + wrong, log + "\n" + observer.POWERED]:
                with self.assertRaises(ValueError):
                    observer.traces(mixed, events, 2, False, self.sym, cpus, mode)
        for marker in ("pmm initialized", "address-space-arena ready", "MMU address range", "perf-bench"):
            with self.assertRaises(ValueError):
                observer.traces("tyrne: " + marker + "\n" + wrong, "", 2, False, self.sym, cpus, wrong)
        with self.assertRaises(ValueError):
            observer.traces(observer.FAILED, firmware, 2, False, self.sym, cpus, observer.FAILED)

    def test_deadline_diagnostics_exclude_call_arguments(self):
        registers = ("CPU#0\n PC=40080000 X00=00010002 X01=0000cafe X08=00000001\n"
                     " SP=42001000 PSTATE=3c5 Q00=0000beef\nCPU#1\n PC=800000 X05=00102030 PSTATE=340\n")
        self.assertEqual(observer.stopped_cpus(registers, 2), {
            0: {"PC": 0x40080000, "SP": 0x42001000, "PSTATE": 0x3c5},
            1: {"PC": 0x800000, "PSTATE": 0x340},
        })

    def test_incomplete_cpu_set(self):
        with self.assertRaises(ValueError):
            observer.stopped_cpus("CPU#0\n PC=40080000\nPSTATE=3c5\n", 2)


if __name__ == "__main__":
    unittest.main()
