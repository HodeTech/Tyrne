#!/usr/bin/env python3
"""Fast synthetic harness metadata/report/failure controls, without a guest."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class HarnessTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="tyrne perf fixture ")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / "tools").mkdir()
        (self.root / "bin").mkdir()
        (self.root / "docs/analysis/reports").mkdir(parents=True)
        target = self.root / "fixture target"
        for profile in ("debug", "release"):
            elf = target / "aarch64-unknown-none" / profile / "tyrne-bsp-qemu-virt"
            elf.parent.mkdir(parents=True)
            elf.write_text(f"synthetic {profile} fixture, never executed")
        shutil.copy2(Path(__file__).with_name("perf-harness.sh"), self.root / "tools/perf-harness.sh")
        # Shorten only the deadline in the disposable harness. Keep the
        # real wait, status classification, termination and reap paths.
        deadline = Path(__file__).with_name("qemu_deadline.py").read_text()
        (self.root / "tools/qemu_deadline.py").write_text(
            deadline.replace("float(sys.argv[1])", "0.18"))
        scripts = {
            "tools/run-qemu.sh": '''#!/usr/bin/env bash
set -euo pipefail
profile=debug
if [[ "${1:-}" == --release ]]; then
    profile=release
    shift
fi
[[ "$1" == --smp && "$2" == 1 ]]
shift 2
input="$PERF_FIXTURE_TARGET/aarch64-unknown-none/$profile/tyrne-bsp-qemu-virt"
[[ "$#" -eq 1 && "$1" != "$input" && "$(cat "$1")" == "synthetic $profile fixture, never executed" ]]
count=0
[[ ! -f "$PERF_COUNTER" ]] || count=$(cat "$PERF_COUNTER")
count=$((count + 1))
echo "$count" > "$PERF_COUNTER"
case "$PERF_SAMPLES" in
 zero) exit 1 ;;
 half) [[ "$count" -gt 10 ]] || exit 1 ;;
 partial) [[ "$count" -ne 1 ]] || exit 1 ;;
 replace) printf 'replacement ELF' > "$input" ;;
esac
if [[ "$PERF_GREETING" == before_ready ]]; then echo 'hello from userspace'; fi
echo "tyrne: core 0 ready aff=0x0 target=0x0 pc=0xffffffff40081980 present=0x1 online=0x1"
case "$PERF_GREETING" in
 on) printf 'hello from userspace\r\n' ;;
 mixed) if [[ "$count" -eq 1 ]]; then echo 'hello from userspace'; fi ;;
 double) printf 'hello from userspace\nhello from userspace\n' ;;
esac
case "$PERF_SAMPLES" in
 missing_exit|exit_after_completion) ;;
 *) echo 'tyrne: userspace task exited' ;;
esac
if [[ "$PERF_SAMPLES" == duplicate_exit ]]; then echo 'tyrne: userspace task exited'; fi
if [[ "$PERF_GREETING" == after_exit ]]; then echo 'hello from userspace'; fi
echo "tyrne: all tasks complete"
if [[ "$PERF_SAMPLES" == exit_after_completion ]]; then echo 'tyrne: userspace task exited'; fi
if [[ "$PERF_GREETING" == after_completion ]]; then echo 'hello from userspace'; fi
case "$PERF_SAMPLES" in
 extra) echo "tyrne: core 1 ready aff=0x1 present=0x3 online=0x3" ;;
 duplicate) echo "tyrne: boot-to-end elapsed = 1000 ns" ;;
 panic) echo '!! tyrne panic !!' ;;
 zero_time) count=0 ;;
 malformed) echo "tyrne: boot-to-end elapsed = 997 ns extra"; exit 0 ;;
 shuffled) count=$(( (count * 7) % 20 + 1 )) ;;
esac
echo "tyrne: boot-to-end elapsed = $((count * 1000000)) ns"
if [[ "$PERF_SAMPLES" == failed ]]; then exit 1; fi
if [[ "$PERF_GREETING" == late ]]; then echo 'hello from userspace'; fi
if [[ "$PERF_SAMPLES" == early ]]; then exit 0; fi
exec /bin/sleep 10
''',
            "bin/qemu-system-aarch64": "#!/usr/bin/env bash\necho 'QEMU fixture version'\n",
            "bin/rustc": "#!/usr/bin/env bash\necho 'rustc fixture compiler'\n",
            "bin/rustup": "#!/usr/bin/env bash\necho \"nightly-fixture-aarch64-host (overridden by '$PERF_PRIVATE_PATH/rust-toolchain.toml')\"\n",
            "bin/uname": "#!/usr/bin/env bash\n[[ \"$*\" == -srm ]] || exit 64\necho 'Darwin 27.0.0 arm64'\n",
            "bin/git": '''#!/usr/bin/env bash
case "$*" in
 'rev-parse HEAD') echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ;;
 'rev-parse --abbrev-ref HEAD') echo development ;;
 'status --porcelain --untracked-files=no')
   case "$PERF_STATE" in dirty) echo ' M tools/perf-harness.sh' ;; error) exit 42 ;; esac ;;
 *) exit 44 ;;
esac
''',
        }
        for relative, source in scripts.items():
            path = self.root / relative
            path.write_text(source)
            path.chmod(0o755)
        self.env = dict(os.environ, PATH=str(self.root / "bin") + os.pathsep + os.environ["PATH"],
                        CARGO_TARGET_DIR=target.name, PERF_FIXTURE_TARGET=str(target),
                        PERF_COUNTER=str(self.root / "counter"), PERF_STATE="clean", PERF_SAMPLES="all",
                        PERF_GREETING="off",
                        PERF_PRIVATE_PATH=str(self.root / "private checkout"))

    def run_harness(self, iterations=3, *args):
        return subprocess.run(["/bin/bash", str(self.root / "tools/perf-harness.sh"),
                               f"--iterations={iterations}", "--report=fixture", *args], env=self.env,
                              text=True, capture_output=True, timeout=15)

    def report(self):
        reports = list((self.root / "docs/analysis/reports").glob("*-fixture.md"))
        self.assertEqual(len(reports), 1)
        return reports[0]

    def test_twenty_samples_metadata_and_band(self):
        self.env["QEMU_SMP"] = "2"
        self.env["PERF_SAMPLES"] = "shuffled"
        run = self.run_harness(20, "--require-all")
        self.assertEqual(run.returncode, 0, run.stderr)
        report = self.report().read_text()
        for text in ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "rustc fixture compiler", "nightly-fixture-aarch64-host",
                     "QEMU fixture version", "| Iterations valid | 20 |", "| Tracked worktree | clean |",
                     "| p50 | 10,000,000 | 10.000 |"):
            self.assertIn(text, report)
        self.assertEqual(len(report.split("```text\n")[1].split("```", 1)[0].splitlines()), 20)
        self.assertIn("| Host OS / release / machine | `Darwin 27.0.0 arm64` |", report)
        self.assertIn("| Active toolchain | `nightly-fixture-aarch64-host` |", report)
        self.assertNotIn(self.env["PERF_PRIVATE_PATH"], report)
        self.assertIn("| QEMU CPUs | 1 |", report)
        for metric, value in (("min", 1), ("p10", 2), ("p50", 10), ("p90", 18),
                              ("p99", 20), ("max", 20), ("mean", 10.5), ("stddev", 5.766281)):
            self.assertIn(f"| {metric} | {value * 1e6:,.0f} | {value:.3f} |", report)
        self.assertIn("cached `CNTFRQ_EL0` frequency", report)
        self.assertIn("does not enable `-icount`", report)
        self.assertNotIn("based on emulated instructions", report)
        self.assertNotIn("overridden by", report)

    def test_unavailable_metadata_does_not_discard_measurements(self):
        for command, field in (("rustc", "Rust compiler"), ("rustup", "Active toolchain"),
                               ("qemu-system-aarch64", "QEMU"), ("uname", "Host OS / release / machine")):
            path = self.root / "bin" / command
            original = path.read_text()
            for status in (1, 127):
                with self.subTest(command=command, status=status):
                    path.write_text(f"#!/usr/bin/env bash\necho 'private metadata canary'\nexit {status}\n")
                    run = self.run_harness()
                    self.assertEqual(run.returncode, 0, run.stderr)
                    report = self.report()
                    text = report.read_text()
                    self.assertIn(f"| {field} | `(unknown)` |", text)
                    self.assertNotIn("private metadata canary", text)
                    self.assertIn("| Iterations valid | 3 |", text)
                    report.unlink()
            path.write_text(original)

    def test_report_overwrite_refused_without_modification(self):
        self.assertEqual(self.run_harness().returncode, 0)
        report = self.report()
        before = report.read_bytes()
        run = self.run_harness()
        self.assertEqual(run.returncode, 1)
        self.assertIn("refusing to overwrite", run.stderr)
        self.assertEqual(report.read_bytes(), before)

    def test_dirty_and_unavailable_git_status_are_not_claimed_clean(self):
        for state, expected in (("dirty", "dirty"), ("error", "unknown")):
            self.env["PERF_STATE"] = state
            run = self.run_harness()
            self.assertEqual(run.returncode, 0, run.stderr)
            report = self.report()
            self.assertIn(f"| Tracked worktree | {expected} |", report.read_text())
            report.unlink()  # Private synthetic fixture only, never a repository report.

    def test_zero_samples_fail_without_report(self):
        self.env["PERF_SAMPLES"] = "zero"
        run = self.run_harness()
        self.assertEqual(run.returncode, 1)
        self.assertIn("zero valid samples", run.stderr)
        self.assertEqual(list((self.root / "docs/analysis/reports").iterdir()), [])

    def test_partial_samples_report_failed_count(self):
        self.env["PERF_SAMPLES"] = "partial"
        run = self.run_harness()
        self.assertEqual(run.returncode, 0, run.stderr)
        report = self.report().read_text()
        self.assertIn("| Iterations valid | 2 |", report)
        self.assertIn("| Iterations failed | 1 |", report)

    def test_incomplete_ci_series_is_rejected(self):
        self.env["PERF_SAMPLES"] = "half"
        result = self.run_harness(20, "--require-all")
        self.assertEqual(result.returncode, 1)
        self.assertIn("10/20 valid", result.stderr)
        self.assertFalse(list((self.root / "docs/analysis/reports").iterdir()))

    def test_delayed_wait_rejects_exited_child(self):
        # Simulate an observer descheduled until after both exit and timeout.
        import qemu_deadline
        from unittest.mock import patch
        with patch.object(qemu_deadline.subprocess, "Popen") as popen, \
                patch.object(qemu_deadline.os, "killpg") as killpg:
            child = popen.return_value
            child.wait.side_effect = subprocess.TimeoutExpired("fixture", 1)
            child.poll.return_value = 0
            with self.assertRaisesRegex(SystemExit, "premature QEMU exit"):
                qemu_deadline.observe(["fixture"], 1, None)
            killpg.assert_not_called()

    def test_zero_exit_racing_term_requires_qemu_acknowledgment(self):
        import qemu_deadline
        from unittest.mock import patch
        with tempfile.TemporaryFile() as trace, \
                patch.object(qemu_deadline.subprocess, "Popen") as popen, \
                patch.object(qemu_deadline.os, "killpg") as killpg:
            child = popen.return_value
            child.wait.side_effect = [subprocess.TimeoutExpired("fixture", 1), 0, 0]
            child.poll.return_value = None
            with self.assertRaisesRegex(SystemExit, "without acknowledging TERM"):
                qemu_deadline.observe(["fixture"], 1, trace)
            killpg.assert_called_once()

    def test_invalid_samples_never_count(self):
        for sample in ("extra", "duplicate", "panic", "malformed", "zero_time", "failed", "early",
                       "missing_exit", "duplicate_exit", "exit_after_completion"):
            with self.subTest(sample=sample):
                self.env["PERF_SAMPLES"] = sample
                run = self.run_harness(1)
                self.assertEqual(run.returncode, 1, run.stdout)
                self.assertIn("zero valid samples", run.stderr)

    def test_misordered_greeting_never_counts(self):
        for greeting in ("before_ready", "after_exit", "after_completion"):
            with self.subTest(greeting=greeting):
                self.env["PERF_GREETING"] = greeting
                run = self.run_harness(1, "--require-all", "--debug-console")
                self.assertEqual(run.returncode, 1, run.stdout)
                self.assertIn("zero valid samples", run.stderr)

    def test_release_boots_the_selected_target_elf(self):
        run = self.run_harness(1, "--release")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("/release/tyrne-bsp-qemu-virt", self.report().read_text())

    def test_console_series_and_absolute_elf_identity(self):
        self.env["CARGO_TARGET_DIR"] = self.env["PERF_FIXTURE_TARGET"]
        self.env["PERF_GREETING"] = "on"
        elf_path = "aarch64-unknown-none/debug/tyrne-bsp-qemu-virt"
        digest = hashlib.sha256((Path(self.env["CARGO_TARGET_DIR"]) / elf_path).read_bytes()).hexdigest()
        run = self.run_harness(2, "--debug-console")
        self.assertEqual(run.returncode, 0, run.stderr)
        report = self.report().read_text()
        self.assertIn("| Debug-console workload | greeting present |", report)
        self.assertIn(f"| Kernel ELF | `$TARGET_DIR/{elf_path}` |", report)
        self.assertIn(f"| Kernel ELF SHA-256 | `{digest}` |", report)
        self.assertNotIn(self.env["CARGO_TARGET_DIR"], report + run.stderr)

    def test_requires_greeting_for_console_series(self):
        run = self.run_harness(1, "--debug-console")
        self.assertEqual(run.returncode, 1)
        self.assertIn("unexpected hello greeting count (0)", run.stderr)

    def test_mixed_and_duplicate_greetings_are_rejected(self):
        for greeting, diagnostic in (("mixed", "console workload changed"),
                                     ("double", "unexpected hello greeting count (2)"),
                                     ("late", "hello greeting followed the timing marker")):
            with self.subTest(greeting=greeting):
                self.env["PERF_GREETING"] = greeting
                run = self.run_harness(2)
                self.assertEqual(run.returncode, 1)
                self.assertIn(diagnostic, run.stderr)

    def test_replaced_cargo_output_does_not_change_the_measured_snapshot(self):
        original = Path(self.env["PERF_FIXTURE_TARGET"]) / "aarch64-unknown-none/debug/tyrne-bsp-qemu-virt"
        digest = hashlib.sha256(original.read_bytes()).hexdigest()
        self.env["PERF_SAMPLES"] = "replace"
        run = self.run_harness(2)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(original.read_text(), "replacement ELF")
        self.assertIn("| Iterations valid | 2 |", self.report().read_text())
        self.assertIn(f"| Kernel ELF SHA-256 | `{digest}` |", self.report().read_text())

    def test_failed_measurement_stays_failed_through_explicit_bash_tee(self):
        self.env["PERF_SAMPLES"] = "zero"
        run = subprocess.run(["/bin/bash", "--noprofile", "--norc", "-eo", "pipefail", "-c",
                              '"$1" --iterations=3 2>&1 | tee "$2"', "fixture",
                              str(self.root / "tools/perf-harness.sh"), str(self.root / "pipeline.log")],
                             env=self.env, text=True, capture_output=True, timeout=15)
        self.assertEqual(run.returncode, 1)
        self.assertIn("zero valid samples", (self.root / "pipeline.log").read_text())


if __name__ == "__main__":
    unittest.main()
