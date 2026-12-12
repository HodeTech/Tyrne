//! EL1 geometry regression and a separate private same-VA switch fixture.

use tyrne_hal::{
    Console, FrameProvider, MappingFlags, Mmu, MmuError, PhysAddr, PhysFrame, VirtAddr, PAGE_SIZE,
};

use crate::{mmu::QemuVirtMmu, BspPmm};

struct ScratchFrames<'a> {
    pmm: &'a mut BspPmm,
    // A root and data frame, plus three intermediate tables for each end of TTBR0.
    owned: [Option<PhysFrame>; 10],
    requests: usize,
}

// SAFETY: each frame comes from the exclusively borrowed PMM, which provides
// unique, initialized, directly mapped backing. The array records identities
// for reclamation after the private root and its mappings cease use. An opaque
// host provider would leave the production walker and its allocation path untested.
// Audit: UNSAFE-2026-0034.
unsafe impl FrameProvider for ScratchFrames<'_> {
    fn alloc_frame(&mut self) -> Option<PhysFrame> {
        self.requests += 1;
        let slot = self.owned.iter_mut().find(|slot| slot.is_none())?;
        let frame = self.pmm.alloc_frame()?;
        *slot = Some(frame);
        Some(frame)
    }
}

#[allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a failed assertion in the opt-in CI regression must stop this test boot"
)]
pub(crate) fn run(pmm: &mut BspPmm, console: &dyn Console) {
    const TTBR0_END: usize = 1 << 48;
    const IPS_END: usize = 1 << 40;

    let before = pmm.stats();
    let mut frames = ScratchFrames {
        pmm,
        owned: [None; 10],
        requests: 0,
    };
    let root = frames.alloc_frame().expect("scratch root frame");
    let data = frames.alloc_frame().expect("scratch data frame");
    let mmu = QemuVirtMmu::new();

    {
        // SAFETY: PMM allocated and initialized this exclusive, direct-mapped
        // root. This scope owns the entire translation tree and never installs
        // it in TTBR0. A synthetic root identity has no pages for the real
        // software walker to read or write. Audit: UNSAFE-2026-0034.
        let mut space = unsafe { mmu.create_address_space(root) };
        let low = VirtAddr(0);
        let last = VirtAddr(TTBR0_END - PAGE_SIZE);
        // A virgin L0 branch detects an intermediate allocation attempt.
        let unused = VirtAddr(1 << 39);
        let invalid = VirtAddr(TTBR0_END);
        let invalid_cold = VirtAddr(TTBR0_END + unused.0);
        let bad_pa = PhysFrame::from_aligned(PhysAddr(IPS_END)).expect("aligned IPS boundary");
        let last_pa =
            PhysFrame::from_aligned(PhysAddr(IPS_END - PAGE_SIZE)).expect("aligned final IPS page");
        let beyond_direct_map =
            PhysFrame::from_aligned(PhysAddr(1 << 32)).expect("aligned direct-map boundary");
        let flags = MappingFlags::WRITE;

        check_frozen(mmu, &mut space, data, &mut frames);

        // The final representable PA is a descriptor witness only. This root
        // is never activated and no leaf address is dereferenced.
        for (va, frame) in [(low, data), (last, last_pa)] {
            mmu.map(&mut space, va, frame, flags, &mut frames)
                .expect("in-range scratch map")
                .ignore();
        }
        mmu.invalidate_tlb_all();
        assert_eq!(mmu.translate(&space, low), Ok((data, flags)));
        assert_eq!(
            mmu.translate(&space, VirtAddr(TTBR0_END - 1)),
            Ok((last_pa, flags))
        );

        let mapped = frames.pmm.stats();
        let requests = frames.requests;
        assert_eq!(
            mmu.map(
                &mut space,
                invalid,
                last_pa,
                MappingFlags::empty(),
                &mut frames
            )
            .err(),
            Some(MmuError::AddressOutOfRange),
        );
        assert_eq!(
            mmu.map(&mut space, invalid_cold, data, flags, &mut frames)
                .err(),
            Some(MmuError::AddressOutOfRange),
        );
        // A typed numeric PA outside this IPS is never dereferenced or installed.
        assert_eq!(
            mmu.map(&mut space, unused, bad_pa, flags, &mut frames)
                .err(),
            Some(MmuError::AddressOutOfRange),
        );
        assert_eq!(
            mmu.map(
                &mut space,
                unused,
                beyond_direct_map,
                MappingFlags::USER,
                &mut frames
            )
            .err(),
            Some(MmuError::AddressOutOfRange),
        );
        assert_eq!(
            mmu.unmap(&mut space, invalid).err(),
            Some(MmuError::AddressOutOfRange)
        );
        assert_eq!(
            mmu.translate(&space, invalid),
            Err(MmuError::AddressOutOfRange)
        );
        assert_eq!(mmu.translate(&space, unused), Err(MmuError::NotMapped));
        assert_eq!(mmu.translate(&space, low), Ok((data, flags)));
        assert_eq!(mmu.translate(&space, last), Ok((last_pa, flags)));
        assert_eq!(frames.requests, requests);
        assert_eq!(frames.pmm.stats(), mapped);

        for (va, frame) in [(last, last_pa), (low, data)] {
            let (token, removed) = mmu.unmap(&mut space, va).expect("in-range scratch unmap");
            assert_eq!(removed, frame);
            token.ignore();
        }
        mmu.invalidate_tlb_all();
    }

    for frame in frames.owned.into_iter().flatten() {
        // SAFETY: both leaves are unmapped and invalidation is complete.
        // The never-installed scratch address space is out of scope and its
        // table references are dead. Each frame is an original allocation
        // from this PMM and appears once. Retaining the frames would leave
        // test allocations behind when ordinary boot continues.
        // Audit: UNSAFE-2026-0034.
        unsafe { frames.pmm.free_frame(frame) }.expect("release scratch frame");
    }
    assert_eq!(frames.pmm.stats(), before);
    check_switch(pmm);
    assert_eq!(pmm.stats(), before);
    console.write_bytes(b"tyrne: private roots A B A and empty denial passed\n");
    console.write_bytes(b"tyrne: MMU address range regression passed\n");
}

#[allow(clippy::expect_used, reason = "linker invariant in the EL1 fixture")]
fn check_frozen(
    mmu: QemuVirtMmu,
    space: &mut crate::mmu::QemuVirtAddressSpace,
    data: PhysFrame,
    frames: &mut ScratchFrames<'_>,
) {
    // ADR-0050. Reject through copies of both physical roots.
    // A cold branch would allocate, a shared branch would reach L2.
    let unused = VirtAddr(1 << 39);
    let invalid = VirtAddr(1 << 48);
    let flags = MappingFlags::WRITE;
    let invalid_flags = MappingFlags::DEVICE | MappingFlags::EXECUTE;
    let requests = frames.requests;
    for root in crate::mmu::bootstrap_roots() {
        let frame = PhysFrame::from_aligned(root).expect("aligned bootstrap root");
        // SAFETY: Both linker-reserved roots were populated by bootstrap
        // and remain live. Only this constructor preserves the populated
        // descriptors. Audit: UNSAFE-2026-0034.
        let frozen = unsafe { crate::mmu::QemuVirtAddressSpace::from_existing_root(frame) };
        let mut copy = frozen;
        assert_eq!(
            mmu.map(&mut copy, invalid, data, invalid_flags, frames)
                .err(),
            Some(MmuError::AddressOutOfRange)
        );
        assert_eq!(
            mmu.map(&mut copy, unused, data, invalid_flags, frames)
                .err(),
            Some(MmuError::InvalidFlags)
        );
        assert_eq!(
            mmu.map(
                &mut copy,
                unused,
                data,
                MappingFlags::DEVICE | MappingFlags::USER,
                frames
            )
            .err(),
            Some(MmuError::InvalidFlags)
        );
        assert_eq!(
            mmu.map(&mut copy, unused, data, flags, frames).err(),
            Some(MmuError::ProtectedTable)
        );
        assert_eq!(
            mmu.unmap(&mut copy, VirtAddr(invalid.0 + 1)).err(),
            Some(MmuError::MisalignedAddress)
        );
        assert_eq!(
            mmu.unmap(&mut copy, invalid).err(),
            Some(MmuError::AddressOutOfRange)
        );
        assert_eq!(
            mmu.unmap(&mut copy, VirtAddr(0x4000_0000)).err(),
            Some(MmuError::ProtectedTable)
        );
        assert_eq!(
            mmu.map(space, unused, frame, flags, frames).err(),
            Some(MmuError::ProtectedTable)
        );
    }
    assert_eq!(frames.requests, requests);
}

#[allow(
    clippy::expect_used,
    reason = "isolated guest fixture requires ten available pages"
)]
fn check_switch(pmm: &mut BspPmm) {
    let mut frames = ScratchFrames {
        pmm,
        owned: [None; 10],
        requests: 0,
    };
    let va = VirtAddr(0x0080_0000);
    let mmu = QemuVirtMmu::new();
    {
        let mut make = |sentinel: u64| {
            let root = frames.alloc_frame().expect("switch root");
            let leaf = frames.alloc_frame().expect("switch leaf");
            let high = tyrne_hal::phys_to_kernel_va(leaf.addr()).0;
            // SAFETY: Exclusive allocated zero root and writable leaf,
            // both direct mapped. Only assembly can initialize the physical
            // sentinel through its high alias. Audit: UNSAFE-2026-0039.
            let mut space = unsafe {
                core::arch::asm!("str {v}, [{p}]", v=in(reg) sentinel, p=in(reg) high, options(nostack));
                mmu.create_address_space(root)
            };
            mmu.map(&mut space, va, leaf, MappingFlags::WRITE, &mut frames)
                .expect("private leaf")
                .ignore();
            space
        };
        let a = make(0x1122);
        let b = make(0x3344);
        for (space, value) in [(&a, 0x1122), (&b, 0x3344), (&a, 0x1122)] {
            mmu.activate(space);
            let observed: u64;
            // SAFETY: The selected live root maps this aligned EL1 VA to
            // the initialized exclusive leaf. A software walk cannot test
            // cached hardware reads. Audit: UNSAFE-2026-0039.
            unsafe {
                core::arch::asm!("ldr {v}, [{p}]", v=out(reg) observed, p=in(reg) va.0, options(nostack));
            }
            assert_eq!(observed, value);
        }
        crate::mmu::activate_empty();
        let par: u64;
        // SAFETY: This isolated, masked EL1 test has no live PAR user.
        // AT translates without dereferencing the now absent mapping.
        // No safe intrinsic exists. Audit: UNSAFE-2026-0039.
        unsafe {
            core::arch::asm!("at s1e1r, {p}", "isb", "mrs {v}, par_el1",
                p=in(reg) va.0, v=out(reg) par, options(nostack));
        }
        assert_eq!(par & 1, 1);
        for mut space in [a, b] {
            mmu.unmap(&mut space, va)
                .expect("remove switch leaf")
                .0
                .ignore();
        }
        mmu.invalidate_tlb_all();
        crate::mmu::finish_switch_test();
    }
    for frame in frames.owned.into_iter().flatten() {
        // SAFETY: Boot owns every tracked allocation once. Both roots
        // are inactive, all translations invalidated, no live raw access.
        // Retaining them would consume test pages. Audit: UNSAFE-2026-0039.
        unsafe { frames.pmm.free_frame(frame) }.expect("release private switch frames");
    }
}
