//! Quite frankly, this whole file is questionable. Ah well.

use super::*;

use alloc::alloc::{GlobalAlloc, Layout};
use core::{mem::MaybeUninit, ptr::NonNull};

#[global_allocator]
static ALLOCATOR: Allocator = Allocator(GlobalState::new(linked_list_allocator::Heap::empty()));

struct Allocator(GlobalState<linked_list_allocator::Heap>);

// SAFETY: GBA is single-core and we don't do allocation in interrupts
unsafe impl Send for Allocator {}
unsafe impl Sync for Allocator {}

unsafe impl GlobalAlloc for Allocator {
    #[inline]
    #[track_caller]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.0
            .get_mut_unchecked()
            .allocate_first_fit(layout)
            .unwrap()
            .as_ptr()
    }
    #[inline]
    #[track_caller]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.0
            .get_mut_unchecked()
            .deallocate(NonNull::new(ptr).unwrap(), layout)
    }
}

#[inline(never)]
pub fn init() {
    #[link_section = ".ewram"]
    static HEAP: GlobalState<[MaybeUninit<u8>; 32 * 1024]> =
        GlobalState::new(MaybeUninit::uninit().transpose());
    unsafe {
        ALLOCATOR
            .0
            .get_mut_unchecked()
            .init_from_slice(HEAP.get_mut_unchecked());
    }
}
