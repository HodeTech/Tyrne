// This file is injected only into the disposable compatibility guest.
macro_rules! exercise_current_el_svc {
    () => {
        // SAFETY: The expansion runs on CPU 0 in high EL1h with its
        // installed compatibility vectors and aligned private SP_EL1,
        // before cooperative dispatch. Safe Rust cannot raise this SVC.
        // Audit: UNSAFE-2026-0029.
        unsafe { tyrne_private_el1_svc() }
    };
}

/// Raise SVC zero from the current EL to exercise origin rejection.
///
/// # Safety
///
/// Call only on the primary in EL1h before cooperative dispatch, with
/// the compatibility vectors installed and exclusive aligned SP_EL1.
// SAFETY: The unique test symbol names the exact three instructions for
// the observer. No prologue may disturb the inherited EL1 stack, and
// only assembly can issue SVC. The vector owns the fatal path.
// Audit: UNSAFE-2026-0029.
#[unsafe(naked)]
#[unsafe(no_mangle)]
unsafe extern "C" fn tyrne_private_el1_svc() {
    core::arch::naked_asm!("mov x8, #4", "svc #0", "ret");
}
