//! # tyrne-user
//!
//! Safe userspace wrappers over the Tyrne EL0 syscall ABI. This crate is what a
//! userspace program (e.g. [`tyrne-userland-hello`](https://github.com/HodeTech/Tyrne/tree/main/userland/hello)) links against to invoke
//! syscalls without writing its own `unsafe` inline assembly.
//!
//! Each wrapper packs the [ADR-0030][adr-0030] register convention (`x8` =
//! number, `x0`–`x5` = arguments; `x0` = status, `x1`–`x7` = payload) around a
//! single `svc #0`, the [ADR-0031][adr-0031] trap instruction. The `unsafe`
//! surface is confined to the `svc` shims here; callers stay in safe Rust.
//!
//! The crate is `#![no_std]` and carries **no dependency on the kernel** — the
//! syscall numbers are restated here per [ADR-0031][adr-0031] (the contract is
//! the ABI, not a shared type). The host-side authority is
//! `tyrne_kernel::syscall::abi::SyscallNumber::as_u64`; if these drift, the
//! kernel's ABI host tests and this crate's numbers must be reconciled.
//!
//! [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md
//! [adr-0031]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0031-initial-syscall-set.md

#![no_std]

// The `svc` shims run only at Tyrne EL0 on bare-metal aarch64. Host tooling
// (`cargo check --workspace`, Miri) must select the stubs even on ARM hosts:
// their OS syscall ABI is not Tyrne's. The host stubs are never executed here.
// Keep in sync with ../hello/build.rs, ../hello/src/main.rs and bsp-qemu-virt/src/main.rs's bare-metal gate.
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
use core::arch::asm;

/// `task_exit` syscall number (`x8`), per [ADR-0031][adr-0031]. Restated
/// userspace-side; the kernel authority is `SyscallNumber::TaskExit as 4`.
///
/// [adr-0031]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0031-initial-syscall-set.md
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
const SYS_TASK_EXIT: u64 = 4;

/// `console_write` syscall number (`x8`), per [ADR-0031][adr-0031].
/// A kernel with the `debug-console` feature disabled returns
/// `BadSyscallNumber` for this number.
///
/// [adr-0031]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0031-initial-syscall-set.md
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
const SYS_CONSOLE_WRITE: u64 = 5;

/// Packed capability handle in the running task's own table.
#[repr(transparent)]
#[derive(Copy, Clone, Eq, PartialEq)]
pub struct CapWord(u64);

impl core::fmt::Debug for CapWord {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("CapWord(..)")
    }
}

impl CapWord {
    /// Wrap an ABI capability word. The kernel validates it on use.
    #[must_use]
    pub const fn from_raw(word: u64) -> Self {
        Self(word)
    }

    /// Get the unchanged word for ABI interoperation.
    #[inline]
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// The capability word the first userspace task ([`tyrne-userland-hello`](https://github.com/HodeTech/Tyrne/tree/main/userland/hello)) names
/// for its debug console — the **T-027 ↔ T-028 interface** (per
/// [ADR-0039][adr-0039]). It is the packed handle of the **root** capability of
/// a freshly created table: index `0`, generation `0`, so the ABI packing
/// `(generation << 16) | index` yields `0`. When the kernel enables `debug-console`, it seeds the task's `DebugConsole` capability so it resolves to this handle
/// (`insert_root` into a fresh table yields index 0 / generation 0). Defined
/// once here; not duplicated by value across the program and the seeding site.
///
/// [adr-0039]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0039-userland-build-pipeline.md
pub const HELLO_CONSOLE_CAP: CapWord = CapWord::from_raw(0);

/// A syscall rejection: the non-zero kernel status word returned in `x0`. `0`
/// means success and is never wrapped in this type (the wrappers return `Ok`).
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct SyscallError(
    /// The raw kernel status word (`x0`); the low/high blocks encode the
    /// kernel's `SyscallError` taxonomy ([ADR-0030][adr-0030]).
    ///
    /// [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md
    pub u64,
);

/// Classification of a syscall rejection.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum SyscallErrorKind {
    /// The kernel does not expose the requested syscall number.
    BadSyscallNumber,
    /// A syscall argument is structurally invalid.
    BadArgument,
    /// A user-memory range was rejected.
    FaultAddress,
    /// Task control had no complete current-task binding.
    NoCurrentTask,
    /// The operation failed a capability-table check.
    Capability(CapabilityErrorKind),
    /// An IPC operation was rejected.
    Ipc(IpcErrorKind),
    /// The status is reserved or unrecognized by these bindings.
    Unknown,
}

/// Capability-table error codes returned by a syscall.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum CapabilityErrorKind {
    /// No capability slot is available.
    CapsExhausted,
    /// The handle is invalid or stale.
    InvalidHandle,
    /// The requested operation would widen rights.
    WidenedRights,
    /// The required right is absent.
    InsufficientRights,
    /// The derivation limit was reached.
    DerivationTooDeep,
    /// The capability still has derived children.
    HasChildren,
    /// The capability names the wrong kind of object.
    WrongKind,
    /// The capability block contains an unrecognized offset.
    Unknown,
}

/// IPC error codes returned by a syscall.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum IpcErrorKind {
    /// A referenced handle or object is stale.
    StaleHandle,
    /// The operation requires a different object kind.
    WrongObjectKind,
    /// The required IPC right is absent.
    MissingRight,
    /// The endpoint queue is already occupied.
    QueueFull,
    /// The transferred capability failed validation.
    InvalidTransferCap,
    /// The receiver has no slot for the transferred capability.
    ReceiverTableFull,
    /// A resumed receive still has no completed message.
    PendingAfterResume,
    /// The IPC block contains an unrecognized offset.
    Unknown,
}

// Wire values specified in ADR-0030 and pinned by kernel/src/syscall/error.rs.
const CAP_STATUS_BASE: u64 = 0x100;
const IPC_STATUS_BASE: u64 = 0x200;
const STATUS_OFFSET_MASK: u64 = 0xff;

impl SyscallError {
    /// Get the full kernel status, including any unknown bits.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Decode the status without losing the original word.
    #[must_use]
    pub const fn kind(self) -> SyscallErrorKind {
        let offset = self.0 & STATUS_OFFSET_MASK;
        match self.0 & !STATUS_OFFSET_MASK {
            0 => match offset {
                1 => SyscallErrorKind::BadSyscallNumber,
                2 => SyscallErrorKind::BadArgument,
                3 => SyscallErrorKind::FaultAddress,
                4 => SyscallErrorKind::NoCurrentTask,
                _ => SyscallErrorKind::Unknown,
            },
            CAP_STATUS_BASE if offset != 0 => SyscallErrorKind::Capability(match offset {
                1 => CapabilityErrorKind::CapsExhausted,
                2 => CapabilityErrorKind::InvalidHandle,
                3 => CapabilityErrorKind::WidenedRights,
                4 => CapabilityErrorKind::InsufficientRights,
                5 => CapabilityErrorKind::DerivationTooDeep,
                6 => CapabilityErrorKind::HasChildren,
                7 => CapabilityErrorKind::WrongKind,
                _ => CapabilityErrorKind::Unknown,
            }),
            IPC_STATUS_BASE if offset != 0 => SyscallErrorKind::Ipc(match offset {
                1 => IpcErrorKind::StaleHandle,
                2 => IpcErrorKind::WrongObjectKind,
                3 => IpcErrorKind::MissingRight,
                4 => IpcErrorKind::QueueFull,
                5 => IpcErrorKind::InvalidTransferCap,
                6 => IpcErrorKind::ReceiverTableFull,
                7 => IpcErrorKind::PendingAfterResume,
                _ => IpcErrorKind::Unknown,
            }),
            _ => SyscallErrorKind::Unknown,
        }
    }
}

/// Write `buf` to the debug console named by the capability word `cap`.
///
/// Requests may contain at most 4,096 bytes. A successful call returns
/// `Ok(buf.len())` and physical console delivery is best effort. A rejected
/// request returns the kernel status before any submission. The capability
/// belongs to the caller's own table, for example [`HELLO_CONSOLE_CAP`].
///
/// # Errors
///
/// Returns [`SyscallError`] wrapping the non-zero `x0` status when the kernel
/// rejects the call.
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
#[allow(
    clippy::cast_possible_truncation,
    reason = "the returned byte count is <= buf.len() <= usize::MAX; the u64 -> usize \
              cast is lossless on every supported (64-bit) target"
)]
pub fn console_write(cap: CapWord, buf: &[u8]) -> Result<usize, SyscallError> {
    let status: u64;
    let written: u64;
    // SAFETY: `svc #0` is the EL0→EL1 syscall trap. We load the ABI registers
    // exactly per ADR-0030 — x8 = the console_write number, x0 = the capability
    // word, x1 = the buffer base pointer, x2 = the length — and read back
    // x0 = status and x1 = the accepted byte count. The kernel dispatcher is
    // panic-free and, post-gate-#1 (T-025), translates [x1, x1+x2) through the
    // caller's own address space requiring USER, copying at most `buf.len()`
    // bytes; it never writes through these pointers and never touches userspace
    // memory outside `buf`. `buf` is only read (a shared borrow). x2..x7 are
    // marked clobbered: the kernel overwrites x2 with payload word 1 and can
    // overwrite the remaining payload registers. No flags or stack state are
    // relied upon across the trap. Safe Rust cannot issue a supervisor call.
    // Audit: UNSAFE-2026-0033.
    unsafe {
        asm!(
            "svc #0",
            in("x8") SYS_CONSOLE_WRITE,
            inout("x0") cap.raw() => status,
            inout("x1") buf.as_ptr() as u64 => written,
            inout("x2") buf.len() as u64 => _,
            lateout("x3") _,
            lateout("x4") _,
            lateout("x5") _,
            lateout("x6") _,
            lateout("x7") _,
        );
    }
    if status == 0 {
        Ok(written as usize)
    } else {
        Err(SyscallError(status))
    }
}

// Host stub for `console_write` (see the crate-level note): aarch64-EL0-only;
// the host build exists solely so `cargo check --workspace` / Miri can compile
// the crate. Never run on the host. `#[doc(hidden)]` keeps it out of rustdoc.
#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
#[doc(hidden)]
pub fn console_write(_cap: CapWord, _buf: &[u8]) -> Result<usize, SyscallError> {
    unimplemented!("tyrne-user runs only at aarch64 EL0")
}

/// Terminate the current task with exit `code`. Does not return — the kernel
/// removes the task from the scheduler and never re-enters it.
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
pub fn task_exit(code: u64) -> ! {
    // SAFETY: `svc #0` with x8 = the task_exit number and x0 = the exit code.
    // task_exit acts on the caller's own task identity (no capability), and the
    // bound kernel path terminates. The unconditional branch also prevents
    // fallthrough on an unexpected error return. No Rust call expresses
    // this trap ABI. Audit: UNSAFE-2026-0033.
    unsafe {
        asm!(
            "svc #0",
            "2: b 2b",
            in("x8") SYS_TASK_EXIT,
            in("x0") code,
            options(noreturn),
        );
    }
}

// Host stub for `task_exit` (see the crate-level note): aarch64-EL0-only.
#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
#[doc(hidden)]
pub fn task_exit(_code: u64) -> ! {
    unimplemented!("tyrne-user runs only at aarch64 EL0")
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::{CapWord, CapabilityErrorKind, IpcErrorKind, SyscallError, SyscallErrorKind};

    #[test]
    fn cap_word_has_the_wire_layout_and_preserves_raw_bits() {
        assert_eq!(core::mem::size_of::<CapWord>(), core::mem::size_of::<u64>());
        assert_eq!(
            core::mem::align_of::<CapWord>(),
            core::mem::align_of::<u64>()
        );
        assert_eq!(super::HELLO_CONSOLE_CAP.raw(), 0);
        assert_eq!(CapWord::from_raw(u64::MAX).raw(), u64::MAX);
    }

    #[test]
    fn cap_word_debug_redacts_the_handle() {
        assert_eq!(
            std::format!("{:?}", CapWord::from_raw(0x1234)),
            "CapWord(..)"
        );
    }

    #[test]
    fn classifies_stable_top_level_statuses() {
        for (status, expected) in [
            (1, SyscallErrorKind::BadSyscallNumber),
            (2, SyscallErrorKind::BadArgument),
            (3, SyscallErrorKind::FaultAddress),
            (4, SyscallErrorKind::NoCurrentTask),
        ] {
            assert_eq!(SyscallError(status).kind(), expected);
        }
    }

    #[test]
    fn classifies_every_capability_status() {
        for (status, kind) in [
            (0x101, CapabilityErrorKind::CapsExhausted),
            (0x102, CapabilityErrorKind::InvalidHandle),
            (0x103, CapabilityErrorKind::WidenedRights),
            (0x104, CapabilityErrorKind::InsufficientRights),
            (0x105, CapabilityErrorKind::DerivationTooDeep),
            (0x106, CapabilityErrorKind::HasChildren),
            (0x107, CapabilityErrorKind::WrongKind),
            (0x1ff, CapabilityErrorKind::Unknown),
        ] {
            assert_eq!(
                SyscallError(status).kind(),
                SyscallErrorKind::Capability(kind)
            );
        }
    }

    #[test]
    fn classifies_every_ipc_status() {
        for (status, kind) in [
            (0x201, IpcErrorKind::StaleHandle),
            (0x202, IpcErrorKind::WrongObjectKind),
            (0x203, IpcErrorKind::MissingRight),
            (0x204, IpcErrorKind::QueueFull),
            (0x205, IpcErrorKind::InvalidTransferCap),
            (0x206, IpcErrorKind::ReceiverTableFull),
            (0x207, IpcErrorKind::PendingAfterResume),
            (0x2ff, IpcErrorKind::Unknown),
        ] {
            assert_eq!(SyscallError(status).kind(), SyscallErrorKind::Ipc(kind));
        }
    }

    #[test]
    fn reserved_and_unknown_statuses_keep_the_full_word() {
        for status in [0, 0x100, 0x200, 0x301, 0x1_0102, u64::MAX] {
            let error = SyscallError(status);
            assert_eq!(error.raw(), status);
            assert_eq!(error.kind(), SyscallErrorKind::Unknown);
        }
    }
}
