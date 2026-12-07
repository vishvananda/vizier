//! Time spent executing on this thread, excluding scheduler waits.
//! CPU frequency and shared-cache contention can still affect this measurement.

#[cfg(unix)]
pub fn nanoseconds() -> Option<u128> {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the initialized timespec is writable for the duration of the call.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) } != 0 {
        return None;
    }
    Some(u128::try_from(time.tv_sec).ok()? * 1_000_000_000 + u128::try_from(time.tv_nsec).ok()?)
}

#[cfg(not(unix))]
pub fn nanoseconds() -> Option<u128> {
    None
}
