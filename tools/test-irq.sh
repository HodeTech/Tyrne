#!/usr/bin/env bash
# Retain the input images and traces from a disposable clean HEAD build.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dest=${1:?usage: tools/test-irq.sh EVIDENCE_DIRECTORY}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$root"
python3 tools/qemu_source.py --export "$work/source"

normal_target=${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}
if command -v sha256sum >/dev/null 2>&1; then
    hash_file=(sha256sum)
else
    hash_file=(shasum -a 256)
fi
normal_images() {
    local path
    for path in "$normal_target"/aarch64-unknown-none/{debug,release}/tyrne-bsp-qemu-virt \
        userland/hello/hello{,.debug,.release}.bin; do
        if [[ -f $path ]]; then "${hash_file[@]}" "$path" || return; else printf 'Absent %s\n' "$path"; fi
    done
}
before=$(normal_images)
(
cd "$work/source"
export CARGO_TARGET_DIR="$work/target"
for profile in debug release; do
    flags=()
    if [[ $profile == release ]]; then flags+=(--release); fi
    for console in off on; do
        features=irq-check
        observer=()
        if [[ $console == on ]]; then
            features+=,debug-console
            observer+=(--debug-console)
        fi
        cargo clippy --target aarch64-unknown-none -p tyrne-bsp-qemu-virt \
            --features "$features" ${flags[@]+"${flags[@]}"} -- -D warnings
        cargo kernel-build --features "$features" ${flags[@]+"${flags[@]}"}
        elf="$dest/$profile-$console.elf"
        cp "$CARGO_TARGET_DIR/aarch64-unknown-none/$profile/tyrne-bsp-qemu-virt" "$elf"
        python3 tools/check-svc-fp-state.py "$elf"
        for n in 1 2 3 4; do
            opts=()
            if [[ $profile-$console-$n == debug-off-1 ]]; then opts+=(--controls); fi
            python3 tools/check-irq.py --smp "$n" --timeout 60 ${observer[@]+"${observer[@]}"} \
                ${opts[@]+"${opts[@]}"} "$elf" 2>&1 | tee "$dest/$profile-$console-$n.log"
        done
        if [[ $console == off ]]; then
            for probe in timer daif; do
                python3 tools/check-irq.py --smp 1 --timeout 60 --controls --privilege "$probe" "$elf" \
                    2>&1 | tee "$dest/$profile-$probe.log"
            done
        fi
    done
done
)
after=$(normal_images)
if [[ $before != "$after" ]]; then
    printf '%s\n' 'Normal debug/release ELF or userland image changed during IRQ qualification' >&2
    exit 1
fi
printf '%s\n' 'PASS: normal debug/release ELF and userland image fingerprints match'
