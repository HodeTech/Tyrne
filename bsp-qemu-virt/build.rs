//! Build script for `tyrne-bsp-qemu-virt`.
//!
//! Passes the linker script at the crate root to the linker with an absolute
//! path so resolution does not depend on the linker's working directory.
//! See `docs/decisions/0012-boot-flow-qemu-virt.md` for the memory layout the
//! linker script encodes.
//!
//! Also checks the profile of `userland/hello/hello.<profile>.bin` and
//! snapshots it for `main.rs` to embed via `include_bytes!`. The image comes
//! from `tools/build-userland.sh` (ADR-0039), which must run before `cargo kernel-build`.

#[path = "src/memory_layout.rs"]
mod memory_layout;

use memory_layout::{KERNEL_IMAGE_START, KERNEL_LINK_OFFSET, PMM_EXTENT_END, PMM_EXTENT_START};
use std::io::Read;

const HELLO_PAGE_BYTES: usize = 4096; // Keep in sync with the userland linker assertion.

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

    // Keep these markers in sync with the userspace linker configuration.
    let profile = std::env::var("PROFILE").expect("Cargo must supply PROFILE");
    let (tag, flag) = match profile.as_str() {
        "debug" => (b"TYRD", ""),
        "release" => (b"TYRR", " --release"),
        _ => panic!("Cargo must supply the debug or release profile"),
    };
    let image = format!("{manifest_dir}/../userland/hello/hello.{profile}.bin");
    println!("cargo:rerun-if-changed={image}");
    let mut bytes = Vec::with_capacity(HELLO_PAGE_BYTES + 1);
    let loaded = std::fs::File::open(&image).and_then(|file| {
        file.take((HELLO_PAGE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
    });
    if loaded.is_err() || bytes.is_empty() {
        println!("cargo::error=missing or empty {profile} userland image, run tools/build-userland.sh{flag}");
        return;
    }
    if bytes.len() <= tag.len() || bytes.len() > HELLO_PAGE_BYTES || !bytes.ends_with(tag) {
        println!("cargo::error=invalid {profile} userland image (size or linker profile tag), run tools/build-userland.sh{flag}");
        return;
    }

    // Embed the bytes just checked rather than reopening a public path that
    // another conversion may replace between the build script and rustc.
    let out_dir = std::env::var("OUT_DIR").expect("Cargo must supply OUT_DIR");
    let snapshot = format!("{out_dir}/hello.bin");
    std::fs::write(&snapshot, bytes).expect("write validated userland snapshot");
    println!("cargo:rustc-env=TYRNE_HELLO_IMAGE={snapshot}");
}
