//! QEMU virt physical memory values shared with the linker by the build script.

/// First physical address managed by the PMM.
pub(crate) const PMM_EXTENT_START: usize = 0x4000_0000;
/// Exclusive end of the PMM extent, 128 MiB above its start.
pub(crate) const PMM_EXTENT_END: usize = 0x4800_0000;
/// First physical address of the kernel image.
pub(crate) const KERNEL_IMAGE_START: usize = 0x4008_0000;
/// Offset between kernel load and link addresses.
pub(crate) const KERNEL_LINK_OFFSET: u64 = 0xFFFF_FFFF_0000_0000;
