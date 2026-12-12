//! The userspace-facing syscall error space, [`SyscallError`].
//!
//! Per [ADR-0030][adr-0030], a syscall returns a **status word** in `x0`: `0`
//! means `Ok` (the payload registers carry the result), any non-zero value is
//! a stable [`SyscallError`] discriminant. `SyscallError` **composes** from the
//! in-kernel error spaces ([`CapError`] and [`IpcError`]) via `From` impls per
//! the [error-handling standard §7 "preserve root cause"][err] — the dispatcher
//! never collapses a distinct cap/IPC failure into a generic "internal error".
//!
//! ## Stable numeric status encoding
//!
//! [`SyscallError::as_status`] is the canonical encoder the dispatcher uses to
//! fill `x0`. The integers it produces are a **stable ABI contract** pinned by
//! the host tests in this module. The encoding reserves distinct blocks for
//! the composed error spaces.
//!
//! | Range          | Meaning                                            |
//! |----------------|----------------------------------------------------|
//! | `0`            | `Ok` (reserved — never a `SyscallError`)           |
//! | `1`–`4`        | top-level [`SyscallError`] variants                |
//! | `0x101`–`0x1FF`| [`SyscallError::Cap`] — `0x100 \| `[`CapError`] code |
//! | `0x201`–`0x2FF`| [`SyscallError::Ipc`] — `0x200 \| `[`IpcError`] code  |
//!
//! Because [`CapError`] / [`IpcError`] are `#[non_exhaustive]` *but defined in
//! this same crate*, the per-variant encoders below match them **exhaustively
//! without a wildcard** — adding a variant to either is a compile error here
//! until its stable code is assigned, which is exactly the safeguard a stable
//! ABI wants.
//!
//! [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md
//! [err]: https://github.com/HodeTech/Tyrne/blob/main/docs/standards/error-handling.md

use crate::cap::CapError;
use crate::ipc::IpcError;

/// The status word value reserved for a successful syscall (`x0 == 0`).
///
/// Userspace branches structurally on this single value: `x0 == OK_STATUS`
/// means "read the payload from `x1`–`x7`", any other value is a
/// [`SyscallError`] discriminant. Fixed by [ADR-0030][adr-0030].
///
/// [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md
pub const OK_STATUS: u64 = 0;

const STATUS_BLOCK_WIDTH: u64 = 0x100;

macro_rules! status {
    ($base:expr, $offset:literal, $name:literal) => {
        (
            const {
                assert!(
                    $offset > OK_STATUS && $offset < STATUS_BLOCK_WIDTH,
                    "syscall error offset must be nonzero and fit its status block"
                );
                $base | $offset
            },
            $name,
        )
    };
}

/// High bit-block of a [`SyscallError::Cap`] status code (`0x100 | cap_code`).
const CAP_STATUS_BASE: u64 = 0x100;
/// High bit-block of a [`SyscallError::Ipc`] status code (`0x200 | ipc_code`).
const IPC_STATUS_BASE: u64 = 0x200;

/// The error half of a syscall's `Result`-shaped return, per [ADR-0030][adr-0030].
///
/// `#[non_exhaustive]` so address-space / loader variants can land additively
/// with their first syscall consumer (Phase B6+) without a breaking change. The
/// `Cap` / `Ipc` variants **compose** the in-kernel error spaces rather than
/// re-inventing a parallel flat space, keeping the userspace-facing and
/// in-kernel taxonomies in agreement (the K2-5 motivation in [ADR-0030][adr-0030]).
///
/// [adr-0030]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0030-syscall-abi.md
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum SyscallError {
    /// `x8` named no syscall in the v1 set — number `0` (reserved-invalid), a
    /// number above the v1 ceiling, or a debug-gated number (`console_write`)
    /// in a non-debug build. See [ADR-0031][adr-0031].
    ///
    /// [adr-0031]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0031-initial-syscall-set.md
    BadSyscallNumber,
    /// An argument was structurally invalid. The debug `console_write` syscall
    /// uses this status for requests larger than its permitted byte length.
    BadArgument,
    /// A user range wrapped, lay outside the accessible window, or failed
    /// translation or permission checks for normal memory. The full-range
    /// probe rejects invalid requests before the generic copy touches memory.
    FaultAddress,
    /// The control-plane syscall has no complete running-task binding.
    NoCurrentTask,
    /// A capability-table failure, composed from [`CapError`] via [`From`].
    /// Carries the exact cap-side variant (e.g. a `console_write` debug-console
    /// capability that is stale / wrong-kind / lacks `CONSOLE_WRITE`).
    Cap(CapError),
    /// An IPC failure, composed from [`IpcError`] via [`From`]. Carries the
    /// exact IPC-side variant (`StaleHandle` / `WrongObjectKind` /
    /// `MissingRight` / ...) for `send` / `recv`.
    Ipc(IpcError),
}

impl SyscallError {
    /// Encode this error as the stable non-zero `x0` status word.
    ///
    /// [`OK_STATUS`] is reserved for success. The numeric values in the
    /// module-level table are part of the syscall ABI.
    #[must_use]
    #[inline]
    pub const fn as_status(self) -> u64 {
        self.status_and_name().0
    }

    /// Return a static diagnostic name for this exact error, including
    /// its capability or IPC family where applicable.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.status_and_name().1
    }

    #[inline]
    const fn status_and_name(self) -> (u64, &'static str) {
        match self {
            Self::BadSyscallNumber => status!(0, 1, "bad_syscall_number"),
            Self::BadArgument => status!(0, 2, "bad_argument"),
            Self::FaultAddress => status!(0, 3, "fault_address"),
            Self::NoCurrentTask => status!(0, 4, "no_current_task"),
            Self::Cap(error) => cap_status(error),
            Self::Ipc(error) => ipc_status(error),
        }
    }
}

impl From<CapError> for SyscallError {
    fn from(e: CapError) -> Self {
        Self::Cap(e)
    }
}

impl From<IpcError> for SyscallError {
    fn from(e: IpcError) -> Self {
        Self::Ipc(e)
    }
}

// These matches stay exhaustive so every error is assigned a checked offset.
const fn cap_status(error: CapError) -> (u64, &'static str) {
    match error {
        CapError::CapsExhausted => status!(CAP_STATUS_BASE, 1, "cap_caps_exhausted"),
        CapError::InvalidHandle => status!(CAP_STATUS_BASE, 2, "cap_invalid_handle"),
        CapError::WidenedRights => status!(CAP_STATUS_BASE, 3, "cap_widened_rights"),
        CapError::InsufficientRights => status!(CAP_STATUS_BASE, 4, "cap_insufficient_rights"),
        CapError::DerivationTooDeep => status!(CAP_STATUS_BASE, 5, "cap_derivation_too_deep"),
        CapError::HasChildren => status!(CAP_STATUS_BASE, 6, "cap_has_children"),
        CapError::WrongKind => status!(CAP_STATUS_BASE, 7, "cap_wrong_kind"),
    }
}

const fn ipc_status(error: IpcError) -> (u64, &'static str) {
    match error {
        IpcError::StaleHandle => status!(IPC_STATUS_BASE, 1, "ipc_stale_handle"),
        IpcError::WrongObjectKind => status!(IPC_STATUS_BASE, 2, "ipc_wrong_object_kind"),
        IpcError::MissingRight => status!(IPC_STATUS_BASE, 3, "ipc_missing_right"),
        IpcError::QueueFull => status!(IPC_STATUS_BASE, 4, "ipc_queue_full"),
        IpcError::InvalidTransferCap => status!(IPC_STATUS_BASE, 5, "ipc_invalid_transfer_cap"),
        IpcError::ReceiverTableFull => status!(IPC_STATUS_BASE, 6, "ipc_receiver_table_full"),
        IpcError::PendingAfterResume => status!(IPC_STATUS_BASE, 7, "ipc_pending_after_resume"),
    }
}

#[cfg(test)]
mod tests {
    use super::{SyscallError, OK_STATUS};
    use crate::cap::CapError;
    use crate::ipc::IpcError;

    const ALL_ERRORS: [SyscallError; 18] = [
        SyscallError::BadSyscallNumber,
        SyscallError::BadArgument,
        SyscallError::FaultAddress,
        SyscallError::NoCurrentTask,
        SyscallError::Cap(CapError::CapsExhausted),
        SyscallError::Cap(CapError::InvalidHandle),
        SyscallError::Cap(CapError::WidenedRights),
        SyscallError::Cap(CapError::InsufficientRights),
        SyscallError::Cap(CapError::DerivationTooDeep),
        SyscallError::Cap(CapError::HasChildren),
        SyscallError::Cap(CapError::WrongKind),
        SyscallError::Ipc(IpcError::StaleHandle),
        SyscallError::Ipc(IpcError::WrongObjectKind),
        SyscallError::Ipc(IpcError::MissingRight),
        SyscallError::Ipc(IpcError::QueueFull),
        SyscallError::Ipc(IpcError::InvalidTransferCap),
        SyscallError::Ipc(IpcError::ReceiverTableFull),
        SyscallError::Ipc(IpcError::PendingAfterResume),
    ];

    #[test]
    fn ok_status_is_zero_and_no_error_encodes_to_it() {
        assert_eq!(OK_STATUS, 0);
        for error in ALL_ERRORS {
            assert_ne!(
                error.as_status(),
                OK_STATUS,
                "{error:?} must not encode to Ok"
            );
        }
    }

    #[test]
    fn diagnostic_names_and_statuses_are_distinct() {
        for (i, error) in ALL_ERRORS.iter().enumerate() {
            assert!(!error.name().is_empty());
            for other in &ALL_ERRORS[..i] {
                assert_ne!(error.name(), other.name());
                assert_ne!(error.as_status(), other.as_status());
            }
        }
    }

    #[test]
    fn top_level_status_codes_are_stable() {
        assert_eq!(SyscallError::BadSyscallNumber.as_status(), 1);
        assert_eq!(SyscallError::BadArgument.as_status(), 2);
        assert_eq!(SyscallError::FaultAddress.as_status(), 3);
        assert_eq!(SyscallError::NoCurrentTask.as_status(), 4);
    }

    #[test]
    fn cap_error_from_round_trips_and_encodes_in_cap_block() {
        // `From<CapError>` preserves the root cause (no flattening).
        assert_eq!(
            SyscallError::from(CapError::WrongKind),
            SyscallError::Cap(CapError::WrongKind)
        );
        // Stable codes in the 0x100 block.
        assert_eq!(
            SyscallError::Cap(CapError::CapsExhausted).as_status(),
            0x101
        );
        assert_eq!(
            SyscallError::Cap(CapError::InvalidHandle).as_status(),
            0x102
        );
        assert_eq!(
            SyscallError::Cap(CapError::WidenedRights).as_status(),
            0x103
        );
        assert_eq!(
            SyscallError::Cap(CapError::InsufficientRights).as_status(),
            0x104
        );
        assert_eq!(
            SyscallError::Cap(CapError::DerivationTooDeep).as_status(),
            0x105
        );
        assert_eq!(SyscallError::Cap(CapError::HasChildren).as_status(), 0x106);
        assert_eq!(SyscallError::Cap(CapError::WrongKind).as_status(), 0x107);
    }

    #[test]
    fn ipc_error_from_round_trips_and_encodes_in_ipc_block() {
        // `From<IpcError>` preserves the root cause (no flattening).
        assert_eq!(
            SyscallError::from(IpcError::MissingRight),
            SyscallError::Ipc(IpcError::MissingRight)
        );
        // Stable codes in the 0x200 block.
        assert_eq!(SyscallError::Ipc(IpcError::StaleHandle).as_status(), 0x201);
        assert_eq!(
            SyscallError::Ipc(IpcError::WrongObjectKind).as_status(),
            0x202
        );
        assert_eq!(SyscallError::Ipc(IpcError::MissingRight).as_status(), 0x203);
        assert_eq!(SyscallError::Ipc(IpcError::QueueFull).as_status(), 0x204);
        assert_eq!(
            SyscallError::Ipc(IpcError::InvalidTransferCap).as_status(),
            0x205
        );
        assert_eq!(
            SyscallError::Ipc(IpcError::ReceiverTableFull).as_status(),
            0x206
        );
        assert_eq!(
            SyscallError::Ipc(IpcError::PendingAfterResume).as_status(),
            0x207
        );
    }

    #[test]
    fn cap_and_ipc_status_blocks_do_not_collide() {
        // The two composed spaces occupy disjoint numeric blocks, so a decoder
        // can route a status to the right sub-space by its high bits.
        let cap = SyscallError::Cap(CapError::WrongKind).as_status();
        let ipc = SyscallError::Ipc(IpcError::WrongObjectKind).as_status();
        assert_ne!(cap, ipc);
        assert_eq!(cap & 0xF00, 0x100);
        assert_eq!(ipc & 0xF00, 0x200);
    }
}
