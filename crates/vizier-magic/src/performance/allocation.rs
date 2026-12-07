#![allow(
    unsafe_code,
    reason = "the profiling-only allocator delegates directly to System and records sizes"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde::Serialize;

static ENABLED: AtomicBool = AtomicBool::new(false);
static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);
static BASELINE_LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);
static ALLOCATION_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);
static DEALLOCATION_COUNT: AtomicUsize = AtomicUsize::new(0);
static DEALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);

pub struct TrackingAllocator;

impl TrackingAllocator {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Default for TrackingAllocator {
    fn default() -> Self {
        Self::new()
    }
}

unsafe impl GlobalAlloc for TrackingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            record_allocation(layout.size());
        }
        pointer
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc_zeroed(layout) };
        if !pointer.is_null() {
            record_allocation(layout.size());
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        record_deallocation(layout.size());
        unsafe { System.dealloc(pointer, layout) };
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let replacement = unsafe { System.realloc(pointer, layout, new_size) };
        if !replacement.is_null() {
            record_deallocation(layout.size());
            record_allocation(new_size);
        }
        replacement
    }
}

fn record_allocation(bytes: usize) {
    let live = LIVE_BYTES.fetch_add(bytes, Ordering::Relaxed) + bytes;
    if ENABLED.load(Ordering::Relaxed) {
        ALLOCATION_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(bytes, Ordering::Relaxed);
        PEAK_LIVE_BYTES.fetch_max(live, Ordering::Relaxed);
    }
}

fn record_deallocation(bytes: usize) {
    LIVE_BYTES.fetch_sub(bytes, Ordering::Relaxed);
    if ENABLED.load(Ordering::Relaxed) {
        DEALLOCATION_COUNT.fetch_add(1, Ordering::Relaxed);
        DEALLOCATED_BYTES.fetch_add(bytes, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AllocationError {
    WindowAlreadyActive,
}

impl fmt::Display for AllocationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WindowAlreadyActive => formatter.write_str("allocation window already active"),
        }
    }
}

impl std::error::Error for AllocationError {}

#[derive(Debug)]
pub(super) struct AllocationWindow {
    active: bool,
}

impl AllocationWindow {
    pub(super) fn begin() -> Result<Self, AllocationError> {
        if ENABLED.swap(true, Ordering::SeqCst) {
            return Err(AllocationError::WindowAlreadyActive);
        }
        let baseline = LIVE_BYTES.load(Ordering::SeqCst);
        BASELINE_LIVE_BYTES.store(baseline, Ordering::SeqCst);
        PEAK_LIVE_BYTES.store(baseline, Ordering::SeqCst);
        ALLOCATION_COUNT.store(0, Ordering::SeqCst);
        ALLOCATED_BYTES.store(0, Ordering::SeqCst);
        DEALLOCATION_COUNT.store(0, Ordering::SeqCst);
        DEALLOCATED_BYTES.store(0, Ordering::SeqCst);
        Ok(Self { active: true })
    }

    #[must_use]
    pub(super) fn checkpoint(&self) -> AllocationCheckpoint {
        debug_assert!(
            self.active,
            "allocation checkpoint requires an active window"
        );
        AllocationCheckpoint::capture()
    }

    #[must_use]
    pub(super) fn finish(mut self) -> AllocationCheckpoint {
        ENABLED.store(false, Ordering::SeqCst);
        self.active = false;
        AllocationCheckpoint::capture()
    }
}

impl Drop for AllocationWindow {
    fn drop(&mut self) {
        if self.active {
            ENABLED.store(false, Ordering::SeqCst);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct AllocationCheckpoint {
    baseline_live_bytes: usize,
    live_bytes: usize,
    peak_live_bytes: usize,
    allocation_count: usize,
    allocated_bytes: usize,
    deallocation_count: usize,
    deallocated_bytes: usize,
}

impl AllocationCheckpoint {
    fn capture() -> Self {
        Self {
            baseline_live_bytes: BASELINE_LIVE_BYTES.load(Ordering::SeqCst),
            live_bytes: LIVE_BYTES.load(Ordering::SeqCst),
            peak_live_bytes: PEAK_LIVE_BYTES.load(Ordering::SeqCst),
            allocation_count: ALLOCATION_COUNT.load(Ordering::SeqCst),
            allocated_bytes: ALLOCATED_BYTES.load(Ordering::SeqCst),
            deallocation_count: DEALLOCATION_COUNT.load(Ordering::SeqCst),
            deallocated_bytes: DEALLOCATED_BYTES.load(Ordering::SeqCst),
        }
    }
}

/// Runs `run` inside an allocation window and returns its result with the
/// allocations made meanwhile: how many, and how many bytes.
///
/// # Panics
///
/// Panics when an allocation window is already open on this process.
pub fn count<R>(run: impl FnOnce() -> R) -> (R, usize, usize) {
    let window = AllocationWindow::begin().expect("no allocation window is open");
    let result = run();
    let checkpoint = window.finish();
    (
        result,
        checkpoint.allocation_count,
        checkpoint.allocated_bytes,
    )
}

#[derive(Debug, Serialize)]
pub(super) struct AllocationReport {
    allocation_count: usize,
    allocated_bytes: usize,
    deallocation_count: usize,
    deallocated_bytes: usize,
    peak_live_bytes: usize,
    retained_live_bytes: usize,
    teardown_residue_bytes: usize,
    preexisting_bytes_released: usize,
}

impl AllocationReport {
    #[must_use]
    pub(super) fn from_checkpoints(
        retained: AllocationCheckpoint,
        teardown: AllocationCheckpoint,
    ) -> Self {
        let baseline = teardown.baseline_live_bytes;
        Self {
            allocation_count: teardown.allocation_count,
            allocated_bytes: teardown.allocated_bytes,
            deallocation_count: teardown.deallocation_count,
            deallocated_bytes: teardown.deallocated_bytes,
            peak_live_bytes: teardown.peak_live_bytes.saturating_sub(baseline),
            retained_live_bytes: retained.live_bytes.saturating_sub(baseline),
            teardown_residue_bytes: teardown.live_bytes.saturating_sub(baseline),
            preexisting_bytes_released: baseline.saturating_sub(teardown.live_bytes),
        }
    }

    #[must_use]
    pub(super) const fn peak_live_bytes(&self) -> usize {
        self.peak_live_bytes
    }

    #[must_use]
    pub(super) const fn teardown_residue_bytes(&self) -> usize {
        self.teardown_residue_bytes
    }

    #[must_use]
    pub(super) const fn preexisting_bytes_released(&self) -> usize {
        self.preexisting_bytes_released
    }
}
