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
#   tools/smoke.sh --expect-sha256 HEX <elf> — run a digest-checked private copy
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
EXPECTED=""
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
        --expect-sha256)
            [[ $# -ge 2 && "$2" =~ ^[0-9a-f]{64}$ ]] || usage_error "--expect-sha256 requires 64 lowercase hex digits"
            EXPECTED="$2"; shift 2 ;;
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

# Validate the budget: the watchdog expects positive integer seconds.
if ! [[ "$TO" =~ ^[1-9][0-9]{0,8}$ ]]; then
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

SNAPSHOT=""
OBSERVER_PID=""
CANCEL_STATUS=0
# shellcheck disable=SC2317,SC2329  # Invoked by the EXIT trap.
cleanup() {
    trap '' INT TERM
    if [[ -n "$OBSERVER_PID" ]]; then
        kill -TERM "$OBSERVER_PID" 2>/dev/null || true
        wait "$OBSERVER_PID" 2>/dev/null || true
    fi
    if [[ -n "$SNAPSHOT" ]]; then rm -rf "$SNAPSHOT"; fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

if [[ -n "$EXPECTED" ]]; then
    SNAPSHOT=$(mktemp -d "${TMPDIR:-/tmp}/tyrne-elf.XXXXXX")
    cp -- "$KERNEL" "$SNAPSHOT/kernel.elf"
    KERNEL="$SNAPSHOT/kernel.elf"
fi
DIGEST=$(python3 -c 'import hashlib,sys
with open(sys.argv[1], "rb") as stream:
    print(hashlib.sha256(stream.read()).hexdigest())' "$KERNEL")
if [[ -n "$EXPECTED" && "$EXPECTED" != "$DIGEST" ]]; then
    echo "FAIL: ELF SHA-256 mismatch (got $DIGEST)" >&2
    exit 1
fi
echo "smoke: ELF SHA-256 $DIGEST" >&2
LOG="${TMPDIR:-/tmp}/tyrne-smoke.$$.log"
echo "smoke: $KERNEL ($PROFILE, debug-console=$DEBUG_CONSOLE, budget ${TO}s) log -> $LOG" >&2
DEADLINE="$(dirname "$0")/qemu_deadline.py"

# Bash runs signal traps promptly while waiting for an asynchronous job.
observe() {
    # Defer cancellation between fork and recording $! so EXIT can reap it.
    trap 'CANCEL_STATUS=130' INT
    trap 'CANCEL_STATUS=143' TERM
    python3 "$DEADLINE" "$@" &
    OBSERVER_PID=$!
    trap 'exit 130' INT
    trap 'exit 143' TERM
    if (( CANCEL_STATUS )); then exit "$CANCEL_STATUS"; fi
    local status=0
    wait "$OBSERVER_PID" || status=$?
    OBSERVER_PID=""
    return "$status"
}

# A serial marker cannot prove peer execution. The SMP observer also
# checks the linked image and each stopped peer through QMP.
if [[ "$SMP" != 1 ]]; then
    OBSERVER="$(cd "$(dirname "$0")" && pwd)/check-smp.py"
    CHECK=(python3 "$OBSERVER" --smp "$SMP" --timeout "$TO")
    if [[ "$DEBUG_CONSOLE" == on ]]; then CHECK+=(--debug-console); fi
    if [[ ${#INT_FLAGS[@]} -ne 0 ]]; then CHECK+=(--unimp); fi
    rc=0
    observe --observer "$LOG" "${CHECK[@]}" "$KERNEL" || rc=$?
    cat "$LOG"
    exit "$rc"
fi

# This guest parks forever. Only our own deadline is a normal exit,
# even if an early process exit or reset follows every expected marker.
QEMU_ARGS=(
    -accel tcg -M "virt,gic-version=2,virtualization=off,secure=off" -no-reboot
    -cpu cortex-a72 -m 128M -smp "$SMP"
    -display none -serial stdio -monitor none
    "${INT_FLAGS[@]+"${INT_FLAGS[@]}"}"
    -kernel "$KERNEL"
)
rc=0
observe "$TO" "$LOG" qemu-system-aarch64 "${QEMU_ARGS[@]}" || rc=1

echo "===== trace =====" >&2
cat "$LOG"
echo "===== markers =====" >&2
grep -nE "tyrne:|panic|all tasks complete|high-half" "$LOG" || echo "(no tyrne markers found)"
echo "===== fault classes (int log, if --int) =====" >&2
grep -nE "Taking exception|Translation fault|Permission fault|Data Abort|Prefetch Abort" "$LOG" | head -40 || true

# ── Gate (usable as a CI / regression check) ──────────────────────────────────
# Keep any process failure while diagnosing all missing or invalid markers.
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
