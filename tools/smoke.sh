#!/usr/bin/env bash
# Non-interactive QEMU smoke runner for automated use (CI / agent loops).
#
# Unlike tools/run-qemu.sh (interactive, mon:stdio), this runs QEMU with a
# pure serial console (no monitor — so an stdin EOF cannot quit QEMU early),
# bounds the run with a wall-clock timeout (the demo keeps spinning after
# "tyrne: all tasks complete" and never exits on its own), captures the full
# trace to a log file, and reports the boot markers.
#
# Usage:
#   tools/smoke.sh                       — debug build with console disabled
#   tools/smoke.sh --debug-console       — enable and verify the userspace console
#   tools/smoke.sh --release             — release build with console disabled
#   tools/smoke.sh --int                 — add -d int,unimp (fault-class check)
#   tools/smoke.sh --smp N               — one to four QEMU CPUs
#   tools/smoke.sh --timeout 30          — override the wall-clock budget (s)
#   tools/smoke.sh <path/to/elf>         — explicit ELF
#   tools/smoke.sh --debug-console <elf> — explicit ELF with console enabled
#
# Core count precedence: --smp N, then QEMU_SMP, then 1.
# SMP uses QEMU virt GICv2 and the EL1 HVC conduit (ADR-0050).
#
# The full trace is written to ${TMPDIR:-/tmp}/tyrne-smoke.<pid>.log (printed).
set -euo pipefail

PROFILE="debug"
DEBUG_CONSOLE=off
TO=20
INT_FLAGS=()
KERNEL=""
SMP="${QEMU_SMP-1}"

usage() {
    sed -n '2,/^set -/p' "$0" | sed 's/^# \{0,1\}//;/^set -/d' >&2
}

usage_error() {
    echo "error: $*" >&2
    usage
    exit 2
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --release) PROFILE="release"; shift ;;
        --debug-console) DEBUG_CONSOLE=on; shift ;;
        --int) INT_FLAGS=(-d "int,unimp"); shift ;;  # no guest_errors: PL011 noise interleaves the trace
        --timeout)
            [[ $# -ge 2 ]] || usage_error "--timeout requires a value"
            TO="$2"; shift 2 ;;
        --smp)
            [[ $# -ge 2 ]] || usage_error "--smp requires a value"
            SMP="$2"; shift 2 ;;
        -h|--help) usage; exit 0 ;;
        --*) usage_error "unknown flag: $1" ;;
        *)
            [[ -z "$KERNEL" ]] || usage_error "unexpected extra argument: $1 (kernel already set to $KERNEL)"
            KERNEL="$1"; shift ;;
    esac
done

if ! [[ "$SMP" =~ ^[1-4]$ ]]; then
    usage_error "--smp / QEMU_SMP must be an integer from 1 to 4; got '$SMP'"
fi

# Validate the budget: it is passed to `timeout`/`alarm()` as integer seconds.
# Both fail (or misbehave) on a non-numeric value, and zero is worse than
# invalid — `timeout 0s` *disables* the timeout and `alarm(0)` cancels it, so a
# zero budget would let the completed demo hang the run forever. Require a
# strictly positive integer (the regex rejects "0", non-numerics, and "").
if ! [[ "$TO" =~ ^[1-9][0-9]*$ ]]; then
    usage_error "--timeout must be a positive integer (seconds); got '$TO'"
fi

# When no explicit ELF is given, build the userland image first (ADR-0039: its
# raw-flat .bin must exist before the BSP embeds it via include_bytes! — the BSP
# build.rs panics otherwise) and then the kernel, making this the one-command
# integration entry point. An explicit ELF argument is used as-is (no build).
if [[ -z "$KERNEL" ]]; then
    REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
    TARGET_DIR="${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}"
    [[ "$TARGET_DIR" == /* ]] || TARGET_DIR="$REPO_ROOT/$TARGET_DIR"
    USERLAND_BUILD=("$REPO_ROOT/tools/build-userland.sh")
    KERNEL_BUILD=(cargo kernel-build --target-dir "$TARGET_DIR")
    if [[ "$PROFILE" == "release" ]]; then
        USERLAND_BUILD+=(--release)
        KERNEL_BUILD+=(--release)
    fi
    if [[ "$DEBUG_CONSOLE" == "on" ]]; then
        KERNEL_BUILD+=(--features debug-console)
    fi
    "${USERLAND_BUILD[@]}"
    (cd "$REPO_ROOT" && "${KERNEL_BUILD[@]}")
    KERNEL="$TARGET_DIR/aarch64-unknown-none/$PROFILE/tyrne-bsp-qemu-virt"
fi

if [[ ! -f "$KERNEL" ]]; then
    echo "error: kernel image not found at $KERNEL (run 'cargo kernel-build' first)" >&2
    exit 1
fi

LOG="${TMPDIR:-/tmp}/tyrne-smoke.$$.log"
echo "smoke: $KERNEL ($PROFILE, debug-console=$DEBUG_CONSOLE, budget ${TO}s) log -> $LOG" >&2

# A serial marker cannot prove peer execution. The SMP observer also
# checks the linked image and each stopped peer through QMP.
if [[ "$SMP" != 1 ]]; then
    OBSERVER="$(cd "$(dirname "$0")" && pwd)/check-smp.py"
    CHECK=(python3 "$OBSERVER" --smp "$SMP" --timeout "$TO")
    if [[ "$DEBUG_CONSOLE" == on ]]; then CHECK+=(--debug-console); fi
    if [[ ${#INT_FLAGS[@]} -ne 0 ]]; then CHECK+=(--unimp); fi
    "${CHECK[@]}" "$KERNEL" 2>&1 | tee "$LOG"
    exit $?
fi

# The demo keeps spinning after completion and never exits on its own, so the
# run must be bounded by a wall-clock timeout. Prefer coreutils `timeout(1)`
# (present on most Linux CI images); fall back to a Perl `alarm()` wrapper
# (macOS ships Perl but not `timeout`); error out if neither is available.
QEMU_ARGS=(
    -M virt -cpu cortex-a72 -m 128M -smp "$SMP"
    -display none -serial stdio -monitor none
    "${INT_FLAGS[@]+"${INT_FLAGS[@]}"}"
    -kernel "$KERNEL"
)
if command -v timeout >/dev/null 2>&1; then
    timeout "${TO}s" qemu-system-aarch64 "${QEMU_ARGS[@]}" </dev/null > "$LOG" 2>&1 || true
elif command -v perl >/dev/null 2>&1; then
    # Perl alarm wrapper: fork QEMU, SIGTERM it after $TO seconds. QEMU inherits
    # the child's stdout/stderr (redirected to $LOG by the caller below).
    TO="$TO" perl -e '
        my $pid = fork();
        if ($pid == 0) { open(STDIN, "<", "/dev/null"); exec(@ARGV) or die "exec: $!"; }
        $SIG{ALRM} = sub { kill("TERM", $pid); };
        alarm($ENV{TO});
        waitpid($pid, 0);
    ' qemu-system-aarch64 "${QEMU_ARGS[@]}" > "$LOG" 2>&1 || true
else
    echo "error: neither 'timeout(1)' nor 'perl' is available to bound the ${TO}s run" >&2
    exit 1
fi

echo "===== trace =====" >&2
cat "$LOG"
echo "===== markers =====" >&2
grep -nE "tyrne:|panic|all tasks complete|high-half" "$LOG" || echo "(no tyrne markers found)"
echo "===== fault classes (int log, if --int) =====" >&2
grep -nE "Taking exception|Translation fault|Permission fault|Data Abort|Prefetch Abort" "$LOG" | head -40 || true

# ── Gate (usable as a CI / regression check) ──────────────────────────────────
# The demo keeps spinning after completion and is SIGTERM'd, so a non-zero QEMU
# exit is expected and ignored above (|| true). Pass/fail is decided by the
# trace contents. Every run requires exit and completion. The selected console
# feature controls whether the userspace greeting must appear. Match the flags
# to the build when supplying an existing ELF.
# There must be no panic or CPU fault. `--int` uses `-d int,unimp` (no
# `guest_errors`), so the pre-existing PL011 "data written to disabled UART"
# noise does not interleave with the serial markers or the fault grep.
rc=0
REQUIRED_MARKERS=('tyrne: userspace task exited' 'tyrne: all tasks complete')
if [[ "$DEBUG_CONSOLE" == "on" ]]; then
    REQUIRED_MARKERS=('hello from userspace' "${REQUIRED_MARKERS[@]}")
elif grep -Fq 'hello from userspace' "$LOG"; then
    echo "FAIL: console-disabled trace contains forbidden userspace greeting" >&2
    rc=1
fi
previous_line=0
for marker in "${REQUIRED_MARKERS[@]}"; do
    marker_line=$(awk -v marker="$marker" '
        $0 == marker { line = NR; count++ }
        END {
            if (count > 1) print "duplicate"
            else if (count == 1) print line
        }
    ' "$LOG")
    if [[ -z "$marker_line" ]]; then
        echo "FAIL: '$marker' marker missing ($PROFILE EL0 smoke did not finish)" >&2
        rc=1
    elif [[ "$marker_line" == duplicate ]]; then
        echo "FAIL: '$marker' marker appears more than once" >&2
        rc=1
    elif (( marker_line <= previous_line )); then
        echo "FAIL: '$marker' marker arrived out of order" >&2
        rc=1
    else
        previous_line="$marker_line"
    fi
done
if grep -qE "tyrne panic|Translation fault|Permission fault|Data Abort|Prefetch Abort|Undefined Instruction" "$LOG"; then
    echo "FAIL: a panic / CPU-fault class appeared in the trace" >&2
    rc=1
fi
[[ $rc -eq 0 ]] && echo "PASS: $PROFILE EL0 exit/completion and console contract; no panic/fault" >&2
exit $rc
