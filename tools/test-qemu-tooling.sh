#!/usr/bin/env bash
# Regression checks for QEMU argument parsing; no real guest or build required.
# Run from any directory: tools/test-qemu-tooling.sh.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"
PROBE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/tyrne-qemu-args.XXXXXX")"
trap 'rm -rf "$PROBE_DIR"' EXIT
mkdir "$PROBE_DIR/bin"
ELF="$PROBE_DIR/kernel image.elf"
touch "$ELF"
cat > "$PROBE_DIR/bin/qemu-system-aarch64" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$@" > "$QEMU_TEST_ARGS"
if [[ "${QEMU_TEST_GREETING:-0}" == 1 ]]; then
    printf '%s\n' 'hello from userspace'
fi
printf '%s\n' 'tyrne: userspace task exited' 'tyrne: all tasks complete'
if [[ " $* " == *" -smp 1 "* && " $* " == *" -no-reboot "* && " $* " != *" -qmp "* ]]; then exec sleep 4; fi
STUB
chmod +x "$PROBE_DIR/bin/qemu-system-aarch64"
export PATH="$PROBE_DIR/bin:$PATH"
export TMPDIR="$PROBE_DIR"
export QEMU_TEST_ARGS="$PROBE_DIR/argv"
unset QEMU_SMP
CASES=0

check_run() {
    local expected_rc="$1"
    shift
    local rc=0
    rm -f "$QEMU_TEST_ARGS"
    "$@" > "$PROBE_DIR/output" 2>&1 || rc=$?
    if [[ "$rc" -ne "$expected_rc" ]]; then
        cat "$PROBE_DIR/output" >&2
        printf 'FAIL: expected exit %s, got %s: %s\n' "$expected_rc" "$rc" "$*" >&2
        exit 1
    fi
    if grep -q 'unbound variable' "$PROBE_DIR/output"; then
        echo "FAIL: shell internals leaked into argument diagnostics" >&2
        exit 1
    fi
    if [[ "$expected_rc" -eq 2 ]]; then
        grep -q '^error:' "$PROBE_DIR/output"
        grep -q 'Usage:' "$PROBE_DIR/output"
        [[ ! -f "$QEMU_TEST_ARGS" ]]
    fi
    CASES=$((CASES + 1))
}

check_smp() {
    local expected="$1"
    shift
    local rc=0
    # A stub has no QMP greeting. Require the real observer to fail closed
    # while we independently inspect its argv.
    if [[ "$expected" != 1 && " $* " == *" tools/smoke.sh "* ]]; then rc=1; fi
    if [[ "$expected" == 1 && " $* " == *" tools/smoke.sh "* ]]; then
        check_run "$rc" "$@" --timeout 1
        grep -Fxq -- -no-reboot "$QEMU_TEST_ARGS"
    else
        check_run "$rc" "$@"
        if [[ "$rc" == 1 ]]; then
            grep -Eq 'early emulator exit|Expecting value|QMP greeting' "$PROBE_DIR/output"
        fi
    fi
    local actual
    actual="$(awk '$0 == "-smp" { getline; print; exit }' "$QEMU_TEST_ARGS")"
    [[ "$actual" == "$expected" ]] || {
        printf 'FAIL: expected -smp %s, got %s\n' "$expected" "$actual" >&2
        exit 1
    }
    if [[ "$expected" != 1 ]]; then
        grep -Fxq 'virt,gic-version=2,virtualization=off,secure=off' "$QEMU_TEST_ARGS"
        grep -Fxq 'tcg' "$QEMU_TEST_ARGS"
    fi
    # The explicit path contains spaces and must remain one argv element.
    [[ "$(tail -n 1 "$QEMU_TEST_ARGS")" == "$ELF" ]]
}

for script in tools/run-qemu.sh tools/smoke.sh; do
    check_smp 1 "$script" "$ELF"
    check_smp 3 env QEMU_SMP=3 "$script" "$ELF"
    check_smp 2 env QEMU_SMP=3 "$script" --smp 2 "$ELF"
    check_smp 2 env QEMU_SMP=invalid "$script" --smp 2 "$ELF"
    check_smp 4 "$script" "$ELF" --smp 4
    check_smp 2 "$script" --smp 3 --smp 2 "$ELF"
    for invalid in 0 5 10 01 abc -1 1.5 '' '2 3' '2;exit'; do
        check_run 2 "$script" --smp "$invalid" "$ELF"
        check_run 2 env QEMU_SMP="$invalid" "$script" "$ELF"
    done
    check_run 2 "$script" --smp
    grep -q -- '--smp requires a value' "$PROBE_DIR/output"
    check_run 2 "$script" --smp --release "$ELF"
    check_run 2 "$script" --unknown
    check_run 2 "$script" "$ELF" "$ELF"
    check_run 0 env QEMU_SMP=invalid "$script" --help
    grep -q 'QEMU_SMP' "$PROBE_DIR/output"
done

check_run 2 tools/smoke.sh --expect-sha256 bogus "$ELF"
check_run 1 tools/smoke.sh --expect-sha256 "$(printf '%064d' 0)" "$ELF"
grep -Fq 'FAIL: ELF SHA-256 mismatch' "$PROBE_DIR/output"
[[ ! -f "$QEMU_TEST_ARGS" ]]
check_run 2 tools/smoke.sh --timeout
grep -q -- '--timeout requires a value' "$PROBE_DIR/output"
for invalid in 0 abc -1 1.5 '' --int; do
    check_run 2 tools/smoke.sh --timeout "$invalid" "$ELF"
    grep -q -- '--timeout' "$PROBE_DIR/output"
done
check_smp 2 tools/smoke.sh --smp 2 --int "$ELF"
grep -Fxq int,unimp "$QEMU_TEST_ARGS"
check_smp 1 tools/smoke.sh --timeout 1 --int "$ELF"
check_smp 1 env QEMU_TEST_GREETING=1 tools/smoke.sh --release --debug-console "$ELF"
check_smp 1 tools/run-qemu.sh --release --int-log "$ELF"
ALT_TARGET="$PROBE_DIR/target with spaces"
ALT_ELF="$ALT_TARGET/aarch64-unknown-none/debug/tyrne-bsp-qemu-virt"
mkdir -p "$(dirname "$ALT_ELF")"
touch "$ALT_ELF"
check_run 0 env CARGO_TARGET_DIR="$ALT_TARGET" tools/run-qemu.sh
[[ "$(tail -n 1 "$QEMU_TEST_ARGS")" == "$ALT_ELF" ]]
check_run 0 env -u CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR="$ALT_TARGET" tools/run-qemu.sh
[[ "$(tail -n 1 "$QEMU_TEST_ARGS")" == "$ALT_ELF" ]]
printf 'PASS: %s QEMU tooling argument cases (stubbed QEMU; no SMP claim)\n' "$CASES"
