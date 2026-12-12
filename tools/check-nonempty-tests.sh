#!/usr/bin/env bash
# Require a positive libtest pass count while retaining the command's output.
set -euo pipefail

if [[ $# -eq 0 ]]; then
    echo 'Usage: check-nonempty-tests.sh cargo <test command and options>' >&2
    exit 2
fi

if "$@" -- --color never | awk '
    { print }
    /^test result: ok\. [1-9][0-9]* passed;/ { passed = 1 }
    END {
        if (!passed) exit 1
    }
'; then
    exit 0
else
    statuses=("${PIPESTATUS[@]}")
    if [[ ${statuses[0]} -ne 0 ]]; then
        exit "${statuses[0]}"
    fi
    echo 'FAIL: test command produced no passing tests' >&2
    exit "${statuses[1]}"
fi
