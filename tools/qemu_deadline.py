"""Observe a non-exiting QEMU guest for the entire requested interval."""

import os
import signal
import subprocess
import sys


def observe(command, seconds, log):
    child = None
    interruption = None

    def interrupted(signum, _frame):
        nonlocal interruption
        if interruption is None:
            interruption = 128 + signum
            if child is not None:
                sys.exit(interruption)

    handlers = {signum: signal.signal(signum, interrupted)
                for signum in (signal.SIGTERM, signal.SIGINT)}
    try:
        child = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=log,
                                 stderr=subprocess.STDOUT, start_new_session=True)
        # Defer interruption during Popen until we own a child to reap.
        if interruption is not None:
            sys.exit(interruption)
        if seconds is None:
            # The SMP observer has its own QMP deadline.
            return child.wait()
        try:
            status = child.wait(timeout=seconds)
        except subprocess.TimeoutExpired:
            status = child.poll()
        if status is not None:
            sys.exit(f"FAIL: premature QEMU exit ({status})")
        try:
            os.killpg(child.pid, signal.SIGTERM)
        except ProcessLookupError:
            sys.exit(f"FAIL: premature QEMU exit ({child.wait()})")
        try:
            status = child.wait(timeout=2)
        except subprocess.TimeoutExpired:
            sys.exit("FAIL: QEMU did not stop on TERM")
        if status == 0:
            # QEMU handles TERM and returns zero. Require its sender-specific
            # diagnostic to exclude an independent zero exit between poll and TERM.
            size = os.fstat(log.fileno()).st_size
            tail = os.pread(log.fileno(), 4096, max(0, size - 4096))
            expected = f"qemu-system-aarch64: terminating on signal 15 from pid {os.getpid()} (".encode()
            if not any(line.startswith(expected) and line.endswith(b")") for line in tail.splitlines()):
                sys.exit("FAIL: QEMU exited without acknowledging TERM (0)")
        elif status != -signal.SIGTERM:
            sys.exit(f"FAIL: QEMU failed during shutdown ({status})")
        return 0
    finally:
        for signum in handlers:
            signal.signal(signum, signal.SIG_IGN)
        try:
            if child is not None and child.returncode is None and seconds is None:
                # Let the QMP observer unwind and reap its guest before the
                # process group fallback handles a stuck observer.
                try:
                    os.killpg(child.pid, signal.SIGTERM)
                    child.wait(timeout=1)
                except (ProcessLookupError, subprocess.TimeoutExpired):
                    pass
            if child is not None and child.returncode is None:
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                child.wait()
        finally:
            for signum, handler in handlers.items():
                signal.signal(signum, handler)


if __name__ == "__main__":
    deadline = None if sys.argv[1] == "--observer" else float(sys.argv[1])
    with open(sys.argv[2], "w+b") as trace:
        sys.exit(observe(sys.argv[3:], deadline, trace))
