#!/usr/bin/env python3
"""Send SIGTERM directly to each QEMU wrapper while a guest is running."""

import hashlib
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import unittest


ROOT = Path(__file__).resolve().parents[1]


class QemuCancellationTests(unittest.TestCase):
    def test_direct_term_reaps_qemu(self):
        for case in ("smoke", "smp", "smp-spawn", "perf", "smoke-shell", "perf-shell"):
            with self.subTest(case=case), tempfile.TemporaryDirectory(prefix="tyrne-cancel-") as work:
                work = Path(work)
                target = work / "target"
                elf = target / "aarch64-unknown-none/debug/tyrne-bsp-qemu-virt"
                elf.parent.mkdir(parents=True)
                elf.write_bytes(b"private synthetic ELF fixture")
                pid_file = work / "pid"
                stub = work / "qemu-system-aarch64"
                stub.write_text('''#!/usr/bin/env bash
set -euo pipefail
if [[ "$1" == --version ]]; then echo 'fixture QEMU'; exit 0; fi
trap '' TERM
echo "$$" > "$QEMU_CANCELLATION_PID"
exec /bin/sleep 30
''')
                stub.chmod(0o755)
                env = dict(os.environ, PATH=str(work) + os.pathsep + os.environ["PATH"],
                           QEMU_CANCELLATION_PID=str(pid_file), TMPDIR=str(work),
                           CARGO_TARGET_DIR=str(target), QEMU_SMP="1")
                if case == "smp-spawn":
                    # Hold the observer inside Popen after the child is live.
                    # The supervisor still signals only the outer wrapper.
                    env["PYTHONPATH"] = str(work)
                    (work / "sitecustomize.py").write_text("""
import subprocess, time
original = subprocess.Popen
def delayed(command, *args, **kwargs):
    child = original(command, *args, **kwargs)
    if command[0] == "qemu-system-aarch64" and "-qmp" in command:
        time.sleep(.4)
    return child
subprocess.Popen = delayed
""")
                if case.startswith("perf"):
                    argv = ["tools/perf-harness.sh", "--iterations=20", "--timeout=30"]
                else:
                    count = "2" if case.startswith("smp") else "1"
                    digest = hashlib.sha256(elf.read_bytes()).hexdigest()
                    argv = ["tools/smoke.sh", "--timeout", "30", "--smp", count,
                            "--expect-sha256", digest, str(elf)]
                if case.endswith("-shell"):
                    # Force direct TERM in the fork-to-$! interval. This
                    # private copy is held before assigning the observer PID.
                    wrapper = work / argv[0]
                    wrapper.parent.mkdir()
                    for name in ("run-qemu.sh", "qemu_deadline.py"):
                        shutil.copy2(ROOT / "tools" / name, wrapper.parent)
                    script = (ROOT / argv[0]).read_text()
                    anchor = "    OBSERVER_PID=$!"
                    self.assertEqual(script.count(anchor), 1)
                    gate = '    while [[ ! -f "$QEMU_CANCELLATION_PID.resume" ]]; do sleep 0.02; done\n'
                    wrapper.write_text(script.replace(anchor, gate + anchor))
                    wrapper.chmod(0o755)
                    argv[0] = str(wrapper)
                with (work / "wrapper.log").open("w+") as log, subprocess.Popen(
                        argv, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT) as process:
                    guest = None
                    try:
                        deadline = time.monotonic() + 8
                        while time.monotonic() < deadline and process.poll() is None:
                            if pid_file.exists() and (text := pid_file.read_text().strip()):
                                guest = int(text)
                                break
                            time.sleep(.01)
                        log.seek(0)
                        self.assertIsNotNone(guest, log.read())
                        # Signal the wrapper PID only, as a supervisor would.
                        process.send_signal(signal.SIGTERM)
                        pid_file.with_suffix(".resume").touch()
                        self.assertEqual(process.wait(timeout=4), 143)
                        with self.assertRaises(ProcessLookupError):
                            os.kill(guest, 0)
                        guest = None
                        self.assertFalse(list(work.glob("tyrne-perf-elf.*")))
                        self.assertFalse(list(work.glob("tyrne-elf.*")))
                    finally:
                        if process.poll() is None:
                            process.kill()
                        if guest is not None:
                            try:
                                os.kill(guest, signal.SIGKILL)
                            except ProcessLookupError:
                                pass


if __name__ == "__main__":
    unittest.main()
