//! Diagnostic allocator that prints stacks for large requests during raw execution.
//! Backtrace/report allocations are excluded with a thread-local recursion guard.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static MINIMUM: Cell<usize> = const { Cell::new(4096) };
}

pub struct Tracer;

fn trace(bytes: usize) {
    if bytes < MINIMUM.with(Cell::get) || !ACTIVE.with(|active| active.replace(false)) {
        return;
    }
    eprintln!(
        "ALLOCATION {bytes}\n{}\nEND ALLOCATION",
        std::backtrace::Backtrace::force_capture()
    );
    ACTIVE.with(|active| active.set(true));
}

unsafe impl GlobalAlloc for Tracer {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            trace(layout.size());
        }
        pointer
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            trace(layout.size());
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let next = unsafe { System.realloc(pointer, layout, size) };
        if !next.is_null() {
            trace(size);
        }
        next
    }
}

pub fn start(minimum: usize) {
    MINIMUM.with(|value| value.set(minimum));
    ACTIVE.with(|active| active.set(true));
}

pub fn stop() {
    ACTIVE.with(|active| active.set(false));
}
