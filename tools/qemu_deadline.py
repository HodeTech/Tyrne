"""Observe a non-exiting QEMU guest for the entire requested interval."""

import signal
import subprocess
import sys


def observe(command, seconds, log):
    # One parent owns wait, timeout and termination. A delayed observer
    # must still reject an already-exited child, regardless of exit code.
    child = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
    try:
        try:
            status = child.wait(timeout=seconds)
        except subprocess.TimeoutExpired:
            status = child.poll()
        if status is not None:
            sys.exit(f"FAIL: premature QEMU exit ({status})")
        child.terminate()
        try:
            status = child.wait(timeout=2)
        except subprocess.TimeoutExpired:
            sys.exit("FAIL: QEMU did not stop on TERM")
        if status not in (0, -signal.SIGTERM):
            sys.exit(f"FAIL: QEMU failed during shutdown ({status})")
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()


if __name__ == "__main__":
    def interrupted(signum, frame):
        sys.exit(128 + signum)

    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    with open(sys.argv[2], "wb") as trace:
        observe(sys.argv[3:], float(sys.argv[1]), trace)
