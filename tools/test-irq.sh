#!/usr/bin/env bash
# Run from the repository root. Retain both the exact input images and traces.
set -euo pipefail
dest=${1:?usage: tools/test-irq.sh EVIDENCE_DIRECTORY}
mkdir -p "$dest"
target="${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}"
for profile in debug release; do
    flags=()
    if [[ $profile == release ]]; then flags+=(--release); fi
    tools/build-userland.sh ${flags[@]+"${flags[@]}"}
    for console in off on; do
        features=irq-check
        observer=()
        if [[ $console == on ]]; then
            features+=,debug-console
            observer+=(--debug-console)
        fi
        cargo clippy --target aarch64-unknown-none -p tyrne-bsp-qemu-virt \
            --features "$features" ${flags[@]+"${flags[@]}"} -- -D warnings
        cargo kernel-build --target-dir "$target" --features "$features" ${flags[@]+"${flags[@]}"}
        elf="$dest/$profile-$console.elf"
        cp "$target/aarch64-unknown-none/$profile/tyrne-bsp-qemu-virt" "$elf"
        python3 tools/check-svc-fp-state.py "$elf"
        for n in 1 2 4; do
            opts=()
            if [[ $profile-$console-$n == debug-off-1 ]]; then opts+=(--controls); fi
            python3 tools/check-irq.py --smp "$n" --timeout 60 ${observer[@]+"${observer[@]}"} \
                ${opts[@]+"${opts[@]}"} "$elf" 2>&1 | tee "$dest/$profile-$console-$n.log"
        done
        if [[ $console == off ]]; then
            for probe in timer daif; do
                python3 tools/check-irq.py --smp 1 --timeout 60 --privilege "$probe" "$elf" \
                    2>&1 | tee "$dest/$profile-$probe.log"
            done
        fi
    done
done
