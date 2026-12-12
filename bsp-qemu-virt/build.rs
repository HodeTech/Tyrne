//! Build script for `tyrne-bsp-qemu-virt`.
//!
//! Passes the linker script at the crate root to the linker with an absolute
//! path so resolution does not depend on the linker's working directory.
//! See `docs/decisions/0012-boot-flow-qemu-virt.md` for the memory layout the
//! linker script encodes.
//!
//! Also asserts the userland image (`userland/hello/hello.<profile>.bin`) that
//! `main.rs` embeds via `include_bytes!` exists, and re-runs when it changes —
//! it is produced by `tools/build-userland.sh` (ADR-0039), which must run
//! before `cargo kernel-build`.

#[path = "src/memory_layout.rs"]
mod memory_layout;

use memory_layout::{KERNEL_IMAGE_START, KERNEL_LINK_OFFSET, PMM_EXTENT_END, PMM_EXTENT_START};

fn main() {
    // Reject incompatible images before rustc expands competing modes.
    let enabled = |key: &str| std::env::var_os(format!("CARGO_FEATURE_{key}")).is_some();
    let irq = enabled("IRQ_CHECK");
    let preempt = enabled("PREEMPT");
    if (irq && preempt)
        || ((irq || preempt)
            && (enabled("PERF_BENCH") || enabled("MMU_RANGE_TEST") || enabled("SMP_BAD_TOKEN")))
    {
        println!("cargo::error=select one dedicated run mode (irq-check or preempt), without perf-bench, mmu-range-test or smp-bad-token");
        return;
    }

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR must be set by Cargo when running build scripts");

    for (symbol, value) in [
        ("KERNEL_IMAGE_PHYS_BASE", KERNEL_IMAGE_START as u64),
        ("KERNEL_HH_OFFSET", KERNEL_LINK_OFFSET),
        ("PMM_EXTENT_START", PMM_EXTENT_START as u64),
        ("PMM_EXTENT_END", PMM_EXTENT_END as u64),
    ] {
        println!("cargo:rustc-link-arg-bins=--defsym={symbol}={value:#x}");
    }
    println!("cargo:rustc-link-arg-bins=-T{manifest_dir}/linker.ld");
    println!("cargo:rerun-if-changed=linker.ld");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/memory_layout.rs");
    println!("cargo:rerun-if-changed=src/boot.s");
    println!("cargo:rerun-if-changed=src/secondary.s");
    println!("cargo:rerun-if-changed=src/vectors.s");
    println!("cargo:rerun-if-changed=src/run_vectors.s");
    println!("cargo:rerun-if-changed=src/ipc_users.s");

    if irq || preempt {
        // The run images carry their own trusted register-only programs.
        return;
    }

    // Userland image (ADR-0039 / T-027): `main.rs` embeds this via
    // `include_bytes!`. It is produced by `tools/build-userland.sh`
    // (cargo build -> rust-objcopy) — NOT by this build script (no nested
    // cargo). Fail loudly with the remedy if it is absent, rather than letting
    // `include_bytes!` emit an opaque "file not found".
    let profile = std::env::var("PROFILE").expect("Cargo must supply PROFILE");
    let flag = if profile == "release" {
        " --release"
    } else {
        ""
    };
    let image = format!("{manifest_dir}/../userland/hello/hello.{profile}.bin");
    println!("cargo:rerun-if-changed={image}");
    if !std::fs::metadata(&image).is_ok_and(|meta| meta.is_file() && meta.len() > 0) {
        println!("cargo::error=missing or empty {profile} userland image, run tools/build-userland.sh{flag}");
        return;
    }
    println!("cargo:rustc-env=TYRNE_HELLO_IMAGE={image}");
}
