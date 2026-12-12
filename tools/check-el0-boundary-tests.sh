#!/usr/bin/env bash
# Run and require the named host rejection checks behind the EL0 smoke.
set -euo pipefail
[[ $# -eq 0 ]] || { echo "Usage: tools/check-el0-boundary-tests.sh" >&2; exit 2; }
cd "$(dirname "$0")/.."
GATE_LOG="$(mktemp "${TMPDIR:-/tmp}/tyrne-el0-boundary.XXXXXX")"
trap 'rm -f "$GATE_LOG"' EXIT

TESTS=(
    syscall::dispatch::tests::console_write_out_of_range_buffer_faults_without_output
    syscall::dispatch::tests::console_write_cap_ok_but_non_user_page_emits_nothing
    syscall::dispatch::tests::console_write_multipage_second_page_unmapped_emits_nothing
    ipc::tests::send_with_dropped_cap_handle_returns_stale_handle
)
cargo test -p tyrne-kernel --features debug-console --lib -- --exact --color never "${TESTS[@]}" | tee "$GATE_LOG"
for name in "${TESTS[@]}"; do
    if ! grep -Fxq "test $name ... ok" "$GATE_LOG"; then
        echo "FAIL: required EL0 boundary host test did not pass: $name" >&2
        exit 1
    fi
done
echo "PASS: all named EL0 boundary host tests executed"
