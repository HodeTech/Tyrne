//! Fatal compatibility-vector handlers. The cooperative image runs
//! masked. ADR-0052 IRQ qualification installs separate complete vectors.

/// Class encoding passed by the unhandled-trampoline to [`panic_entry`].
///
/// The asm trampolines pass a small integer constant rather than
/// decoding the exception class fully — the goal is to surface
/// "something hit an unhandled vector" loudly, not to provide rich
/// diagnostics in v1.
#[repr(u64)]
enum PanicClass {
    /// Sync/FIQ/SError on any mode — generic "unhandled exception".
    Generic = 0,
    /// IRQ on a masked compatibility path. EL1 uses `SPSel = 1` and the v1 EL0 frame masks
    /// IRQ delivery. These unhandled paths enter the kernel panic handler.
    UnhandledIrqMode = 1,
}

impl PanicClass {
    fn from_u64(raw: u64) -> Self {
        // Class id 1 is the only non-default; everything else (0 or
        // any unexpected value) maps to `Generic`. Unexpected values
        // are themselves a corruption signal and the raw class id is
        // preserved in the panic message at the call site.
        if raw == 1 {
            Self::UnhandledIrqMode
        } else {
            Self::Generic
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Generic => "unhandled-class exception",
            Self::UnhandledIrqMode => "IRQ taken in masked compatibility mode",
        }
    }
}

/// Panic entry point for unhandled exception classes.
///
/// Called by the unhandled-class trampolines with a small integer
/// `class` and the value of `ESR_EL1` at exception-entry time.
/// Diverges into [`panic!`] — the panic handler in `main.rs` writes
/// a marker line to the Pl011 console and halts.
///
/// # Safety
///
/// Called only from the compatibility vectors. `class` is a small integer
/// constant set by the trampoline; `esr` is the raw `ESR_EL1` value.
/// The function is `-> !` so the trampoline's post-`bl` code never
/// runs (the `wfe; b 1b` halt loop in the trampoline is defensive
/// against an over-eager linker).
///
/// **Why `unsafe` is required:** `extern "C"` ABI for asm callers.
/// **Invariants upheld:** the function does not return; it does not
/// touch `GIC` or any kernel statics that may be in inconsistent
/// state (a sync exception during `cap_take`, say, leaves the cap
/// table mid-transition; the panic handler does not trust that
/// state). **Rejected alternatives:** decoding `ESR_EL1` into a
/// Rust enum here would add complexity without changing the v1
/// behaviour (always panic). Future work may decode for richer
/// diagnostics.
///
/// Audit: UNSAFE-2026-0020.
#[unsafe(no_mangle)]
#[allow(
    clippy::panic,
    reason = "deliberate fatal abort for an unhandled exception class; existing BSP fault policy"
)]
pub unsafe extern "C" fn panic_entry(class: u64, esr: u64) -> ! {
    crate::cpu::mask_fatal();
    let class_str = PanicClass::from_u64(class).as_str();
    panic!("tyrne: {class_str}; ESR_EL1 = {esr:#018x}; class id = {class}",);
}
