#!/usr/bin/env bash
# Multi-run boot-to-end aggregation for the Tyrne kernel under QEMU.
#
# Wraps `tools/run-qemu.sh` in an iteration loop, parses the kernel's
# `boot-to-end elapsed = <ns> ns` line out of each run's serial output, and
# prints aggregate statistics (min, p10, p50, p90, p99, max, mean, stddev).
# This comparison uses one CPU even when QEMU_SMP is set.
# The harness is the canonical source for boot-to-end timing claims per
# `docs/standards/infrastructure.md` §"Performance harness"; single-run
# numbers in PR bodies are deprecated in favour of the bands this script
# emits.
#
# Usage:
#   tools/perf-harness.sh                                     - 20 iterations
#   tools/perf-harness.sh --iterations=K                      - K iterations
#   tools/perf-harness.sh --timeout=SECONDS                   - per-run timeout
#   tools/perf-harness.sh --release                           - forwarded to run-qemu
#   tools/perf-harness.sh --debug-console                     - require exactly one greeting
#   tools/perf-harness.sh --require-all                       - reject any missing sample (CI)
#   tools/perf-harness.sh --quiet                             - no per-iter progress
#   tools/perf-harness.sh --report=CONTEXT                    - also write a report
#
# The report (when requested) is written to
#   docs/analysis/reports/perf-baseline-YYYY-MM-DD-<context>.md
# matching the Inputs / Methodology / Metric / Verdict shape used by the
# performance-optimization review master plan.
#
# Per-run timeout: each QEMU invocation is wrapped in a watchdog because the
# Tyrne demo keeps spinning after completion — QEMU does not
# exit on its own. The default 5 s gives the demo (~5-10 ms typical wall
# clock under TCG) plenty of headroom; bump it with --timeout if the build
# is unusually slow on the host.
#
# Failure handling: a run that does not emit a boot-to-end line within the
# timeout is counted as a failure. If fewer than ⌈n/2⌉ of the n runs produced
# a valid sample (i.e. fewer than half, rounding up), the harness exits
# non-zero — that threshold is treated as environmental (kernel image missing,
# QEMU not in PATH, host under heavy load). Otherwise statistics are computed
# over the valid samples only and the failure count is reported alongside.
#
# Exits 0 on success (>= ⌈n/2⌉ valid runs), 1 on environmental failure,
# 2 on argument errors.

set -euo pipefail

# Force the C locale so awk's `%.3f` / thousands-separator output uses period
# decimals and ASCII digits regardless of the maintainer's host locale. Without
# this, an environment with `LC_ALL=tr_TR.UTF-8` (or similar) would emit
# `5,169` (decimal comma) in baseline reports — which is a valid mantissa in
# tr_TR but parses as a thousands-separator in en_US, producing silent drift
# in any downstream consumer that re-parses the report.
export LC_ALL=C

# ─── Cleanup on Ctrl-C / TERM / unexpected exit ───────────────────────────────
#
# `run_with_timeout` runs QEMU and a sibling watchdog as background jobs;
# without an EXIT-trap, Ctrl-C between iterations leaks both processes for
# up to TIMEOUT_S seconds (the watchdog never gets reaped because `wait` is
# interrupted before the watchdog cleanup line runs). `cmd_pid` and
# `watchdog_pid` are tracked in shell globals updated by `run_with_timeout`
# at every call so the trap can address whichever pair is currently in
# flight.
CURRENT_CMD_PID=""
CURRENT_WATCHDOG_PID=""
SNAPSHOT_DIR=""
SNAPSHOT_ELF=""
# Idempotent by construction: if both globals are empty (i.e., between
# iterations) the function is a no-op; if either holds a stale PID (process
# already exited) `kill -KILL` returns ESRCH which `2>/dev/null || true` swallows.
# Therefore the trap is safe to fire multiple times — EXIT will run after a
# preceding INT/TERM has already cleaned up the in-flight processes.
# shellcheck disable=SC2317,SC2329  # 0.9/0.11: invoked indirectly by EXIT, INT and TERM traps
cleanup_in_flight() {
    if [[ -n "$CURRENT_CMD_PID" ]]; then
        kill -KILL "$CURRENT_CMD_PID" 2>/dev/null || true
    fi
    if [[ -n "$CURRENT_WATCHDOG_PID" ]]; then
        kill -KILL "$CURRENT_WATCHDOG_PID" 2>/dev/null || true
    fi
    if [[ -n "$SNAPSHOT_DIR" ]]; then
        if [[ -n "$SNAPSHOT_ELF" ]]; then rm -f "$SNAPSHOT_ELF"; fi
        rm -f "$SNAPSHOT_DIR/deadline" "$SNAPSHOT_DIR/uart"
        rmdir "$SNAPSHOT_DIR"
        SNAPSHOT_DIR=""
    fi
}
# Three traps with distinct semantics:
#   EXIT — runs cleanup on any exit path (normal completion, `exit N`, signal-
#          handler `exit`, untrapped error). No explicit exit needed; whatever
#          exit code the script is already on propagates.
#   INT  — Ctrl-C from terminal. Clean up, then exit 130 (= 128 + SIGINT 2),
#          matching the Bash convention so callers can detect "user
#          interrupted" via `$?`. Without an explicit `exit`, the trap returns
#          and the iteration loop continues — ignoring Ctrl-C entirely, which
#          is precisely what we do NOT want.
#   TERM — kill / SIGTERM from a parent process or job system. Same shape as
#          INT but exit 143 (= 128 + SIGTERM 15).
# EXIT fires after INT/TERM's `exit` triggers, finds the globals already
# cleared (because cleanup_in_flight ran first), and is a no-op.
trap 'cleanup_in_flight' EXIT
trap 'cleanup_in_flight; exit 130' INT
trap 'cleanup_in_flight; exit 143' TERM

# ─── Defaults ─────────────────────────────────────────────────────────────────

ITERATIONS=20
TIMEOUT_S=5
REPORT_CONTEXT=""
QUIET=""
PROFILE_FLAG=""
PROFILE_LABEL="debug"
REQUIRE_CONSOLE=""
REQUIRE_ALL=""

# ─── Argument parsing ─────────────────────────────────────────────────────────

usage() {
    sed -n '2,/^$/p' "$0" | sed 's/^# \{0,1\}//' >&2
    exit 2
}

for arg in "$@"; do
    case "$arg" in
        --iterations=*)
            ITERATIONS="${arg#--iterations=}"
            ;;
        --timeout=*)
            TIMEOUT_S="${arg#--timeout=}"
            ;;
        --report=*)
            REPORT_CONTEXT="${arg#--report=}"
            ;;
        --release)
            PROFILE_FLAG="--release"
            PROFILE_LABEL="release"
            ;;
        --debug-console)
            REQUIRE_CONSOLE="yes"
            ;;
        --require-all) REQUIRE_ALL=yes ;;
        --quiet)
            QUIET="yes"
            ;;
        -h|--help)
            usage
            ;;
        *)
            echo "error: unknown argument: $arg" >&2
            usage
            ;;
    esac
done

# Validate numeric arguments.
case "$ITERATIONS" in
    ''|*[!0-9]*)
        echo "error: --iterations must be a positive integer (got: $ITERATIONS)" >&2
        exit 2
        ;;
esac
if [[ "$ITERATIONS" -lt 1 ]]; then
    echo "error: --iterations must be >= 1 (got: $ITERATIONS)" >&2
    exit 2
fi
case "$TIMEOUT_S" in
    ''|*[!0-9]*)
        echo "error: --timeout must be a positive integer (seconds; got: $TIMEOUT_S)" >&2
        exit 2
        ;;
esac
if [[ "$TIMEOUT_S" -lt 1 ]]; then
    echo "error: --timeout must be >= 1 second (got: $TIMEOUT_S)" >&2
    exit 2
fi

# Validate report context if supplied: only [A-Za-z0-9._-] to keep the
# resulting filename clean and predictable.
if [[ -n "$REPORT_CONTEXT" ]]; then
    case "$REPORT_CONTEXT" in
        *[!A-Za-z0-9._-]*)
            echo "error: --report context may only contain [A-Za-z0-9._-]" >&2
            exit 2
            ;;
    esac
fi

# ─── Locate the harness's working directory ──────────────────────────────────

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
RUN_QEMU="$SCRIPT_DIR/run-qemu.sh"

if [[ ! -x "$RUN_QEMU" ]]; then
    echo "error: tools/run-qemu.sh not found or not executable at $RUN_QEMU" >&2
    exit 1
fi

# Pre-flight: confirm the kernel ELF the run-qemu helper will pick exists.
TARGET_DIR="${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}"
[[ "$TARGET_DIR" == /* ]] || TARGET_DIR="$REPO_ROOT/$TARGET_DIR"
ELF_RELATIVE_PATH="aarch64-unknown-none/$PROFILE_LABEL/tyrne-bsp-qemu-virt"
KERNEL_ELF="$TARGET_DIR/$ELF_RELATIVE_PATH"
ELF_REPORT_PATH="\$TARGET_DIR/$ELF_RELATIVE_PATH"
if [[ ! -f "$KERNEL_ELF" ]]; then
    echo "error: kernel image not found at $KERNEL_ELF" >&2
    if [[ "$PROFILE_LABEL" = "release" ]]; then
        echo "hint: run 'cargo build --release --target aarch64-unknown-none -p tyrne-bsp-qemu-virt' first" >&2
    else
        echo "hint: run 'cargo kernel-build' first" >&2
    fi
    exit 1
fi

if ! command -v qemu-system-aarch64 >/dev/null 2>&1; then
    echo "error: qemu-system-aarch64 not found in PATH" >&2
    exit 1
fi

# Every sample boots this private byte snapshot. Other Cargo builds can
# replace the original output path while the measurement is running.
SNAPSHOT_DIR=$(mktemp -d "${TMPDIR:-/tmp}/tyrne-perf-elf.XXXXXXXX")
SNAPSHOT_ELF="$SNAPSHOT_DIR/tyrne-bsp-qemu-virt"
cp "$KERNEL_ELF" "$SNAPSHOT_ELF"

elf_sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum < "$SNAPSHOT_ELF"
    else
        shasum -a 256 < "$SNAPSHOT_ELF"
    fi | awk 'NR == 1 { print $1 }'
}

if [[ -n "$REPORT_CONTEXT" ]]; then
    if ! KERNEL_SHA256=$(elf_sha256) || [[ ! "$KERNEL_SHA256" =~ ^[0-9a-f]{64}$ ]]; then
        echo "error: could not hash kernel ELF at $ELF_REPORT_PATH" >&2
        exit 1
    fi
fi

# ─── Portable per-run timeout ─────────────────────────────────────────────────
#
# macOS does not ship the GNU `timeout` binary by default, and Tyrne supports
# the system bash 3.2 (see the `INT_LOG_FLAGS` idiom in run-qemu.sh). The
# helper below uses a background watchdog: launch the command, launch a
# sibling `sleep + kill` watchdog, wait on the command, then reap the
# watchdog. The two `kill` retries (TERM then KILL) match GNU timeout's
# default escalation.
run_with_timeout() {
    local timeout_s=$1
    shift
    local cmd_pid watchdog_pid status

    rm -f "$SNAPSHOT_DIR/deadline"
    "$@" &
    cmd_pid=$!
    CURRENT_CMD_PID="$cmd_pid"  # exposed to the EXIT/INT/TERM trap above

    (
        sleep "$timeout_s" || exit 1
        : > "$SNAPSHOT_DIR/deadline"
        kill -TERM "$cmd_pid" 2>/dev/null || true
        sleep 1
        kill -KILL "$cmd_pid" 2>/dev/null || true
    ) >/dev/null 2>&1 &
    watchdog_pid=$!
    CURRENT_WATCHDOG_PID="$watchdog_pid"  # exposed to the EXIT/INT/TERM trap

    # `set -e` would abort here on a non-zero wait; suppress.
    set +e
    wait "$cmd_pid" 2>/dev/null
    status=$?
    set -e

    # `kill -0` is the standard "is the PID still alive?" probe — sends signal 0
    # which validates the PID without delivering a kill. Skip the actual TERM/KILL
    # if the watchdog has already exited (e.g. command finished within timeout
    # → watchdog's `sleep timeout_s` returned naturally → watchdog exited
    # with code 0 → kill on a dead PID returns ESRCH which we'd suppress with
    # `2>/dev/null` anyway, but the explicit guard is more readable).
    if kill -0 "$watchdog_pid" 2>/dev/null; then
        kill -KILL "$watchdog_pid" 2>/dev/null || true
    fi
    wait "$watchdog_pid" 2>/dev/null || true

    # Clear globals — the trap is now a no-op until the next iteration sets them.
    CURRENT_CMD_PID=""
    CURRENT_WATCHDOG_PID=""
    [[ -f "$SNAPSHOT_DIR/deadline" ]] || return 1
    return "$status"
}

# ─── Iteration loop ───────────────────────────────────────────────────────────

START_EPOCH=$(date +%s)
START_ISO=$(date -u +%Y-%m-%dT%H:%M:%SZ)
HOST_UNAME=$(uname -srm 2>/dev/null) || HOST_UNAME="(unknown)"
# `head -n 1` would normally close stdin after one line, sending SIGPIPE to
# the upstream `qemu-system-aarch64`; `set -o pipefail` then aborts. Use awk
# with a `; exit` to consume only the first line without provoking SIGPIPE.
QEMU_VERSION=$(qemu-system-aarch64 --version 2>/dev/null | awk 'NR==1 { print; exit }') || QEMU_VERSION="(unknown)"
GIT_HEAD=$(cd "$REPO_ROOT" && git rev-parse HEAD 2>/dev/null || echo "(unknown)")
GIT_BRANCH=$(cd "$REPO_ROOT" && git rev-parse --abbrev-ref HEAD 2>/dev/null || echo "(unknown)")
RUST_VERSION=$(cd "$REPO_ROOT" && rustc -V 2>/dev/null) || RUST_VERSION="(unknown)"
RUST_TOOLCHAIN=$(cd "$REPO_ROOT" && rustup show active-toolchain 2>/dev/null) || RUST_TOOLCHAIN="(unknown)"
# The toolchain identifier retains the version/host triple; rustup's override
# explanation can contain a private absolute checkout path.
RUST_TOOLCHAIN=${RUST_TOOLCHAIN%% *}
[[ -n "$RUST_TOOLCHAIN" ]] || RUST_TOOLCHAIN="(unknown)"
GIT_TRACKED_STATE="unknown"
if [[ "$GIT_HEAD" != "(unknown)" ]] && GIT_TRACKED_STATUS=$(cd "$REPO_ROOT" && git status --porcelain --untracked-files=no); then
    if [[ -n "$GIT_TRACKED_STATUS" ]]; then
        GIT_TRACKED_STATE="dirty"
    else
        GIT_TRACKED_STATE="clean"
    fi
fi

# Bash 3.2 has indexed arrays; no associative arrays needed for this script.
SAMPLES=()
FAIL_COUNT=0
CONSOLE_WORKLOAD=""

if [[ -z "$QUIET" ]]; then
    echo "tyrne perf-harness: $ITERATIONS iterations, ${TIMEOUT_S}s per-run timeout, $PROFILE_LABEL build" >&2
    echo "tyrne perf-harness: kernel $ELF_REPORT_PATH" >&2
    echo "tyrne perf-harness: git $GIT_HEAD on $GIT_BRANCH" >&2
fi

i=1
while [[ "$i" -le "$ITERATIONS" ]]; do
    # The watchdog normally ends the parked guest with TERM. Keep a
    # process failure from contributing a sample even after valid UART.
    status=0
    run_with_timeout "$TIMEOUT_S" "$RUN_QEMU" $PROFILE_FLAG --smp 1 "$SNAPSHOT_ELF" >"$SNAPSHOT_DIR/uart" 2>&1 || status=$?
    OUTPUT=$(<"$SNAPSHOT_DIR/uart")
    read -r SAMPLE GREETINGS LATE_GREETINGS CPUS < <(awk '
        { sub(/\r$/, "") }
        /panic|[Aa]bort|[Ff]ault|Undefined Instruction/ { bad = 1 }
        /^tyrne: core / {
            if ($0 !~ /^tyrne: core 0 ready .* present=0x1 online=0x1$/ || done || sample != "") bad = 1
            cores++
        }
        $0 == "hello from userspace" {
            if (sample == "") greetings++
            else late++
        }
        $0 == "tyrne: all tasks complete" { done++ }
        /boot-to-end elapsed/ {
            if ($0 !~ /^tyrne: boot-to-end elapsed = [1-9][0-9]* ns$/ ||
                done != 1 || sample != "") bad = 1
            sample = $5
        }
        END {
            if (bad || done != 1 || cores != 1 || sample == "") sample = "-"
            print sample, greetings + 0, late + 0, cores + 0
        }
    ' <<< "$OUTPUT")

    if [[ "$SAMPLE" != "-" && ( "$status" == 0 || "$status" == 143 ) ]]; then
        OBSERVED_CPUS=$CPUS
        if [[ "$LATE_GREETINGS" -ne 0 ]]; then
            echo "error: hello greeting followed the timing marker in iteration $i" >&2
            exit 1
        fi
        if [[ "$GREETINGS" -gt 1 || ( -n "$REQUIRE_CONSOLE" && "$GREETINGS" -ne 1 ) ]]; then
            echo "error: unexpected hello greeting count ($GREETINGS) in iteration $i" >&2
            exit 1
        fi
        workload="greeting absent"
        if [[ "$GREETINGS" -eq 1 ]]; then workload="greeting present"; fi
        if [[ -n "$CONSOLE_WORKLOAD" && "$CONSOLE_WORKLOAD" != "$workload" ]]; then
            echo "error: console workload changed between timed iterations" >&2
            exit 1
        fi
        CONSOLE_WORKLOAD="$workload"
        SAMPLES+=("$SAMPLE")
        if [[ -z "$QUIET" ]]; then
            printf '  iter %2d/%d: %s ns\n' "$i" "$ITERATIONS" "$SAMPLE" >&2
        fi
    else
        FAIL_COUNT=$((FAIL_COUNT + 1))
        if [[ -z "$QUIET" ]]; then
            printf '  iter %2d/%d: FAIL (no valid boot sample within %ss)\n' \
                "$i" "$ITERATIONS" "$TIMEOUT_S" >&2
        fi
    fi
    i=$((i + 1))
done

END_EPOCH=$(date +%s)
WALL_S=$((END_EPOCH - START_EPOCH))

VALID_COUNT=${#SAMPLES[@]}
if [[ "$VALID_COUNT" -eq 0 ]]; then
    echo "error: zero valid samples collected across $ITERATIONS iterations" >&2
    echo "hint: try a larger --timeout, confirm the kernel ELF runs under run-qemu.sh manually" >&2
    exit 1
fi

# Half-of-iterations threshold: the run must produce at least ⌈n/2⌉ valid
# samples (i.e. half, rounding UP) or we treat it as environmental rather
# than a measurement worth aggregating. The brief explicitly asked for a
# clear error in this case. Note for odd n the round-up means slightly more
# than 50 % is required (e.g. n=5 ⇒ HALF=3 ⇒ needs 3/5 = 60 %); this matches
# the "at least ⌈n/2⌉ valid runs" wording in docs/standards/infrastructure.md.
HALF=$(( (ITERATIONS + 1) / 2 ))
if [[ -n "$REQUIRE_ALL" && "$FAIL_COUNT" -ne 0 ]]; then
    echo "error: expected every sample, got $VALID_COUNT/$ITERATIONS valid" >&2
    exit 1
fi
if [[ "$VALID_COUNT" -lt "$HALF" ]]; then
    echo "error: only $VALID_COUNT/$ITERATIONS iterations produced a boot-to-end sample" >&2
    echo "       (threshold is $HALF; below this we treat the run as environmental rather" >&2
    echo "       than a measurement worth aggregating)" >&2
    echo "hint: try a larger --timeout, confirm the kernel ELF runs under run-qemu.sh manually" >&2
    exit 1
fi

# ─── Aggregation (awk) ────────────────────────────────────────────────────────
#
# Single awk invocation: read the samples on stdin (one per line), sort,
# compute min / p10 / p50 / p90 / p99 / max + mean + population stddev.
# Percentiles use the "nearest-rank" definition (index = ceil(p/100 * n),
# 1-indexed) — same convention as numpy's `interpolation='higher'`. Cheap
# and well-defined for small n; for n >= 20 the choice doesn't move much.

read_stats() {
    # awk program: sort the samples ascending, compute min/max + nearest-rank
    # percentiles + mean + population stddev. Nested function definitions are
    # not portable to BSD awk (macOS default), so `pct` is top-level and `n`
    # is shared via the global awk namespace.
    printf '%s\n' "${SAMPLES[@]}" | awk '
    function pct(p,    idx) {
        idx = int((p/100.0) * n + 0.9999999)
        if (idx < 1) idx = 1
        if (idx > n) idx = n
        return a[idx]
    }
    {
        a[NR] = $1 + 0
        sum += $1 + 0
        sumsq += ($1 + 0) * ($1 + 0)
    }
    END {
        n = NR
        # Ascending sort with insertion sort (simple, n <= a few thousand).
        for (i = 2; i <= n; i++) {
            v = a[i]
            j = i - 1
            while (j >= 1 && a[j] > v) {
                a[j+1] = a[j]
                j--
            }
            a[j+1] = v
        }
        mean = sum / n
        # Population stddev (n divisor) — descriptive, not inferential.
        var = (sumsq / n) - (mean * mean)
        if (var < 0) var = 0  # floating-point round-off guard
        sd = sqrt(var)
        printf "min %d\n", a[1]
        printf "p10 %d\n", pct(10)
        printf "p50 %d\n", pct(50)
        printf "p90 %d\n", pct(90)
        printf "p99 %d\n", pct(99)
        printf "max %d\n", a[n]
        printf "mean %.0f\n", mean
        printf "stddev %.0f\n", sd
    }'
}

# Parse the awk output back into named shell variables in a single pass.
# Replaces 8 echo|awk subshells with one while-read loop. Bash 3.2 compatible
# (`while read` with a heredoc keeps the loop in the parent shell so variable
# assignments persist after the loop ends).
while read -r key val; do
    case "$key" in
        min)    STAT_MIN=$val ;;
        p10)    STAT_P10=$val ;;
        p50)    STAT_P50=$val ;;
        p90)    STAT_P90=$val ;;
        p99)    STAT_P99=$val ;;
        max)    STAT_MAX=$val ;;
        mean)   STAT_MEAN=$val ;;
        stddev) STAT_STDDEV=$val ;;
    esac
done <<EOF
$(read_stats)
EOF

# Format helpers: thousands-separator on ns, three-decimal ms.
fmt_ns() {
    # awk handles thousands without depending on locale.
    awk -v n="$1" 'BEGIN {
        s = sprintf("%d", n)
        out = ""
        len = length(s)
        for (i = 1; i <= len; i++) {
            out = out substr(s, i, 1)
            tail = len - i
            if (tail > 0 && tail % 3 == 0) out = out ","
        }
        print out
    }'
}

fmt_ms() {
    awk -v n="$1" 'BEGIN { printf "%.3f\n", n / 1000000.0 }'
}

# ─── Stdout summary ───────────────────────────────────────────────────────────

echo
echo "================================================================"
echo "tyrne boot-to-end aggregation ($VALID_COUNT/$ITERATIONS valid; $FAIL_COUNT failed)"
echo "  build:   $PROFILE_LABEL"
echo "  timeout: ${TIMEOUT_S}s per run"
echo "  wall:    ${WALL_S}s total"
echo "  git:     $GIT_HEAD on $GIT_BRANCH"
echo "  tracked worktree: $GIT_TRACKED_STATE"
echo "  qemu:    $QEMU_VERSION"
echo "  rustc:   $RUST_VERSION"
echo "  toolchain: $RUST_TOOLCHAIN"
echo "================================================================"
printf '  %-7s | %15s | %10s\n' "metric" "ns" "ms"
printf '  %-7s-+-%15s-+-%10s\n' "-------" "---------------" "----------"
for metric in min p10 p50 p90 p99 max mean stddev; do
    case "$metric" in
        min)    val=$STAT_MIN ;;
        p10)    val=$STAT_P10 ;;
        p50)    val=$STAT_P50 ;;
        p90)    val=$STAT_P90 ;;
        p99)    val=$STAT_P99 ;;
        max)    val=$STAT_MAX ;;
        mean)   val=$STAT_MEAN ;;
        stddev) val=$STAT_STDDEV ;;
    esac
    ns_str=$(fmt_ns "$val")
    ms_str=$(fmt_ms "$val")
    printf '  %-7s | %15s | %10s\n' "$metric" "$ns_str" "$ms_str"
done
echo "================================================================"

# ─── Optional report ─────────────────────────────────────────────────────────

if [[ -n "$REPORT_CONTEXT" ]]; then
    REPORT_DATE=$(date -u +%Y-%m-%d)
    REPORT_DIR="$REPO_ROOT/docs/analysis/reports"
    # If the caller already prefixed the context with an ISO date (e.g.
    # `2026-05-08-foo`), don't double it. Match `YYYY-MM-DD-...`.
    case "$REPORT_CONTEXT" in
        [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]-*)
            REPORT_PATH="$REPORT_DIR/perf-baseline-${REPORT_CONTEXT}.md"
            ;;
        *)
            REPORT_PATH="$REPORT_DIR/perf-baseline-${REPORT_DATE}-${REPORT_CONTEXT}.md"
            ;;
    esac

    if [[ ! -d "$REPORT_DIR" ]]; then
        echo "error: report directory does not exist: $REPORT_DIR" >&2
        exit 1
    fi

    # Baseline reports are append-only artefacts (see
    # docs/standards/infrastructure.md §"Reporting discipline"): re-baselines
    # land as fresh reports with a new context slug, never by overwriting an
    # existing one. Refuse to clobber so the discipline is enforced rather than
    # merely conventional. (The stats are already on stdout above, so nothing
    # is lost — only the file write is skipped.)
    if [[ -e "$REPORT_PATH" ]]; then
        echo "error: refusing to overwrite existing report: ${REPORT_PATH#"${REPO_ROOT}"/}" >&2
        echo "hint: baseline reports are append-only; pick a fresh --report=CONTEXT slug" >&2
        exit 1
    fi

    # Strip a leading `YYYY-MM-DD-` from the context for the title so we don't
    # render `2026-05-08 — 2026-05-08-foo` on dated contexts.
    case "$REPORT_CONTEXT" in
        [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]-*)
            REPORT_TITLE_TAIL=$(printf '%s' "$REPORT_CONTEXT" | cut -c12-)
            REPORT_DATE_HEAD=$(printf '%s' "$REPORT_CONTEXT" | cut -c1-10)
            ;;
        *)
            REPORT_TITLE_TAIL="$REPORT_CONTEXT"
            REPORT_DATE_HEAD="$REPORT_DATE"
            ;;
    esac

    {
        echo "# Boot-to-end perf baseline — ${REPORT_DATE_HEAD} — ${REPORT_TITLE_TAIL}"
        echo
        echo "Generated by \`tools/perf-harness.sh\` — multi-run aggregation of the kernel's"
        echo "\`boot-to-end elapsed = X ns\` emission (P10 from the [2026-05-06 Track D"
        echo "review](../reviews/code-reviews/2026-05-06-full-tree/track-d-performance.md))."
        echo
        echo "## Inputs"
        echo
        echo "| Field | Value |"
        echo "|-------|-------|"
        echo "| Run timestamp (UTC) | \`${START_ISO}\` |"
        echo "| Iterations requested | ${ITERATIONS} |"
        echo "| Iterations valid | ${VALID_COUNT} |"
        echo "| Iterations failed | ${FAIL_COUNT} |"
        echo "| Per-run timeout | ${TIMEOUT_S} s |"
        echo "| Build profile | ${PROFILE_LABEL} |"
        echo "| QEMU CPUs | $OBSERVED_CPUS |"
        echo "| Debug-console workload | ${CONSOLE_WORKLOAD} |"
        echo "| Kernel ELF | \`${ELF_REPORT_PATH}\` |"
        echo "| Kernel ELF SHA-256 | \`${KERNEL_SHA256}\` |"
        echo "| Git HEAD | \`${GIT_HEAD}\` on \`${GIT_BRANCH}\` |"
        echo "| Tracked worktree | ${GIT_TRACKED_STATE} |"
        echo "| Rust compiler | \`${RUST_VERSION}\` |"
        echo "| Active toolchain | \`${RUST_TOOLCHAIN}\` |"
        echo "| QEMU | \`${QEMU_VERSION}\` |"
        echo "| Host OS / release / machine | \`${HOST_UNAME}\` |"
        echo "| Wall-clock (full harness run) | ${WALL_S} s |"
        echo
        echo "## Methodology"
        echo
        echo "Each iteration invokes \`tools/run-qemu.sh\` under a per-run watchdog;"
        echo "QEMU emits the boot trace through to \`tyrne: all tasks complete\` plus"
        echo "the \`boot-to-end elapsed = X ns\` line, then keeps spinning. The watchdog"
        echo "kills the QEMU process after the per-run timeout (the kernel never"
        echo "exits on its own). The integer ns delta is parsed out of stdout."
        echo
        echo "Counter source: the kernel's \`now_ns()\` (\`hal::Timer\`) reads the EL1"
        echo "virtual generic-timer counter and converts to nanoseconds via the"
        echo "cached \`CNTFRQ_EL0\` frequency. The runner does not enable \`-icount\`."
        echo "QEMU virtual time follows host time while the VM runs. Translation"
        echo "and host scheduling can affect the samples. These measurements"
        echo "cannot predict timings on physical hardware."
        echo
        echo "Statistics are computed across the valid samples only. Percentile"
        echo "convention is *nearest-rank* (1-indexed; \`idx = ceil(p/100 * n)\`)."
        echo "Stddev is the population formula (\`n\` divisor) — descriptive."
        echo
        echo "**Note on p99 at small \`n\`.** Under nearest-rank, \`p99 = a[ceil(0.99 *"
        echo "n)]\`; for any \`n < 100\` the index rounds up to \`n\` and \`p99 == max\`"
        echo "by construction. The number is reported as-computed (matching p10 /"
        echo "p50 / p90's convention) but readers should not over-read it as a"
        echo "tail-latency signal at small \`n\`. At \`n = 100\`, rank 99 selects"
        echo "the second-highest sample. For \`n >= 100\`, the selected rank is"
        echo "below \`n\`; tied values can still equal the maximum. This rank"
        echo "transition alone establishes no statistical reliability. Interpret"
        echo "tail estimates with the sample count and measurement context."
        echo
        echo "## Metric — boot-to-end elapsed (nanoseconds)"
        echo
        echo "| Statistic | ns | ms |"
        echo "|-----------|---:|---:|"
        for metric in min p10 p50 p90 p99 max mean stddev; do
            case "$metric" in
                min)    val=$STAT_MIN ;;
                p10)    val=$STAT_P10 ;;
                p50)    val=$STAT_P50 ;;
                p90)    val=$STAT_P90 ;;
                p99)    val=$STAT_P99 ;;
                max)    val=$STAT_MAX ;;
                mean)   val=$STAT_MEAN ;;
                stddev) val=$STAT_STDDEV ;;
            esac
            ns_str=$(fmt_ns "$val")
            ms_str=$(fmt_ms "$val")
            printf '| %s | %s | %s |\n' "$metric" "$ns_str" "$ms_str"
        done
        echo
        echo "## Raw samples"
        echo
        echo "One ns value per line, in iteration order (NOT sorted):"
        echo
        echo '```text'  # markdownlint MD040: fenced blocks need a language tag
        for sample in "${SAMPLES[@]}"; do
            echo "$sample"
        done
        echo '```'
        if [[ "$FAIL_COUNT" -gt 0 ]]; then
            echo
            echo "_${FAIL_COUNT} iteration(s) produced no boot-to-end line within the"
            echo "${TIMEOUT_S} s per-run timeout; those iterations are excluded above._"
        fi
        echo
        echo "## Verdict"
        echo
        echo "Baseline only — no proposal under measurement. Cite the band above"
        echo "(p10 / p50 / p90) when comparing later changes against this snapshot."
        echo "Single-run boot-to-end claims in PR bodies should be replaced with a"
        echo "fresh harness run when a non-trivial perf-relevant change lands; see"
        echo "[\`docs/standards/infrastructure.md\`](../../standards/infrastructure.md)"
        echo "§\"Performance harness\"."
    } > "$REPORT_PATH"

    echo
    echo "report written: ${REPORT_PATH#"${REPO_ROOT}"/}"
fi

exit 0
