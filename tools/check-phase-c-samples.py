#!/usr/bin/env python3
"""Recompute the PR 51 paired distributions from a verified b95bf3f archive."""

import argparse
import ast
import hashlib
import math
from pathlib import Path
import re
from statistics import median

SIDES = ("before", "after")
METRICS = ("syscall", "switch", "IPC")
EXIT = "tyrne: userspace task exited"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def ordered(path, patterns):
    """Require a unique ordered witness for each workload event."""
    lines = path.read_text().splitlines()
    previous = -1
    values = []
    for pattern in patterns:
        matches = [(i, m) for i, line in enumerate(lines) if (m := re.fullmatch(pattern, line))]
        require(len(matches) == 1 and matches[0][0] > previous, f"{path}: missing or reordered {pattern}")
        previous, match = matches[0]
        values.extend(int(value) for value in match.groups())
    require(not any("panic" in line or "failed" in line for line in lines), f"{path}: guest failure")
    return values


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def band(values):
    return " / ".join(str(sorted(values)[math.ceil(len(values) * p / 100) - 1]) for p in (10, 50, 90))


def boot(folder):
    data = (folder / "boot-results").read_text().splitlines()
    for side in SIDES:
        sha = digest(folder / f"boot-{side}.elf")
        samples = []
        for index in range(60):
            path = folder / f"boot-{side}-{index}.log"
            patterns = ["tyrne: hello from kernel_main"]
            if side == "after":
                patterns.append("tyrne: core 0 ready .* present=0x1 online=0x1")
            patterns += ["tyrne: starting cooperative scheduler", "tyrne: task B .*waiting for IPC",
                         "tyrne: task A .*sending IPC", "hello from userspace", EXIT,
                         "tyrne: task B .*received IPC .*replying", "tyrne: task A .*received reply .*done",
                         "tyrne: all tasks complete", r"tyrne: boot-to-end elapsed = ([1-9]\d*) ns"]
            samples.extend(ordered(path, patterns))
        require(data.count(f"{side} {sha} {samples}") == 1, f"{side}: boot record mismatch")
        print("boot", side, sha, "ns", band(samples))
        for i in range(0, 60, 20):
            print("batch", i // 20 + 1, band(samples[i:i + 20]))


def dispatch(folder):
    # The C2 and 35bd4e6 repetitions reused the numbered filenames.
    # Only the last batch there can be checked against console text.
    files = ["dispatch-results"] if folder.name == "paired" else ["dispatch-results", "check2"]
    for filename in files:
        lines = (folder / filename).read_text().splitlines()
        values = {}
        for metric in METRICS:
            rows = [row for row in lines if row.startswith(metric + " ")]
            require(len(rows) == 1, f"missing or repeated {metric}")
            values[metric] = ast.literal_eval(rows[0].split(" ", 1)[1])
        for side in SIDES:
            sha = digest(folder / f"{side}.elf")
            require(lines.count(f"{side} {sha}") == 1, f"{folder}: ELF digest mismatch")
            for metric in METRICS:
                series = values[metric][side]
                require(len(series) == 20 and all(type(n) is int and n > 0 for n in series),
                        f"{folder}: invalid series")
            if filename == files[-1]:
                patterns = ["tyrne: perf-bench starting scheduler .*N=50000/50000/50000, warmup=256/256.*",
                            r"tyrne: perf el0 syscall round-trip = (\d+) ns/syscall .*N=50000, (\d+) ns total\)",
                            EXIT, r"tyrne: perf ctx-switch = (\d+) ns/switch .*100000 switches, (\d+) ns total\)",
                            r"tyrne: perf ipc send-recv cycle = (\d+) ns/cycle .*N=50000, (\d+) ns total\)",
                            "tyrne: perf-bench complete"]
                for index in range(20):
                    path = folder / f"{side}-{index}.txt"
                    result = ordered(path, patterns)
                    for i, metric in enumerate(METRICS):
                        n = (50000, 100000, 50000)[i]
                        require(result[2*i] == result[2*i+1] // n == values[metric][side][index],
                                f"{path}: invalid {metric}")
            print(folder.name, filename, side, sha)
            for metric in METRICS:
                series = values[metric][side]
                print(metric, band(series), "median", median(series))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="directory after verifying and extracting pr51-b95bf3f.tar.gz")
    root = parser.parse_args().archive
    boot(root / "paired")
    for name in ("paired", "c2", "prdelta"):
        dispatch(root / name)
