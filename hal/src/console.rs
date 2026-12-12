//! Console primitive and its formatted-output adapter.
//!
//! See [ADR-0007] for the design rationale behind the trait shape.
//!
//! [ADR-0007]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0007-console-trait.md

use core::fmt;

/// Byte-sink console for early-boot and panic-time diagnostic output.
///
/// `Console` is the lowest-level diagnostic channel in Tyrne. It works before
/// the MMU is active, before IPC exists, and during panic. Every higher-level
/// logging facility — the `tyrne-log` facade, the userspace log service —
/// layers on top of what this trait guarantees.
///
/// # Contract
///
/// - **Synchronous and bounded.** Callers do not wait for asynchronous
///   completion. Each byte is submitted to the transport or dropped before the
///   call returns. FIFO acceptance does not mean data has left the UART pins.
/// - **Infallible.** A console that cannot write silently drops bytes. The
///   goal is best-effort communication, not reliable transport; any failure
///   mode a caller could do something useful with belongs to a different
///   abstraction.
/// - **No allocation.** Implementations must not touch the heap.
/// - **Best-effort under contention.** On multi-core systems, concurrent
///   writers may interleave. Implementations should avoid deadlocks
///   (for example, by using `try_lock` patterns in panic paths) but are
///   free to produce garbled output rather than block indefinitely.
/// - **[`Send`] + [`Sync`].** The trait bound is compiler-checked, so
///   multi-core safety is not left to convention.
///
/// Formatted output is provided by the [`FmtWriter`] adapter.
pub trait Console: Send + Sync {
    /// Write the given bytes to the console.
    ///
    /// Best-effort; see the trait-level contract for the failure model.
    fn write_bytes(&self, bytes: &[u8]);
}

/// Submit bytes in order to a nonblocking sink with a shared retry budget.
///
/// `try_write(byte)` returns `true` if it accepted the byte and `false` if the
/// sink was full and did not accept it. Each full observation consumes one
/// unit of `full_budget`. Exhaustion drops the unwritten suffix. A zero budget
/// permits attempts while the sink is ready but stops at the first failure.
/// The callback must itself return in finite time.
pub fn write_with_retry_budget(
    bytes: &[u8],
    mut full_budget: usize,
    mut try_write: impl FnMut(u8) -> bool,
) {
    for &byte in bytes {
        while !try_write(byte) {
            full_budget = full_budget.saturating_sub(1);
            if full_budget == 0 {
                return;
            }
            core::hint::spin_loop();
        }
    }
}

/// Adapter that implements [`core::fmt::Write`] on top of any [`Console`].
///
/// Enables the `write!` / `writeln!` macros against a `Console` without
/// committing the HAL's trait surface to `core::fmt::Write`. Formatted output
/// is allowed in non-panic paths; panic-handler code should prefer
/// [`Console::write_bytes`] directly, to avoid invoking `Display` impls that
/// could themselves panic.
///
/// # Example
///
/// ```ignore
/// use core::fmt::Write;
/// use tyrne_hal::FmtWriter;
///
/// // `console` is some `&dyn Console`:
/// let mut w = FmtWriter(console);
/// let _ = write!(w, "boot CPU {id} online");
/// ```
pub struct FmtWriter<'a>(pub &'a dyn Console);

impl fmt::Write for FmtWriter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0.write_bytes(s.as_bytes());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::write_with_retry_budget;

    #[test]
    fn ready_sink_receives_the_entire_slice_in_order() {
        let mut received = [0; 3];
        let mut len = 0;
        write_with_retry_budget(b"abc", 0, |byte| {
            received[len] = byte;
            len += 1;
            true
        });
        assert_eq!(received, *b"abc");
        assert_eq!(len, 3);
    }

    #[test]
    fn full_budget_is_shared_across_bytes() {
        let mut offers = [0; 4];
        let mut len = 0;
        write_with_retry_budget(b"abc", 3, |byte| {
            offers[len] = byte;
            len += 1;
            len == 2
        });
        assert_eq!(offers, *b"aabb");
        assert_eq!(len, 4);
    }
}
