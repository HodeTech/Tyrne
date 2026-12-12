//! Physical Memory Manager (PMM) — bitmap allocator per [ADR-0035].
//!
//! The PMM tracks the kernel's physical-RAM extent via a bitmap (one
//! bit per [`PAGE_SIZE`]-frame), reserves regions handed at init
//! (kernel image / `.boot_pt` / boot stack), and implements
//! [`tyrne_hal::FrameProvider`] for runtime [`Mmu::map`] callers.
//!
//! See [ADR-0035] for the design (bitmap vs. free-list trade-offs,
//! reservation tracking, forward-portability to high-half kernel) and
//! [T-017] for the implementation arc this file landed across four
//! bisectable commits.
//!
//! Responsibilities (steady state): track the managed physical extent
//! via a one-bit-per-frame bitmap; reserve init-time ranges (kernel
//! image / `.boot_pt` / boot stack) so they are never handed out;
//! implement [`tyrne_hal::FrameProvider`] (`alloc_frame`) for runtime
//! [`Mmu::map`] callers; account frame state via cached counters
//! cross-checked against the bitmap; and zero-fill every allocated
//! frame before return under [UNSAFE-2026-0026] (the sole `unsafe`
//! site in this file — the [`core::ptr::write_bytes`] call in
//! [`Pmm::alloc_frame`]). [`Pmm::free_frame`] returns a frame to the
//! free pool, and [`Pmm::could_yield_pa_overlapping`] answers the
//! "could `alloc_frame` ever return a PA aliasing this range" query
//! the task loader uses to discharge [UNSAFE-2026-0027].
//!
//! [UNSAFE-2026-0026]: https://github.com/HodeTech/Tyrne/blob/main/docs/audits/unsafe-log.md
//! [UNSAFE-2026-0027]: https://github.com/HodeTech/Tyrne/blob/main/docs/audits/unsafe-log.md
//!
//! [ADR-0035]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0035-physical-memory-manager.md
//! [T-017]: https://github.com/HodeTech/Tyrne/blob/main/docs/analysis/tasks/phase-b/T-017-physical-memory-manager.md
//! [`Mmu::map`]: tyrne_hal::Mmu::map

use tyrne_hal::{FrameProvider, PhysAddr, PhysFrame, PAGE_SIZE};

use crate::mm::PhysFrameRange;

/// Errors returned by the Physical Memory Manager.
///
/// `#[non_exhaustive]` so future variants (e.g., `Fragmented` for a
/// `alloc_contiguous` extension, or per-cap-grant errors when
/// `MemoryRegionCap` lands in B5+) can be added without breaking
/// existing match patterns.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum PmmError {
    /// `Pmm::new` rejected an `extent` whose `start` or `end` is not
    /// [`PAGE_SIZE`]-aligned, or `free_frame` rejected a frame whose
    /// PA is not aligned (defensive — `PhysFrame::from_aligned`
    /// already enforces alignment for any value reachable through
    /// the trait, but the variant exists for completeness).
    MisalignedAddress,
    /// `Pmm::new` rejected an inverted or oversized extent, an inverted
    /// reservation, or a reservation outside the extent. `free_frame`
    /// also returns this error for a frame outside the managed extent.
    OutOfRange,
    /// `Pmm::new` rejected a reserved-list whose length exceeds the
    /// per-BSP `R` const-generic capacity of the cached
    /// `[Option<PhysFrameRange>; R]` array.
    TooManyReservedRanges,
    /// `Pmm::new` rejected two non-empty reservations that overlap.
    /// Overlap is detected as `a.start < b.end && b.start < a.end`
    /// for pairs of non-empty ranges. Without this
    /// check, overlapping ranges would double-count `reserved_count`
    /// vs. the bitmap (each overlapping frame contributes once to
    /// the bit-set but twice to the cached counter), leaving
    /// `stats()` inconsistent with the bitmap and risking
    /// `free_count = 0` while `alloc_frame()` still has free
    /// frames. See [PR #26 review-round 1](https://github.com/HodeTech/Tyrne/pull/26).
    OverlappingReservedRanges,
    /// `free_frame` rejected an attempt to free a frame that is
    /// already Free, or whose PA falls in a Reserved range (the
    /// bitmap collapses Reserved + Allocated into a single bit;
    /// the cached reserved-range list is the discrimination
    /// mechanism, per [ADR-0035 §Simulation §Step 2 Critical row]).
    ///
    /// [ADR-0035 §Simulation §Step 2 Critical row]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0035-physical-memory-manager.md#simulation
    DoubleFree,
}

/// Diagnostic snapshot of PMM state.
///
/// Counters are cached inside `Pmm`; `stats()` reads them in O(1).
/// Useful for runtime self-checks, host-test invariants, and the
/// `tyrne: pmm initialized (...)` boot-banner format.
#[allow(
    clippy::struct_field_names,
    reason = "the `_frames` postfix on every field is intentional — it disambiguates \
              the four counter-classes (total / reserved / allocated / free) when \
              destructured at a `stats()` call site (e.g. `let PmmStats { free_frames, .. } = ...`); \
              renaming fields would lose the type-level signal"
)]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct PmmStats {
    /// Total number of frames in the managed extent.
    pub total_frames: usize,
    /// Frames marked Reserved at init (kernel image / `.boot_pt` /
    /// boot stack — never available for runtime alloc).
    pub reserved_frames: usize,
    /// Frames currently Allocated (handed to a caller via
    /// `alloc_frame`, not yet `free_frame`d).
    pub allocated_frames: usize,
    /// Frames currently Free (available for the next alloc).
    pub free_frames: usize,
}

/// Bitmap-based Physical Memory Manager.
///
/// `Pmm<N, R>` is generic over:
/// - `N` (`PMM_BITMAP_BYTES`): the bitmap-storage byte count, sized
///   per BSP to cover that BSP's physical-RAM extent (1 bit per
///   [`PAGE_SIZE`]-frame). For QEMU virt's 128 MiB, `N = 4096`.
/// - `R`: the per-BSP capacity of the cached reserved-range array.
///   `bsp-qemu-virt` picks `R = 8` to cover its 3 v1 reservations
///   (kernel image / `.boot_pt` / boot stack) plus headroom.
///
/// Per [ADR-0035 §Decision outcome][adr-0035].
///
/// [adr-0035]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0035-physical-memory-manager.md#decision-outcome
pub struct Pmm<const N: usize, const R: usize> {
    /// One bit per frame; bit `i` set ⇔ frame `i` is Allocated or
    /// Reserved (single-bit collapse per [ADR-0035 §Negative
    /// consequences]).
    bitmap: [u8; N],
    /// Managed physical-RAM extent.
    extent: PhysFrameRange,
    /// Cached copy of the BSP-provided reservation list (populated
    /// slots up to `reserved.len()`; remainder `None`). `free_frame`
    /// iterates only the `Some(_)` slots for its defensive scan.
    reserved_ranges: [Option<PhysFrameRange>; R],
    /// Forward-scan starting index for `alloc_frame`. Rewinds to
    /// the freed frame's index on `free_frame` to keep
    /// fragmentation from accumulating linearly.
    hint: usize,
    /// Cached `Free`-state counter (kept in sync with bitmap by
    /// every `alloc_frame` / `free_frame`).
    free_count: usize,
    /// Cached `Reserved`-state counter (set at init; never changes
    /// post-init).
    reserved_count: usize,
    /// Cached `Allocated`-state counter.
    allocated_count: usize,
    /// **Test-only failure injection.** When `Some(n)`, `alloc_frame`
    /// returns `None` after `n` further successful calls; production
    /// code has no setter for this field. Used by host tests in
    /// `obj::task_loader::tests` to drive the structurally-unreachable-
    /// in-v1 `LoadError::OutOfFrames` rollback path that is otherwise
    /// guarded out by the loader's frame-budget preflight.
    #[cfg(test)]
    alloc_failure_after: Option<usize>,
}

impl<const N: usize, const R: usize> Pmm<N, R> {
    /// Construct a PMM over `extent` with the given reserved ranges.
    ///
    /// Performs five **fail-fast** validations before any bitmap
    /// mutation, so partial-mutation states are structurally
    /// impossible:
    ///
    /// 1. `extent.start` and `extent.end` are [`PAGE_SIZE`]-aligned —
    ///    returns [`PmmError::MisalignedAddress`] otherwise. An inverted
    ///    extent returns [`PmmError::OutOfRange`]. An empty extent is valid.
    /// 2. The bitmap covers the extent (`extent.frame_count() <= N * 8`)
    ///    — returns [`PmmError::OutOfRange`] otherwise (BSP picked too
    ///    small an `N` for its extent).
    /// 3. `reserved.len() <= R` — returns [`PmmError::TooManyReservedRanges`]
    ///    otherwise.
    /// 4. Each reserved range is page-aligned (returns
    ///    [`PmmError::MisalignedAddress`] otherwise), fits inside
    ///    `[extent.start, extent.end)`, and is non-inverted
    ///    (`range.end >= range.start`) — out-of-bounds **or inverted**
    ///    ranges return [`PmmError::OutOfRange`]. The inversion check is
    ///    defence-in-depth: [`PhysFrameRange::frame_count`] already
    ///    treats an inverted range as zero-length (saturating
    ///    arithmetic), so even without the guard an inverted range would
    ///    cover zero frames — but rejecting malformed input outright is
    ///    the more honest fail-fast stance.
    /// 5. No two non-empty reserved ranges overlap (pairwise half-open check) —
    ///    returns [`PmmError::OverlappingReservedRanges`] otherwise.
    ///    Touching boundaries (`[a, b)` + `[b, c)`) are accepted.
    ///
    /// Per [ADR-0035 §Simulation §Step 0][adr-0035]. The overlap check
    /// (step 5) was added in PR #26 round-1 review to prevent bitmap-
    /// vs-counter drift when two ranges share frames.
    ///
    /// # Errors
    ///
    /// Per the five validations above. On any error the constructor
    /// returns without partial state; the caller's `[u8; N]` storage
    /// is unobservably affected (a fresh `[0u8; N]` is constructed
    /// inside the function).
    ///
    /// # Panics
    ///
    /// Does not panic. The bitmap-sizing relationship between `N`
    /// and the extent's frame count is checked against
    /// `extent.frame_count() <= N * 8` and reported as
    /// [`PmmError::OutOfRange`] (no kernel-static panic).
    ///
    /// # Safety
    ///
    /// If construction succeeds, every unreserved frame must be real RAM
    /// managed exclusively by this PMM. Its backing must be writable via
    /// the kernel's physical-frame pointer conversion (host identity or
    /// the hardware direct map). Keep it valid while the PMM or one of
    /// its issued allocations is live. Exclude all firmware and live
    /// kernel memory from allocation. The caller must prevent other
    /// users or borrows from overlapping any frame when PMM claims it
    /// or while ownership belongs to an allocation.
    ///
    /// Audit: UNSAFE-2026-0026.
    ///
    /// [adr-0035]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0035-physical-memory-manager.md#simulation
    // SAFETY: the caller establishes exclusive, writable backing. Numeric
    // checks cannot distinguish allocatable RAM from live memory.
    // Audit: UNSAFE-2026-0026.
    pub unsafe fn new(
        extent: PhysFrameRange,
        reserved: &[PhysFrameRange],
    ) -> Result<Self, PmmError> {
        // Validation 1: the extent is page-aligned and non-inverted.
        if !extent.is_aligned() {
            return Err(PmmError::MisalignedAddress);
        }
        if extent.end.0 < extent.start.0 {
            return Err(PmmError::OutOfRange);
        }

        let total_frames = extent.frame_count();

        // Validation 2: the bitmap must cover the extent. `N * 8` bits should be
        // ≥ total_frames; if a BSP picks too small an N for its
        // extent that's an init-time programming error, surfaced
        // here as OutOfRange (rather than a silent buffer
        // overflow at the per-range bit-set step below).
        if total_frames > N.saturating_mul(8) {
            return Err(PmmError::OutOfRange);
        }

        // Validation 3: reserved-list capacity. Done before the
        // per-range range-bounds check so a too-long list fails
        // fast without iterating.
        if reserved.len() > R {
            return Err(PmmError::TooManyReservedRanges);
        }

        // Validation 4: every reserved range is ordered and fits inside
        // `[extent.start, extent.end)`. Page alignment ensures exact frame
        // indices in the bit-set loop below.
        for range in reserved {
            if !range.is_aligned() {
                return Err(PmmError::MisalignedAddress);
            }
            if range.start.0 < extent.start.0 || range.end.0 > extent.end.0 {
                return Err(PmmError::OutOfRange);
            }
            if range.end.0 < range.start.0 {
                return Err(PmmError::OutOfRange);
            }
        }

        // Validation 5: pairwise overlap check. Two non-empty half-open
        // ranges `[a, b)` and `[c, d)` overlap iff `a < d && c <
        // b`. O(R²) but R ≤ 8 in v1 → ≤ 28 comparisons; trivial cost
        // and prevents the bitmap-vs-counter drift PR #26 review-
        // round 1 flagged (overlapping ranges would each increment
        // `reserved_count` while sharing bitmap bits — `stats()` ends
        // up inconsistent with the bitmap, and `free_count` can
        // report 0 while `alloc_frame()` still finds free frames).
        for (i, range_a) in reserved.iter().enumerate() {
            if range_a.frame_count() == 0 {
                continue;
            }
            for range_b in reserved.iter().skip(i.saturating_add(1)) {
                if range_b.frame_count() != 0
                    && range_a.start.0 < range_b.end.0
                    && range_b.start.0 < range_a.end.0
                {
                    return Err(PmmError::OverlappingReservedRanges);
                }
            }
        }

        // All validations passed; construct + populate.
        let mut bitmap = [0u8; N];
        let mut reserved_ranges: [Option<PhysFrameRange>; R] = [None; R];

        let mut reserved_count: usize = 0;
        for (idx, range) in reserved.iter().enumerate() {
            // Mark every covered frame as Reserved.
            //
            // Saturating sub keeps `clippy::arithmetic_side_effects`
            // happy; validation 4 above guarantees
            // `range.start >= extent.start` so the saturation never
            // truncates in well-formed input.
            let start_idx = range
                .start
                .0
                .saturating_sub(extent.start.0)
                .wrapping_div(PAGE_SIZE);
            let frames_in_range = range.frame_count();
            for off in 0..frames_in_range {
                let frame_idx = start_idx.saturating_add(off);
                set_bit(&mut bitmap, frame_idx);
            }
            reserved_count = reserved_count.saturating_add(frames_in_range);
            reserved_ranges[idx] = Some(*range);
        }

        // Hint = first frame *not* in any reserved range. Walks the
        // bitmap forward from index 0; finds the first 0 bit.
        let hint = first_zero_bit(&bitmap, total_frames).unwrap_or(total_frames);

        let free_count = total_frames.saturating_sub(reserved_count);

        Ok(Self {
            bitmap,
            extent,
            reserved_ranges,
            hint,
            free_count,
            reserved_count,
            allocated_count: 0,
            #[cfg(test)]
            alloc_failure_after: None,
        })
    }

    /// Return the managed extent.
    #[must_use]
    pub fn extent(&self) -> PhysFrameRange {
        self.extent
    }

    /// Return a diagnostic snapshot of the PMM's frame-state
    /// counters.
    ///
    /// `total_frames` is anchored against [`PhysFrameRange::frame_count`]
    /// on the managed extent (rather than the sum of the three
    /// cached state counters) so a counter-drift bug surfaces as a
    /// stats-vs-extent disagreement rather than silently
    /// re-establishing internal consistency. The `stats_parity_with_bitmap_bit_count`
    /// host test pins the relationship.
    #[must_use]
    pub fn stats(&self) -> PmmStats {
        PmmStats {
            total_frames: self.extent.frame_count(),
            reserved_frames: self.reserved_count,
            allocated_frames: self.allocated_count,
            free_frames: self.free_count,
        }
    }

    /// Allocate one [`PAGE_SIZE`]-frame from the managed extent.
    ///
    /// Returns `Some(frame)` with the frame zero-initialised and
    /// caller-owned, or `None` if no Free frame remains. Callers
    /// reaching `Mmu::map` propagate `None` as
    /// `tyrne_hal::MmuError::OutOfFrames` per the
    /// [`tyrne_hal::FrameProvider`] contract.
    ///
    /// Algorithm: forward-from-`hint` linear scan for the first 0
    /// bit; on hit, sets the bit, advances `hint`, decrements
    /// `free_count`, increments `allocated_count`, zero-fills the
    /// 4 KiB frame contents via `core::ptr::write_bytes`. Per
    /// [ADR-0035 §Simulation §Step 1][adr-0035].
    ///
    /// The forward-from-hint scan is sufficient under v1's
    /// single-core cooperative model — the unconditional
    /// `hint = min(hint, freed_idx)` rewind in `free_frame` keeps
    /// `hint <= lowest-free-index`, so any free frame is reachable
    /// on the forward pass. Per [ADR-0035 §Simulation §Step 3][adr-0035]'s
    /// forward-compat note, a wrap-then-scan-prefix step would land
    /// when SMP per-core caches arrive; not v1.
    ///
    /// [adr-0035]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0035-physical-memory-manager.md#simulation
    pub fn alloc_frame(&mut self) -> Option<PhysFrame> {
        // Test-only failure injection (see `alloc_failure_after`'s
        // doc-comment). Runs before the production body so a forced
        // failure leaves the bitmap and counters byte-stable. The
        // `#[cfg(test)]` gate keeps this branch out of production
        // builds entirely.
        #[cfg(test)]
        {
            if let Some(remaining) = self.alloc_failure_after.as_mut() {
                if *remaining == 0 {
                    return None;
                }
                *remaining = remaining.saturating_sub(1);
            }
        }

        let total_frames = self.extent.frame_count();

        // Under exclusive ownership free rewinds hint to the lowest
        // released index. Keep a bounded wrap pass for a stale hint.
        // Both passes together inspect at most total_frames entries.
        let mut idx_opt: Option<usize> =
            (self.hint..total_frames).find(|&idx| !read_bit(&self.bitmap, idx));
        if idx_opt.is_none() && self.hint > 0 {
            // Wrap to start (forward-compat; structurally
            // unreachable in v1's single-core cooperative model).
            idx_opt = (0..self.hint).find(|&idx| !read_bit(&self.bitmap, idx));
        }
        let idx = idx_opt?;

        // Compute the frame's PA and mint the PhysFrame *before* any
        // state mutation (C2-002). `from_aligned` is the only fallible
        // step; computing it first and bailing via `?` on `None` makes
        // the "bit set, no handle handed out → permanent leak" window
        // structurally impossible rather than merely currently
        // unreachable. Validation 1 on `extent` at `Pmm::new` time
        // guarantees `extent.start` is page-aligned and `idx *
        // PAGE_SIZE` preserves alignment, so `from_aligned` is
        // provably-`Some` today; the `?` is the fail-safe a future
        // maintainer inherits if that proof is ever weakened.
        let pa_off = idx.saturating_mul(PAGE_SIZE);
        let pa_usize = self.extent.start.0.saturating_add(pa_off);
        let frame = PhysFrame::from_aligned(PhysAddr(pa_usize))?;
        // Reach the frame through the high-half direct map (ADR-0033 / T-022):
        // kernel VA = KERNEL_HIGH_HALF_OFFSET + pa. On the host test harness
        // the offset is 0 (identity), so the test's real host-backed frames
        // are written in place.
        let pa_ptr = tyrne_hal::phys_to_kernel_va(frame.addr()).0 as *mut u8;

        // Mark allocated. Reached only after the fallible `from_aligned`
        // above succeeded, so the counters/bitmap and the handed-out
        // handle move together — no leak window.
        set_bit(&mut self.bitmap, idx);
        self.hint = idx.saturating_add(1);
        self.free_count = self.free_count.saturating_sub(1);
        self.allocated_count = self.allocated_count.saturating_add(1);

        // SAFETY:
        // **Why unsafe is needed.** The FrameProvider contract
        // ("Returned frames must be page-aligned and
        // zero-initialised") requires us to write zeros to a 4 KiB
        // region whose only handle is a freshly-minted PhysFrame
        // (a wrapped PhysAddr, not a Rust-owned slice). Safe Rust
        // has no way to express "write zeros to this PA range"
        // without first materialising a `&mut [u8; PAGE_SIZE]`
        // from the raw pointer — and that materialisation step is
        // itself `unsafe` (`core::slice::from_raw_parts_mut`).
        // The raw `core::ptr::write_bytes` form is the minimum-
        // surface expression of what we're doing.
        //
        // **Invariants upheld.**
        // (1) `pa_ptr` is page-aligned by construction (extent.start
        //     is page-aligned per Pmm::new validation 1; idx *
        //     PAGE_SIZE preserves alignment).
        // (2) Pmm::new's safety contract establishes exclusive management
        //     of mapped RAM and excludes live regions. Pmm::free_frame
        //     requires that reclaimed allocations no longer have users.
        //     The just-set bitmap bit reserves this region before its
        //     ownership passes to the caller.
        // (3) the region is reachable at the kernel VA
        //     `phys_to_kernel_va(pa)` — the high-half direct map the
        //     kernel runs through post-migration (ADR-0033 / T-022).
        //     Pre-T-022 this was identity (PA == VA per ADR-0027);
        //     the rebase is the single `phys_to_kernel_va` helper now,
        //     identity on host test builds (offset 0).
        // (4) PAGE_SIZE = 4096 is well within isize::MAX on aarch64;
        //     `write_bytes` cannot overflow any intermediate
        //     arithmetic.
        // (5) C1 uses either pre-publication ownership or a single
        // IRQ-masked transaction spanning scan through zero and handoff.
        // No reader may retain access across free. Audit: UNSAFE-2026-0035.
        //
        // **Why safer alternatives were rejected.**
        // - `core::slice::from_raw_parts_mut(pa_ptr, PAGE_SIZE)` +
        //   `slice.fill(0)`: the slice construction is itself
        //   unsafe; safe-looking syntax wrapping the same operation
        //   would obscure the audit point without removing it.
        // - Lazy zero-fill on first page-fault: v1 has no page-fault
        //   routing into the capability system; eager zero is
        //   simpler and ~sub-microsecond on Cortex-A72.
        // - Skip zero-fill: violates the FrameProvider contract and
        //   leaks previous frame contents — a B5+ userspace-
        //   isolation hazard.
        // - `volatile_set_memory`: no peer observer in single-core
        //   v1; volatile semantics would buy nothing.
        //
        // Audit: UNSAFE-2026-0026 (new entry — PMM frame-zeroing
        // is semantically distant from UNSAFE-2026-0001's PL011 MMIO
        // base blessing per ADR-0035 §Dependency chain step 5
        // adjudication). The audit-log entry carries the full
        // Rejected-alternatives discussion (5 alternatives walked);
        // the SAFETY block above summarises the four most-asked at
        // the call site.
        unsafe {
            core::ptr::write_bytes(pa_ptr, 0u8, PAGE_SIZE);
        }

        // Return the page-aligned PhysFrame minted above. The frame was
        // computed via the fallible `from_aligned` *before* any bitmap /
        // counter mutation (see C2-002 reorder), so there is no
        // mutate-then-fail leak window: a `None` from `from_aligned`
        // bails via `?` while the PMM state is still byte-stable.
        Some(frame)
    }

    /// Free a previously-allocated frame.
    ///
    /// Validates (in order) that the frame's PA is page-aligned
    /// (returns [`PmmError::MisalignedAddress`] otherwise), falls within the
    /// managed `extent` (returns [`PmmError::OutOfRange`] if not),
    /// is *not* in any cached reserved range (returns
    /// [`PmmError::DoubleFree`] — defensive scan over the populated
    /// `Some(_)` slots; ADR-0035 §Simulation §Step 2 Critical row),
    /// and is currently Allocated (returns [`PmmError::DoubleFree`]
    /// if the bitmap bit is already 0). On success: clears the
    /// bit, rewinds `hint = min(hint, idx)`, increments
    /// `free_count`, decrements `allocated_count`.
    ///
    /// # Errors
    ///
    /// Per the validations above. Each error path leaves the bitmap
    /// state and counters byte-stable.
    ///
    /// # Safety
    ///
    /// For a frame accepted by the checks above, the caller must own
    /// this PMM's outstanding allocation and end all use before freeing
    /// it. Remove mappings granting access to the previous allocation,
    /// complete required TLB invalidation and end any other accesses or
    /// borrows. The permanent direct map stays installed for PMM access.
    /// No stale
    /// frame identity may be used to free a later allocation.
    ///
    /// Audit: UNSAFE-2026-0026.
    // SAFETY: callers discharge the former allocation and all its uses.
    // Bitmap and range checks can establish neither. Audit: UNSAFE-2026-0026.
    pub unsafe fn free_frame(&mut self, frame: PhysFrame) -> Result<(), PmmError> {
        let pa = frame.addr();
        if !pa.0.is_multiple_of(PAGE_SIZE) {
            return Err(PmmError::MisalignedAddress);
        }

        // Extent-bounds fail-fast (precedes index arithmetic).
        if !self.extent.contains(pa) {
            return Err(PmmError::OutOfRange);
        }

        // Compute the bitmap index. extent.contains(pa) above
        // guarantees pa.0 >= extent.start.0, so saturating_sub
        // never truncates a valid input.
        let idx =
            pa.0.saturating_sub(self.extent.start.0)
                .wrapping_div(PAGE_SIZE);

        // Defensive reserved-range scan (Critical row): iterate
        // only the populated Some(_) slots — `flatten()` over the
        // [Option<PhysFrameRange>; R] array yields O(populated
        // entries), not O(R).
        for range in self.reserved_ranges.iter().flatten() {
            if range.contains(pa) {
                return Err(PmmError::DoubleFree);
            }
        }

        // Bitmap-bit check (already-Free fail).
        if !read_bit(&self.bitmap, idx) {
            return Err(PmmError::DoubleFree);
        }

        // Clear bit; rewind hint; update counters.
        clear_bit(&mut self.bitmap, idx);
        if idx < self.hint {
            self.hint = idx;
        }
        self.free_count = self.free_count.saturating_add(1);
        self.allocated_count = self.allocated_count.saturating_sub(1);

        Ok(())
    }

    /// Returns `true` if any byte of `pa_range` falls inside a PA that
    /// [`alloc_frame`][Self::alloc_frame] could yield — i.e., inside
    /// the managed `extent` AND outside every cached reserved range.
    /// Returns `false` for empty ranges and ranges disjoint from the
    /// extent.
    ///
    /// # Purpose
    ///
    /// The task [loader][crate::obj::task_loader::load_image] uses this
    /// query to check the source and destination disjointness required by
    /// [UNSAFE-2026-0027][unsafe-27]. Since the ADR-0033 high-half migration,
    /// the loader uses [`tyrne_hal::kernel_va_to_phys`] to convert its
    /// direct-mapped image address before checking the physical range.
    ///
    /// # Conservatism (over-approximation)
    ///
    /// The helper queries the *extent + reserved-range* set only — it
    /// does **not** consult the live bitmap to filter out frames that
    /// are currently `Allocated`. An `Allocated` frame cannot be
    /// returned by the very next `alloc_frame()` (the bitmap bit is
    /// set), but the helper reports it as a candidate yield anyway.
    /// This is *deliberate over-approximation*: an `Allocated` frame
    /// becomes reachable as a yield candidate again the moment its
    /// owner calls `free_frame` on it, so a staging region overlapping
    /// such a frame is at risk over its lifetime. The conservative
    /// "non-reserved frame ⇒ might be yielded" rule keeps the
    /// soundness argument independent of allocation-timing reasoning.
    ///
    /// The production BSP wiring uses `.rodata`-resident images that
    /// live entirely in PMM-reserved memory (kernel image range), so
    /// the conservatism does not trip a real caller. Callers that
    /// *intentionally* stage data in an `Allocated` PMM frame and
    /// pass that PA to a `could_yield_pa_overlapping`-using helper
    /// will see a false-positive rejection — they should either keep
    /// the data in `.rodata` (the supported pattern) or build a
    /// stricter helper that consults the bitmap.
    ///
    /// # Algorithm
    ///
    /// Pure interval arithmetic over **frame-index space** — no
    /// per-frame enumeration. Clip `pa_range` to `extent` to obtain a
    /// half-open frame-index window `[start_idx, end_idx)`, then walk
    /// that window with a cursor: at each step, look for a populated
    /// reserved range that *covers* the current cursor frame; if one
    /// exists, jump the cursor past it; if none does, the cursor frame
    /// is itself non-reserved (a residue) and the query overlaps a
    /// yieldable frame → return `true`. If the cursor reaches `end_idx`
    /// the window was fully covered by reserved ranges → return
    /// `false`.
    ///
    /// Each cursor jump lands strictly past the *end* of some reserved
    /// range, and the reserved ranges are pairwise non-overlapping
    /// (`Pmm::new` validation 5), so the cursor advances through at
    /// most `R` distinct reserved intervals before either finding a
    /// residue or exhausting the window. Cost is therefore
    /// `O(populated_reserved²)` worst-case (each step scans the ≤ `R`
    /// slots) and — critically — **independent of `pa_range`'s length**
    /// (`R = 8` for `bsp-qemu-virt`, so ≤ 64 comparisons regardless of
    /// whether the caller passes a 1-frame span or the full 128 MiB
    /// extent). This replaces the former
    /// `O((pa_range.len() / PAGE_SIZE) × populated_reserved)` per-frame
    /// walk; the `could_yield_pa_overlapping_interval_equals_perframe`
    /// host test pins that the two formulations agree on every input.
    ///
    /// [unsafe-27]: https://github.com/HodeTech/Tyrne/blob/main/docs/audits/unsafe-log.md
    #[must_use]
    pub fn could_yield_pa_overlapping(&self, pa_range: core::ops::Range<PhysAddr>) -> bool {
        // Empty (or inverted) range cannot overlap anything.
        if pa_range.start >= pa_range.end {
            return false;
        }
        let extent_start = self.extent.start;
        let extent_end = self.extent.end;
        // Disjoint from extent → cannot overlap a yieldable frame.
        if pa_range.end <= extent_start || pa_range.start >= extent_end {
            return false;
        }
        // Clip to extent.
        let clipped_start = if pa_range.start > extent_start {
            pa_range.start
        } else {
            extent_start
        };
        let clipped_end = if pa_range.end < extent_end {
            pa_range.end
        } else {
            extent_end
        };
        // Frame-index window `[start_idx, end_idx)`: every frame whose
        // PA range `[f, f + PAGE_SIZE)` overlaps `[clipped_start,
        // clipped_end)`. `start_idx` is the frame containing
        // `clipped_start`; `end_idx` is one past the frame containing
        // `clipped_end - 1`. Identical to the former per-frame loop's
        // bounds — see the equivalence test.
        let start_idx = clipped_start
            .0
            .saturating_sub(extent_start.0)
            .wrapping_div(PAGE_SIZE);
        let end_idx = clipped_end
            .0
            .saturating_sub(extent_start.0)
            .div_ceil(PAGE_SIZE);

        // Interval-coverage walk in frame-index space. `cursor` is the
        // first frame index in the window not yet proven reserved.
        let mut cursor = start_idx;
        while cursor < end_idx {
            // Find a populated reserved range whose frame-index span
            // `[r_start_idx, r_end_idx)` covers `cursor`. A frame is
            // reserved iff its base PA falls inside the range — the same
            // `contains(frame_base)` test the old per-frame loop used,
            // lifted to index space (reserved ranges are page-aligned and
            // fit inside the extent per `Pmm::new` validation, so each
            // range maps cleanly onto a frame-index interval).
            let mut covering_end: Option<usize> = None;
            for range in self.reserved_ranges.iter().flatten() {
                // Frame indices covered by this reserved range, clamped
                // into the extent (defensive: `Pmm::new` already proved
                // `range.start >= extent_start`, so the saturating_sub
                // never truncates a well-formed range).
                let r_start_idx = range
                    .start
                    .0
                    .saturating_sub(extent_start.0)
                    .wrapping_div(PAGE_SIZE);
                let r_end_idx = range
                    .end
                    .0
                    .saturating_sub(extent_start.0)
                    .wrapping_div(PAGE_SIZE);
                if r_start_idx <= cursor && cursor < r_end_idx {
                    covering_end = Some(r_end_idx);
                    break;
                }
            }
            match covering_end {
                // `cursor` is inside a reserved range; jump past it and
                // keep scanning. The jump always strictly advances
                // (`r_end_idx > cursor`), guaranteeing termination.
                Some(r_end_idx) => cursor = r_end_idx,
                // `cursor` is a non-reserved frame within the window — a
                // residue. The query overlaps a yieldable frame.
                None => return true,
            }
        }
        // The whole window was covered by reserved ranges.
        false
    }
}

#[cfg(test)]
impl<const N: usize, const R: usize> Pmm<N, R> {
    /// **Test-only.** Schedule [`alloc_frame`][Self::alloc_frame] to
    /// start returning `None` after the next `n` successful calls.
    /// Calling again replaces the prior schedule. Used by host tests
    /// in `obj::task_loader::tests` to deterministically drive the
    /// `OutOfFrames` rollback path; production code has no caller.
    pub(crate) fn force_alloc_failure_after(&mut self, n: usize) {
        self.alloc_failure_after = Some(n);
    }
}

/// Implements [`tyrne_hal::FrameProvider`] so the PMM can be passed
/// directly to [`tyrne_hal::Mmu::map`] as `&mut dyn FrameProvider`.
///
/// The `Mmu::map` contract returns `MmuError::OutOfFrames` when the
/// `FrameProvider` returns `None`. Per [ADR-0009][adr-0009] and
/// [ADR-0035 §Decision drivers][adr-0035], this is the canonical
/// surface the PMM layer satisfies.
///
/// [adr-0009]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0009-mmu-trait.md
/// [adr-0035]: https://github.com/HodeTech/Tyrne/blob/main/docs/decisions/0035-physical-memory-manager.md
// SAFETY: construction assigns eligible mapped RAM exclusively to this PMM.
// The allocator claims the bit before zeroing the whole frame and transferring
// it. Reclamation requires the allocation's owner to end every use first.
// A bitmap bit alone cannot prove either caller obligation.
// Audit: UNSAFE-2026-0026.
unsafe impl<const N: usize, const R: usize> FrameProvider for Pmm<N, R> {
    fn alloc_frame(&mut self) -> Option<PhysFrame> {
        Pmm::alloc_frame(self)
    }
}

// ── Bitmap helpers (private) ──────────────────────────────────────────────────

// Each helper indexes `bitmap[idx / 8]`, which panics on out-of-bounds.
// The kernel crate denies `clippy::panic`, so the bound is a contract:
// every caller stays within `idx < bitmap.len() * 8` via the
// `total_frames <= N * 8` invariant `Pmm::new` enforces (C2-005). The
// `debug_assert!` in each helper documents that contract and catches a
// future mis-call in debug / Miri builds without any release cost
// (C2-008) — mirroring the BSP MMU walker's `debug_assert!(idx <
// ENTRIES_PER_TABLE)` discipline under UNSAFE-2026-0025.

/// Set bit `idx` in `bitmap`. Caller's responsibility to ensure
/// `idx < bitmap.len() * 8`.
fn set_bit(bitmap: &mut [u8], idx: usize) {
    let byte = idx / 8;
    let bit = idx % 8;
    debug_assert!(byte < bitmap.len(), "set_bit: bitmap index out of range");
    bitmap[byte] |= 1 << bit;
}

/// Read bit `idx` in `bitmap`. Caller's responsibility to ensure
/// `idx < bitmap.len() * 8`.
fn read_bit(bitmap: &[u8], idx: usize) -> bool {
    let byte = idx / 8;
    let bit = idx % 8;
    debug_assert!(byte < bitmap.len(), "read_bit: bitmap index out of range");
    (bitmap[byte] >> bit) & 1 == 1
}

/// Clear bit `idx` in `bitmap`. Caller's responsibility to ensure
/// `idx < bitmap.len() * 8`.
fn clear_bit(bitmap: &mut [u8], idx: usize) {
    let byte = idx / 8;
    let bit = idx % 8;
    debug_assert!(byte < bitmap.len(), "clear_bit: bitmap index out of range");
    bitmap[byte] &= !(1u8 << bit);
}

/// Return the first `0` bit in `bitmap` over the range
/// `[0, frame_count)`, or `None` if every bit is `1`.
///
/// Used by [`Pmm::new`] to compute the initial allocation hint (the
/// first frame not covered by a reserved range). It scans from index 0
/// and is **hint-unaware** by design — `alloc_frame`'s steady-state
/// path deliberately does *not* call it, scanning inline from `hint`
/// instead so it stays amortised-O(1) (X2-004). Keep it for the
/// constructor's one-shot scan; a future caller wanting a hint-aware
/// scan must add the start index, not reuse this helper.
fn first_zero_bit(bitmap: &[u8], frame_count: usize) -> Option<usize> {
    (0..frame_count).find(|&idx| !read_bit(bitmap, idx))
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests may use pragmas forbidden in production kernel code"
)]
mod tests {
    use super::{Pmm, PmmError};
    use crate::mm::PhysFrameRange;
    use tyrne_hal::{PhysAddr, PhysFrame};

    /// Test fixture: 4 frames (16 KiB), starting at `0x4000_0000`.
    /// Bitmap holds 4 bits → 1 byte (rounded up); `N = 2` is the
    /// smallest non-trivial PMM with headroom for the sanity check.
    /// `R = 4` for the reserved-range capacity.
    fn extent_4f() -> PhysFrameRange {
        PhysFrameRange::new(PhysAddr(0x4000_0000), PhysAddr(0x4000_4000))
    }

    #[test]
    fn new_marks_reserved_ranges_and_initialises_counters() {
        let (_backing, ptr) = aligned_backing(16);
        let base = ptr as usize;
        // Extent: 16 frames (64 KiB) in the host backing.
        let extent = PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x10000));
        let reserved = [
            // Frame 0 stands in for the kernel image.
            PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x1000)),
            // Frame 8 stands in for the boot stack.
            PhysFrameRange::new(PhysAddr(base + 0x8000), PhysAddr(base + 0x9000)),
        ];

        // SAFETY: The live backing is fully aligned and dedicated to this constructor.
        let pmm: Pmm<2, 4> = unsafe { Pmm::new(extent, &reserved) }.expect("new must succeed");

        let stats = pmm.stats();
        assert_eq!(stats.total_frames, 16);
        assert_eq!(stats.reserved_frames, 2);
        assert_eq!(stats.allocated_frames, 0);
        assert_eq!(stats.free_frames, 14);

        // Hint must be the first non-reserved frame: frame 1
        // (0 is reserved by the first range; 1 is the first 0-bit).
        assert_eq!(pmm.hint, 1);
        // Cached reserved_ranges populated.
        assert_eq!(pmm.reserved_ranges[0], Some(reserved[0]));
        assert_eq!(pmm.reserved_ranges[1], Some(reserved[1]));
        assert_eq!(pmm.reserved_ranges[2], None);
        assert_eq!(pmm.reserved_ranges[3], None);
    }

    #[test]
    fn new_rejects_too_many_reserved_ranges() {
        let (_backing, ptr) = aligned_backing(16);
        let base = ptr as usize;
        let extent = PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x10000));
        // 5 ranges with R = 4 → TooManyReservedRanges.
        let reserved: [PhysFrameRange; 5] = [
            PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x1000)),
            PhysFrameRange::new(PhysAddr(base + 0x1000), PhysAddr(base + 0x2000)),
            PhysFrameRange::new(PhysAddr(base + 0x2000), PhysAddr(base + 0x3000)),
            PhysFrameRange::new(PhysAddr(base + 0x3000), PhysAddr(base + 0x4000)),
            PhysFrameRange::new(PhysAddr(base + 0x4000), PhysAddr(base + 0x5000)),
        ];

        // SAFETY: The live backing is fully aligned and dedicated to this constructor.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &reserved) };
        assert_eq!(result.err(), Some(PmmError::TooManyReservedRanges));

        // SAFETY: The live backing is fully aligned and dedicated to this constructor.
        let pmm = unsafe { Pmm::<2, 4>::new(extent, &reserved[..4]) }.expect("exact capacity fits");
        assert_eq!(pmm.stats().reserved_frames, 4);
        assert_eq!(pmm.stats().free_frames, 12);
    }

    #[test]
    fn new_ignores_an_empty_reservation_inside_a_reserved_range() {
        let (_backing, ptr) = aligned_backing(4);
        let base = ptr as usize;
        let extent = PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x4000));
        let full = PhysFrameRange::new(PhysAddr(base + 0x1000), PhysAddr(base + 0x3000));
        let empty = PhysFrameRange::new(PhysAddr(base + 0x2000), PhysAddr(base + 0x2000));

        let (expected_stats, expected_bitmap) = {
            // SAFETY: this block exclusively manages the dedicated backing.
            let reference =
                unsafe { Pmm::<1, 2>::new(extent, &[full]) }.expect("non-empty range fits");
            (reference.stats(), reference.bitmap)
        };
        for reserved in [[full, empty], [empty, full]] {
            // SAFETY: The dedicated fixture only checks metadata and never allocates.
            let pmm =
                unsafe { Pmm::<1, 2>::new(extent, &reserved) }.expect("empty reservation fits");
            assert_eq!(pmm.stats(), expected_stats);
            assert_eq!(pmm.bitmap, expected_bitmap);
        }
    }

    #[test]
    fn new_rejects_inverted_extent_but_accepts_empty_extent() {
        let start = PhysAddr(0x4000_1000);
        let inverted = PhysFrameRange::new(start, PhysAddr(0x4000_0000));
        assert_eq!(
            // SAFETY: an inverted extent fails geometry validation.
            unsafe { Pmm::<1, 0>::new(inverted, &[]) }.err(),
            Some(PmmError::OutOfRange)
        );

        let empty = PhysFrameRange::new(start, start);
        // SAFETY: An empty extent has no allocatable frames.
        let pmm = unsafe { Pmm::<1, 0>::new(empty, &[]) }.expect("empty extent is valid");
        assert_eq!(pmm.stats().total_frames, 0);
        assert_eq!(pmm.stats().free_frames, 0);
    }

    #[test]
    fn new_rejects_overlapping_reserved_ranges() {
        let (_backing, ptr) = aligned_backing(16);
        let base = ptr as usize;
        // PR #26 round-1 review: overlapping reserved ranges would
        // double-count `reserved_count` while sharing bitmap bits,
        // leaving stats() inconsistent with the bitmap.
        let extent = PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x10000));

        // Two ranges that overlap on frame 2 (0x4000_2000).
        let overlapping = [
            PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x3000)),
            PhysFrameRange::new(PhysAddr(base + 0x2000), PhysAddr(base + 0x5000)),
        ];
        // SAFETY: The live backing is fully aligned and dedicated to this constructor.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &overlapping) };
        assert_eq!(result.err(), Some(PmmError::OverlappingReservedRanges));

        // Duplicate ranges (a stricter overlap form).
        let duplicate = [
            PhysFrameRange::new(PhysAddr(base + 0x1000), PhysAddr(base + 0x2000)),
            PhysFrameRange::new(PhysAddr(base + 0x1000), PhysAddr(base + 0x2000)),
        ];
        // SAFETY: The live backing is fully aligned and dedicated to this constructor.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &duplicate) };
        assert_eq!(result.err(), Some(PmmError::OverlappingReservedRanges));

        // Touching-but-not-overlapping ranges (`[a, b)` + `[b, c)`)
        // must NOT be rejected — half-open ranges don't overlap at
        // the boundary.
        let touching = [
            PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x2000)),
            PhysFrameRange::new(PhysAddr(base + 0x2000), PhysAddr(base + 0x4000)),
        ];
        // SAFETY: The live backing is fully aligned and dedicated to this constructor.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &touching) };
        assert!(
            result.is_ok(),
            "touching half-open ranges must NOT trigger overlap rejection"
        );
    }

    #[test]
    fn new_rejects_unaligned_extent() {
        // Unaligned start.
        let extent_bad_start = PhysFrameRange::new(PhysAddr(0x4000_0001), PhysAddr(0x4001_0000));
        // SAFETY: The malformed geometry is rejected before creating an allocator.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent_bad_start, &[]) };
        assert_eq!(result.err(), Some(PmmError::MisalignedAddress));

        // Unaligned end.
        let extent_bad_end = PhysFrameRange::new(PhysAddr(0x4000_0000), PhysAddr(0x4001_0001));
        // SAFETY: The malformed geometry is rejected before creating an allocator.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent_bad_end, &[]) };
        assert_eq!(result.err(), Some(PmmError::MisalignedAddress));
    }

    #[test]
    fn new_rejects_reserved_range_outside_extent() {
        let extent = PhysFrameRange::new(PhysAddr(0x4000_0000), PhysAddr(0x4001_0000));

        // Range entirely above extent.
        let reserved_above = [PhysFrameRange::new(
            PhysAddr(0x4002_0000),
            PhysAddr(0x4002_1000),
        )];
        // SAFETY: The malformed geometry is rejected before creating an allocator.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &reserved_above) };
        assert_eq!(result.err(), Some(PmmError::OutOfRange));

        // Range partially exceeding extent.end.
        let reserved_partial = [PhysFrameRange::new(
            PhysAddr(0x4000_F000),
            PhysAddr(0x4001_2000),
        )];
        // SAFETY: The malformed geometry is rejected before creating an allocator.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &reserved_partial) };
        assert_eq!(result.err(), Some(PmmError::OutOfRange));

        // Range below extent.start.
        let reserved_below = [PhysFrameRange::new(
            PhysAddr(0x3FFF_0000),
            PhysAddr(0x3FFF_1000),
        )];
        // SAFETY: The malformed geometry is rejected before creating an allocator.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &reserved_below) };
        assert_eq!(result.err(), Some(PmmError::OutOfRange));

        // Unaligned reserved-range bound (still within extent).
        let reserved_unaligned = [PhysFrameRange::new(
            PhysAddr(0x4000_0001),
            PhysAddr(0x4000_1000),
        )];
        // SAFETY: The malformed geometry is rejected before creating an allocator.
        let result: Result<Pmm<2, 4>, _> = unsafe { Pmm::new(extent, &reserved_unaligned) };
        assert_eq!(result.err(), Some(PmmError::MisalignedAddress));
    }

    #[test]
    fn extent_4f_fixture_sanity() {
        // Sanity-check the test fixture itself.
        let e = extent_4f();
        assert_eq!(e.frame_count(), 4);
        assert!(e.is_aligned());
        assert!(e.contains(PhysAddr(0x4000_0000)));
        assert!(e.contains(PhysAddr(0x4000_3FFF)));
        assert!(!e.contains(PhysAddr(0x4000_4000)));
    }

    // ── alloc_frame / free_frame / stats tests ─────────────────────────────────
    //
    // These tests use a host-allocated [u8; 64 KiB] backing buffer
    // and offset the PMM's "extent" to point at that buffer's
    // address. This way the frame-zeroing write_bytes lands in
    // host RAM the test harness owns — no UB even though the PMM
    // believes it's writing to the QEMU virt RAM range. The
    // bitmap math is unaffected because Pmm::new operates on the
    // extent's start/end values, not on the backing storage.

    use std::vec;
    use std::vec::Vec;

    /// Allocate a `Vec<u8>` aligned to `PAGE_SIZE` that we can use as
    /// the PMM's "extent" backing storage. Returns the raw pointer
    /// + the Vec (kept alive for the test).
    fn aligned_backing(frames: usize) -> (Vec<u8>, *mut u8) {
        let bytes = frames.checked_mul(4096).expect("test math overflow");
        let alloc = bytes.checked_add(4096).expect("test math overflow");
        let mut v: Vec<u8> = vec![0u8; alloc];
        let raw = v.as_mut_ptr();
        let aligned = ((raw as usize + 4095) & !4095) as *mut u8;
        (v, aligned)
    }

    /// # Safety
    ///
    /// The aligned backing must stay live and exclusive until simulated
    /// use of the allocator and all of its frames ends.
    unsafe fn pmm_over_backing(
        backing_ptr: *mut u8,
        frames: usize,
        reserved: &[(usize, usize)],
    ) -> Pmm<2, 4> {
        let base = backing_ptr as usize;
        let extent = PhysFrameRange::new(PhysAddr(base), PhysAddr(base + frames * 4096));
        let reserved_ranges: Vec<PhysFrameRange> = reserved
            .iter()
            .map(|&(start_off, end_off)| {
                PhysFrameRange::new(
                    PhysAddr(base + start_off * 4096),
                    PhysAddr(base + end_off * 4096),
                )
            })
            .collect();
        // SAFETY: The caller provides the aligned, exclusive backing extent.
        unsafe { Pmm::new(extent, &reserved_ranges) }.expect("Pmm::new must succeed")
    }

    #[test]
    fn serialized_claims_survive_contention_exhaustion_wrap_and_reuse() {
        use super::PmmStats;
        use crate::sync::{Busy, IrqLock};
        use tyrne_hal::PAGE_SIZE;
        use tyrne_test_hal::FakeCpu;

        let (_buf, ptr) = aligned_backing(16);
        // SAFETY: Backing is live and exclusively transferred through the
        // lock until all threads join and claims end. A physical address
        // alone cannot establish this. Audit: UNSAFE-2026-0026.
        let pmm = unsafe { pmm_over_backing(ptr, 16, &[(0, 2), (7, 9)]) };
        let lock = IrqLock::new(pmm);
        let cpu = FakeCpu::new();
        let base = ptr as usize;
        let mut claims = Vec::new();
        std::thread::scope(|scope| {
            // A quota of three forces four distinct owners. All issued
            // frames stay live through the join, regardless of interleaving.
            let mut workers = Vec::new();
            for id in 0..4 {
                let lock = &lock;
                workers.push(scope.spawn(move || {
                    let local = FakeCpu::with_core_id(id);
                    let mut held = Vec::new();
                    while held.len() < 3 {
                        match lock.try_with(&local, Pmm::alloc_frame) {
                            Err(Busy) => std::thread::yield_now(),
                            Ok(Some(frame)) => held.push(frame),
                            Ok(None) => panic!("premature exhaustion"),
                        }
                    }
                    assert!(local.irqs_enabled());
                    held
                }));
            }
            for worker in workers {
                claims.extend(worker.join().expect("worker"));
            }
        });
        claims.sort_by_key(|frame| frame.as_usize());
        let indices: Vec<_> = claims
            .iter()
            .map(|frame| (frame.as_usize() - base) / PAGE_SIZE)
            .collect();
        assert_eq!(indices, [2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15]);
        lock.try_with(&cpu, |pmm| {
            assert_eq!(
                pmm.stats(),
                PmmStats {
                    total_frames: 16,
                    reserved_frames: 4,
                    allocated_frames: 12,
                    free_frames: 0
                }
            );
            assert_eq!(pmm.alloc_frame(), None);
        })
        .expect("exhausted");
        let first = claims.remove(0);
        // Transfer the claim to a different worker. No allocation or
        // mapping may retain access once that worker relinquishes it.
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let peer = FakeCpu::with_core_id(4);
                let address = first.as_usize() as *mut u8;
                // SAFETY: This worker owns the live page. A numeric frame
                // alone cannot establish the last use. Audit: UNSAFE-2026-0026.
                unsafe { address.write_bytes(0xab, PAGE_SIZE) };
                lock.try_with(&peer, |pmm| {
                    // SAFETY: Last use above, no mappings or readers.
                    // Caller proof required. Audit: UNSAFE-2026-0026.
                    unsafe { pmm.free_frame(first) }.expect("last use");
                })
                .expect("exclusive");
            });
        });
        lock.try_with(&cpu, |pmm| {
            let address = first.as_usize() as *mut u8;
            assert_eq!(pmm.hint, 2);
            // Force the otherwise defensive wrap branch.
            pmm.hint = 15;
            assert_eq!(pmm.alloc_frame(), Some(first));
            // SAFETY: The entire initialized page is exclusively reclaimed.
            // Raw examination verifies the zero-fill. Audit: UNSAFE-2026-0026.
            let page = unsafe { core::slice::from_raw_parts(address, PAGE_SIZE) };
            assert!(page.iter().all(|byte| *byte == 0));
            claims.push(first);
            for frame in claims {
                // SAFETY: Distinct claims, all workers joined, no live
                // mappings or readers. Free requires this witness.
                // Audit: UNSAFE-2026-0026.
                unsafe { pmm.free_frame(frame) }.expect("release");
            }
            assert_eq!(pmm.stats().free_frames, 12);
            assert_eq!(pmm.stats().allocated_frames, 0);
            assert_eq!(pmm.bitmap, [0b1000_0011, 1]);
        })
        .expect("exclusive");
    }

    #[test]
    fn alloc_frame_returns_first_free_and_zeroes_payload() {
        let (_buf, ptr) = aligned_backing(16);
        // Pre-poison the backing with non-zero bytes so we can
        // assert the alloc actually zero-fills.
        //
        // SAFETY:
        // (a) **Why unsafe is required.** `core::ptr::write_bytes` is
        //     `unsafe fn` — the compiler cannot statically prove that
        //     `ptr` points to `count` writable bytes; the obligation
        //     falls on the caller.
        // (b) **Invariants upheld.** `ptr` is the page-aligned head
        //     of a host-allocated `Vec<u8>` of `(16 + 1) * 4096` bytes
        //     (`aligned_backing`'s contract), kept alive by `_buf` for
        //     the full duration of this test (the `_` prefix prevents
        //     Rust from dropping the Vec early). The `16 * 4096`
        //     write length lands entirely inside the Vec's payload
        //     (alignment slack is at the head, not at the tail). No
        //     other reference to the Vec's interior exists at this
        //     point — `aligned_backing` returned the raw pointer
        //     alongside the owning Vec, and we hold both bindings.
        // (c) **Why a safer alternative was rejected.** Constructing
        //     a `&mut [u8; 16 * 4096]` from the raw pointer would
        //     itself require `unsafe` (`core::slice::from_raw_parts_mut`),
        //     produce the same audit obligation, and add a wrapper
        //     that hides the raw operation from reviewers. `write_bytes`
        //     is the minimal expression of "fill PMM-backing host
        //     memory with a poison pattern" for the zero-fill
        //     regression test below.
        unsafe {
            core::ptr::write_bytes(ptr, 0xA5u8, 16 * 4096);
        }
        // Reserve frame 0; alloc should return frame 1.
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 16, &[(0, 1)]) };

        let frame = pmm.alloc_frame().expect("alloc must succeed");
        let expected_pa = PhysAddr(ptr as usize + 4096);
        assert_eq!(frame.addr(), expected_pa);

        // Verify the returned frame is zeroed.
        let returned_ptr = frame.as_usize() as *const u8;
        for off in 0..4096 {
            // SAFETY:
            // (a) The dereference `*returned_ptr.add(off)` requires
            //     `unsafe` because raw-pointer reads are not
            //     statically bounds-checked.
            // (b) `returned_ptr` is the PA of a `PhysFrame` the PMM
            //     just returned from the same `aligned_backing` Vec
            //     this test owns (kept alive by `_buf`); the entire
            //     4 KiB page is in-bounds for the host allocation,
            //     and `off ∈ [0, 4096)` stays within that page.
            // (c) Materialising a `&[u8; 4096]` slice would require
            //     `slice::from_raw_parts` which is also `unsafe` and
            //     hides the per-byte read pattern that's load-
            //     bearing for the zero-fill assertion.
            let byte = unsafe { *returned_ptr.add(off) };
            assert_eq!(byte, 0u8, "alloc_frame must zero-fill (off={off})");
        }

        // Counters updated.
        let stats = pmm.stats();
        assert_eq!(stats.allocated_frames, 1);
        assert_eq!(stats.free_frames, 14);
        assert_eq!(stats.reserved_frames, 1);
    }

    #[test]
    fn free_frame_clears_bit_and_rewinds_hint() {
        let (_buf, ptr) = aligned_backing(16);
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 16, &[]) };

        let f1 = pmm.alloc_frame().expect("alloc 1");
        let f2 = pmm.alloc_frame().expect("alloc 2");
        let f3 = pmm.alloc_frame().expect("alloc 3");
        // hint is now at 3 (after f3 = idx 2).
        assert!(pmm.hint >= 3);

        // Free f1 (idx 0). Hint should rewind to 0.
        // SAFETY: the test owns this frame and never installed a mapping.
        unsafe { pmm.free_frame(f1) }.expect("free f1");
        assert_eq!(pmm.hint, 0);

        // Next alloc should return f1 again.
        let f1_again = pmm.alloc_frame().expect("alloc after free");
        assert_eq!(f1_again, f1);

        // Free f2 + f3 to clean up.
        // SAFETY: the test owns this frame and never installed a mapping.
        unsafe { pmm.free_frame(f2) }.expect("free f2");
        // SAFETY: the test owns this frame and never installed a mapping.
        unsafe { pmm.free_frame(f3) }.expect("free f3");

        let stats = pmm.stats();
        assert_eq!(stats.allocated_frames, 1);
        assert_eq!(stats.free_frames, 15);
    }

    #[test]
    fn free_frame_rejects_double_free_and_reserved() {
        let (_buf, ptr) = aligned_backing(16);
        let base = ptr as usize;

        // Reserve frame 0.
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 16, &[(0, 1)]) };

        // Reserved frame: free should reject.
        let reserved_frame = PhysFrame::from_aligned(PhysAddr(base)).expect("aligned");
        assert_eq!(
            // SAFETY: the frame is reserved or already free and will be rejected.
            unsafe { pmm.free_frame(reserved_frame) },
            Err(PmmError::DoubleFree),
            "free of reserved frame must be DoubleFree"
        );

        // Already-free frame: free should reject.
        let already_free = PhysFrame::from_aligned(PhysAddr(base + 4096)).expect("aligned");
        assert_eq!(
            // SAFETY: the frame is reserved or already free and will be rejected.
            unsafe { pmm.free_frame(already_free) },
            Err(PmmError::DoubleFree),
            "free of never-allocated frame must be DoubleFree"
        );

        // Counters unchanged.
        let stats = pmm.stats();
        assert_eq!(stats.reserved_frames, 1);
        assert_eq!(stats.allocated_frames, 0);
        assert_eq!(stats.free_frames, 15);
    }

    #[test]
    fn alloc_frame_returns_none_when_exhausted() {
        let (_buf, ptr) = aligned_backing(4);
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 4, &[]) };

        // Allocate every frame.
        let _f0 = pmm.alloc_frame().expect("alloc 0");
        let _f1 = pmm.alloc_frame().expect("alloc 1");
        let _f2 = pmm.alloc_frame().expect("alloc 2");
        let _f3 = pmm.alloc_frame().expect("alloc 3");

        // Next alloc must return None.
        assert_eq!(pmm.alloc_frame(), None);
        assert_eq!(pmm.stats().free_frames, 0);
        assert_eq!(pmm.stats().allocated_frames, 4);
    }

    #[test]
    fn alloc_frame_recovers_after_free_under_exhaustion() {
        let (_buf, ptr) = aligned_backing(4);
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 4, &[]) };

        let f0 = pmm.alloc_frame().expect("alloc 0");
        let _f1 = pmm.alloc_frame().expect("alloc 1");
        let _f2 = pmm.alloc_frame().expect("alloc 2");
        let _f3 = pmm.alloc_frame().expect("alloc 3");
        assert_eq!(pmm.alloc_frame(), None);

        // Free f0; alloc should return it.
        // SAFETY: the test owns this frame and never installed a mapping.
        unsafe { pmm.free_frame(f0) }.expect("free f0");
        let f0_again = pmm.alloc_frame().expect("alloc after free");
        assert_eq!(f0_again, f0);
    }

    #[test]
    fn stats_parity_with_bitmap_bit_count() {
        let (_buf, ptr) = aligned_backing(16);
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 16, &[(0, 2)]) };

        let _f0 = pmm.alloc_frame().expect("alloc 0");
        let _f1 = pmm.alloc_frame().expect("alloc 1");
        let f2 = pmm.alloc_frame().expect("alloc 2");
        // SAFETY: the test owns this frame and never installed a mapping.
        unsafe { pmm.free_frame(f2) }.expect("free f2");

        // Count set bits in bitmap (16 bits / 2 bytes).
        let mut set_bits: usize = 0;
        for byte in &pmm.bitmap {
            set_bits += byte.count_ones() as usize;
        }
        // 2 reserved + 2 still-allocated = 4 set bits.
        assert_eq!(set_bits, 4);

        let stats = pmm.stats();
        // Cached counters must agree with the bitmap.
        assert_eq!(
            stats.reserved_frames + stats.allocated_frames,
            set_bits,
            "cached counters must match bitmap bit-count"
        );
        assert_eq!(stats.total_frames, 16);
        assert_eq!(stats.free_frames, 16 - set_bits);
    }

    #[test]
    fn free_frame_reserved_check_iterates_only_populated_slots() {
        let (_buf, ptr) = aligned_backing(16);
        // Only 1 reserved range out of R=4 slots; remaining 3 slots
        // are None. The defensive scan must skip None slots
        // (treating them as "no reservation"), not as wildcards.
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 16, &[(0, 1)]) };

        // Allocate a non-reserved frame.
        let f = pmm.alloc_frame().expect("alloc");
        // Free should succeed (the None slots in reserved_ranges
        // must NOT cause the defensive scan to reject this PA).
        assert_eq!(
            // SAFETY: the frame is reserved or already free and will be rejected.
            unsafe { pmm.free_frame(f) },
            Ok(()),
            "non-reserved frame must free OK even when R=4 has None slots"
        );
    }

    #[test]
    fn alloc_frame_implements_frame_provider() {
        // Exercise the trait method via &mut dyn FrameProvider so the
        // impl integration is pinned (catches accidental signature
        // drift between Pmm::alloc_frame and FrameProvider::alloc_frame).
        use tyrne_hal::FrameProvider;

        let (_buf, ptr) = aligned_backing(4);
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 4, &[]) };

        let provider: &mut dyn FrameProvider = &mut pmm;
        let f0 = provider.alloc_frame().expect("alloc via dyn trait");
        let f1 = provider.alloc_frame().expect("alloc 2 via dyn trait");
        assert_ne!(f0, f1);

        // Three more allocs (total 4 = capacity) then None.
        let _f2 = provider.alloc_frame().expect("alloc 3");
        let _f3 = provider.alloc_frame().expect("alloc 4");
        assert_eq!(provider.alloc_frame(), None);
    }

    // ── `could_yield_pa_overlapping` conservatism regression ──────────────────

    #[test]
    fn could_yield_pa_overlapping_treats_allocated_frame_as_yieldable() {
        // PR #31 review-round 5 P2 regression: the helper queries
        // extent + reserved-ranges only — it deliberately does NOT
        // consult the bitmap to filter out currently-`Allocated`
        // frames. A staging region overlapping an Allocated frame is
        // therefore reported as a yield candidate (conservative
        // over-approximation), even though the very next
        // `alloc_frame()` cannot return that exact frame until it is
        // freed. The conservatism is load-bearing: the staged region
        // becomes a yield candidate the moment the owner calls
        // `free_frame`, so the soundness argument stays independent
        // of allocation timing.
        let (_buf, ptr) = aligned_backing(4);
        let base = ptr as usize;
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 4, &[]) };

        // Allocate frame 0; the bitmap bit at index 0 is now set,
        // so `alloc_frame()` cannot return frame 0 again until it is
        // freed.
        let frame0 = pmm.alloc_frame().expect("alloc must succeed");
        assert_eq!(frame0.as_usize(), base);
        assert_eq!(pmm.stats().allocated_frames, 1);
        assert_eq!(pmm.stats().free_frames, 3);

        // The helper STILL reports frame 0 as a possible yield —
        // because it doesn't consult the bitmap. This is the
        // documented conservatism (over-approximation).
        let allocated_range = base..base.saturating_add(4096);
        assert!(
            pmm.could_yield_pa_overlapping(
                PhysAddr(allocated_range.start)..PhysAddr(allocated_range.end)
            ),
            "helper must over-conservatively report an Allocated \
             frame as a yield candidate (regardless of the live \
             bitmap bit)"
        );

        // Reserved frames are excluded, so the conservatism does
        // NOT extend to reserved-range coverage. Build a second PMM
        // with frame 0 reserved (offset (0, 1) in frame-index terms)
        // and check the negative case.
        let (_buf2, ptr2) = aligned_backing(4);
        let base2 = ptr2 as usize;
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let pmm2 = unsafe { pmm_over_backing(ptr2, 4, &[(0, 1)]) };
        assert!(
            !pmm2.could_yield_pa_overlapping(PhysAddr(base2)..PhysAddr(base2.saturating_add(4096))),
            "helper must exclude reserved-range frames"
        );
    }

    #[test]
    fn free_frame_rejects_pa_outside_extent() {
        let (_buf, ptr) = aligned_backing(16);
        let base = ptr as usize;
        // SAFETY: the dedicated host buffer is held until the test finishes.
        let mut pmm = unsafe { pmm_over_backing(ptr, 16, &[]) };

        // PA below extent.start.
        let below = PhysFrame::from_aligned(PhysAddr(base.saturating_sub(4096))).expect("aligned");
        // SAFETY: this frame is outside the extent and will be rejected.
        assert_eq!(unsafe { pmm.free_frame(below) }, Err(PmmError::OutOfRange));

        // PA at/above extent.end.
        let above = PhysFrame::from_aligned(PhysAddr(base + 16 * 4096)).expect("aligned");
        // SAFETY: this frame is outside the extent and will be rejected.
        assert_eq!(unsafe { pmm.free_frame(above) }, Err(PmmError::OutOfRange));

        // Counters unchanged.
        let stats = pmm.stats();
        assert_eq!(stats.allocated_frames, 0);
        assert_eq!(stats.free_frames, 16);
    }

    // ── MR-010: interval-arithmetic refactor is behaviour-preserving ──────────

    /// Reference implementation of the *former* per-frame
    /// `could_yield_pa_overlapping` algorithm (the one MR-010 replaced).
    /// Clips `pa_range` to the extent and walks every covered frame
    /// index, returning `true` on the first frame whose base PA is not
    /// inside any populated reserved range. The equivalence test below
    /// asserts the production interval-arithmetic implementation agrees
    /// with this byte-for-byte across a spread of inputs.
    fn could_yield_pa_overlapping_per_frame<const N: usize, const R: usize>(
        pmm: &Pmm<N, R>,
        pa_range: core::ops::Range<usize>,
    ) -> bool {
        const PAGE: usize = 4096;
        if pa_range.start >= pa_range.end {
            return false;
        }
        let extent_start = pmm.extent.start.0;
        let extent_end = pmm.extent.end.0;
        if pa_range.end <= extent_start || pa_range.start >= extent_end {
            return false;
        }
        let clipped_start = pa_range.start.max(extent_start);
        let clipped_end = pa_range.end.min(extent_end);
        let start_idx = (clipped_start - extent_start) / PAGE;
        let end_idx = (clipped_end - extent_start).div_ceil(PAGE);
        for idx in start_idx..end_idx {
            let frame_pa = extent_start + idx * PAGE;
            let frame_addr = PhysAddr(frame_pa);
            let in_reserved = pmm
                .reserved_ranges
                .iter()
                .flatten()
                .any(|r| r.contains(frame_addr));
            if !in_reserved {
                return true;
            }
        }
        false
    }

    #[test]
    fn could_yield_pa_overlapping_interval_equals_perframe() {
        // MR-010 (master review 2026-05-22): the per-frame loop was
        // replaced with O(R) interval arithmetic. This pins that the
        // new implementation is *behaviour-preserving* — it must return
        // the identical answer as the old per-frame walk for every
        // query, so the security-relevant non-overlap guarantee
        // task_loader rides (UNSAFE-2026-0027) is unchanged.
        let (_buf, ptr) = aligned_backing(16);
        let base = ptr as usize;
        let page = 4096usize;

        // A spread of reserved-range layouts to exercise every branch:
        // none reserved; head reserved; tail reserved; an interior
        // island; two disjoint islands; and the whole extent reserved.
        let layouts: &[&[(usize, usize)]] = &[
            &[],
            &[(0, 1)],
            &[(15, 16)],
            &[(4, 6)],
            &[(2, 4), (8, 12)],
            &[(0, 16)],
        ];

        for layout in layouts {
            // SAFETY: the dedicated host buffer is held until the test finishes.
            let pmm = unsafe { pmm_over_backing(ptr, 16, layout) };

            // A spread of query ranges, expressed as byte offsets from
            // `base` so the cases are layout-independent: empty,
            // single frame, sub-page, page-straddling, full extent,
            // a range entirely below / above the extent, a range
            // straddling the lower / upper extent boundary, an inverted
            // range, and unaligned endpoints.
            let queries: &[core::ops::Range<usize>] = &[
                // Empty range (start == end).
                base..base,
                // Inverted range (start > end).
                (base + page)..base,
                // Single first frame.
                base..(base + page),
                // Single last frame.
                (base + 15 * page)..(base + 16 * page),
                // Interior single frame.
                (base + 5 * page)..(base + 6 * page),
                // Sub-page span inside frame 5.
                (base + 5 * page + 8)..(base + 5 * page + 16),
                // Two-frame span straddling a page boundary.
                (base + 3 * page + 100)..(base + 5 * page - 100),
                // The whole extent.
                base..(base + 16 * page),
                // Wholly below the extent.
                (base - 8 * page)..(base - 4 * page),
                // Wholly above the extent.
                (base + 20 * page)..(base + 24 * page),
                // Straddling the lower extent boundary.
                (base - 2 * page)..(base + 2 * page),
                // Straddling the upper extent boundary.
                (base + 14 * page)..(base + 18 * page),
                // Unaligned endpoints inside the extent.
                (base + page + 1)..(base + 7 * page - 1),
            ];

            for q in queries {
                let interval = pmm.could_yield_pa_overlapping(PhysAddr(q.start)..PhysAddr(q.end));
                let per_frame = could_yield_pa_overlapping_per_frame(&pmm, q.clone());
                assert_eq!(
                    interval, per_frame,
                    "interval-arithmetic result must equal the per-frame \
                     reference for layout {layout:?} query {q:?}"
                );
            }
        }
    }

    // ── C2-005: Pmm::new bitmap-size invariant ────────────────────────────────

    #[test]
    fn new_rejects_extent_larger_than_bitmap() {
        // The `total_frames <= N * 8` guard is the single invariant that
        // keeps `set_bit`/`read_bit`/`clear_bit` from indexing
        // `bitmap[byte]` out of bounds. `Pmm<1, _>` holds 1 byte = 8
        // bits; a 16-frame extent needs 16 bits → must be rejected with
        // OutOfRange (an init-time "BSP picked too small an N" error).
        let extent = PhysFrameRange::new(PhysAddr(0x4000_0000), PhysAddr(0x4001_0000));
        assert_eq!(extent.frame_count(), 16);
        // SAFETY: The malformed geometry is rejected before creating an allocator.
        let result: Result<Pmm<1, 4>, _> = unsafe { Pmm::new(extent, &[]) };
        assert_eq!(
            result.err(),
            Some(PmmError::OutOfRange),
            "an extent larger than N*8 bits must be rejected"
        );

        // Exact-fit boundary: an 8-frame extent fills `Pmm<1, _>`'s 8
        // bits exactly and must succeed.
        let (_backing, ptr) = aligned_backing(8);
        let base = ptr as usize;
        let exact = PhysFrameRange::new(PhysAddr(base), PhysAddr(base + 0x8000));
        assert_eq!(exact.frame_count(), 8);
        // SAFETY: The live backing is fully aligned and dedicated to this constructor.
        let ok: Result<Pmm<1, 4>, _> = unsafe { Pmm::new(exact, &[]) };
        assert!(
            ok.is_ok(),
            "an extent of exactly N*8 frames must fit the bitmap"
        );
    }
}
