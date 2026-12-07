//! Separate instrumentation build; allocation results are not timing evidence.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

#[derive(Clone, Copy, Default)]
struct Counts {
    active: bool,
    calls: u64,
    bytes: u64,
    live: u64,
    base: u64,
    peak: u64,
}
thread_local! { static COUNTS: Cell<Counts> = Cell::new(Counts::default()); }
pub struct Allocator;

/// Requested bytes currently live on this thread, excluding allocator overhead.
/// Used by the separate state-memory diagnostic, not the timing benchmark.
#[allow(dead_code)]
pub fn live_bytes() -> u64 {
    COUNTS.with(|c| c.get().live)
}

fn add(bytes: usize) {
    COUNTS.with(|c| {
        let mut v = c.get();
        v.live += bytes as u64;
        if v.active {
            v.calls += 1;
            v.bytes += bytes as u64;
            v.peak = v.peak.max(v.live);
        }
        c.set(v);
    });
}
fn remove(bytes: usize) {
    let _ = COUNTS.try_with(|c| {
        let mut v = c.get();
        v.live = v.live.saturating_sub(bytes as u64);
        c.set(v);
    });
}
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        remove(layout.size());
        unsafe {
            System.dealloc(p, layout);
        }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let next = unsafe { System.realloc(p, layout, size) };
        if !next.is_null() {
            remove(layout.size());
            add(size);
        }
        next
    }
}
pub fn begin() {
    COUNTS.with(|c| {
        let live = c.get().live;
        c.set(Counts {
            active: true,
            live,
            base: live,
            peak: live,
            ..Counts::default()
        });
    });
}
pub fn end() -> (u64, u64, u64) {
    COUNTS.with(|c| {
        let mut v = c.get();
        v.active = false;
        c.set(v);
        (v.calls, v.bytes, v.peak.saturating_sub(v.base))
    })
}
