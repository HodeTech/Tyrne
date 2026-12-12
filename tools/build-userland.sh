#!/usr/bin/env bash
# Build the Tyrne userland program(s) and strip to raw flat binaries (ADR-0039).
#
# Produces userland/hello/hello.{debug,release}.bin (git-ignored via the repo's `*.bin` rule)
# by compiling the `tyrne-userland-hello` crate for aarch64-unknown-none and
# stripping it with `rust-objcopy -O binary` from the pinned `llvm-tools-preview`
# component (NO Cargo dependency — keeps the K3-8 cargo-vet flag unfired).
#
# Must run BEFORE `cargo kernel-build`: the BSP embeds the .bin via
# `include_bytes!`, and its build.rs panics if the .bin is absent. `tools/smoke.sh`
# and the CI kernel-build job both run this first.
#
# Usage:
#   tools/build-userland.sh            — debug profile (matches a debug kernel)
#   tools/build-userland.sh --release  — release profile (matches --release kernel)
set -euo pipefail

PROFILE="debug"
case "${1:-}" in
    --release) PROFILE="release"; shift ;;
    "") ;;
    -h|--help) sed -n '2,/^set -/p' "$0" | sed 's/^# \{0,1\}//;/^set -/d' >&2; exit 0 ;;
    *) echo "error: unknown argument: $1 (usage: $0 [--release])" >&2; exit 2 ;;
esac

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# Select the same artifact location for Cargo and objcopy.
TARGET_DIR="${CARGO_TARGET_DIR:-${CARGO_BUILD_TARGET_DIR:-target}}"
BIN="userland/hello/hello.$PROFILE.bin"
mkdir -p userland/hello/.tmp
tmp=$(mktemp -d "$ROOT/userland/hello/.tmp/image.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
# Invalidate the previous profile artifact if this conversion fails. Cargo
# copies the linked ELF into a private directory while holding its build lock.
# Another same-profile build can then reuse the public Cargo path safely.
rm -f "$BIN"
BUILD=(cargo build --locked -p tyrne-userland-hello --target aarch64-unknown-none
    --target-dir "$TARGET_DIR" -Z unstable-options --artifact-dir "$tmp")
if [[ "$PROFILE" == "release" ]]; then
    BUILD+=(--release)
fi
echo "build-userland: building aarch64-unknown-none hello ($PROFILE) in $TARGET_DIR" >&2
"${BUILD[@]}"

# Resolve rust-objcopy from the active toolchain's llvm-tools (no Cargo dep).
# Resolve rust-objcopy deterministically: target-libdir is
# .../rustlib/<host>/lib, whose sibling bin/ holds the llvm-tools binaries.
# Fall back to a sysroot search for unusual layouts.
OBJCOPY="$(rustc --print target-libdir)/../bin/rust-objcopy"
if [[ ! -x "$OBJCOPY" ]]; then
    OBJCOPY="$(find "$(rustc --print sysroot)" -type f -name 'rust-objcopy' 2>/dev/null | head -n1)"
fi
if [[ -z "$OBJCOPY" || ! -x "$OBJCOPY" ]]; then
    echo "error: rust-objcopy not found in the active toolchain" >&2
    echo "       install the llvm-tools-preview component (pinned in rust-toolchain.toml):" >&2
    echo "       rustup component add llvm-tools-preview" >&2
    exit 1
fi

ELF="$tmp/hello"
if [[ ! -f "$ELF" ]]; then
    echo "error: expected userland ELF not found at $ELF" >&2
    exit 1
fi

# Publish complete files by same-directory rename. The BSP selects only
# the profile-specific path. Keep the historical raw image for inspection.
"$OBJCOPY" -O binary "$ELF" "$tmp/image.bin"
test -s "$tmp/image.bin"
size=$(wc -c < "$tmp/image.bin" | tr -d ' ')
cp "$tmp/image.bin" "$tmp/hello.bin"
mv -f "$tmp/image.bin" "$BIN"
mv -f "$tmp/hello.bin" userland/hello/hello.bin
echo "build-userland: wrote $BIN ($size bytes)" >&2
