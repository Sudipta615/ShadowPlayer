//! Real-time thread priority promotion for audio output threads.
//!
//! Provides thread priority escalation using the `thread-priority` crate when available.
//! Native backends (ALSA, WASAPI, etc.) call this when their render threads start.

/// Attempt to promote the calling thread to OS real-time priority with logging.
///
/// Returns `true` if escalation succeeded, `false` if the OS refused or if
/// real-time priority is not supported / disabled.
/// Logs at `info!` on success and `warn!` on failure. This is safe to call during
/// thread initialization (before entering the realtime render loop).
pub fn promote_current_thread_to_realtime(context: &str) -> bool {
    #[cfg(feature = "thread-priority")]
    {
        use thread_priority::{set_current_thread_priority, ThreadPriority};
        match set_current_thread_priority(ThreadPriority::Max) {
            Ok(()) => {
                log::info!("RT thread promotion succeeded ({context})");
                true
            }
            Err(e) => {
                log::warn!(
                    "RT thread promotion failed ({context}): {e:?}. \
                     On Linux, grant CAP_SYS_NICE or ensure rtkit is running."
                );
                false
            }
        }
    }
    #[cfg(not(feature = "thread-priority"))]
    {
        log::debug!("thread-priority feature disabled; skipping RT promotion ({context})");
        false
    }
}

/// Attempt to promote the calling thread to OS real-time priority silently.
///
/// Returns `true` if escalation succeeded, `false` otherwise.
/// Performs NO logging and NO heap allocation, making it safe to call from an
/// audio callback thread where logging could violate realtime guarantees.
pub fn promote_current_thread_to_realtime_silent() -> bool {
    #[cfg(feature = "thread-priority")]
    {
        use thread_priority::{set_current_thread_priority, ThreadPriority};
        set_current_thread_priority(ThreadPriority::Max).is_ok()
    }
    #[cfg(not(feature = "thread-priority"))]
    {
        false
    }
}

/// Pin the calling thread to `core` (0-based), returning whether the OS
/// accepted it.
///
/// This is a hint, never a requirement: a host with a restricted CPU set (a
/// container cgroup, a realtime setup that reserves cores) refuses and the
/// caller keeps running unpinned. Linux and Windows are implemented; macOS's
/// affinity API is a tag-based hint with different semantics, so it honestly
/// reports `false` instead of pretending.
pub fn pin_current_thread_to_core(core: usize) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::pin(core)
    }
    #[cfg(windows)]
    {
        win::pin(core)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = core;
        false
    }
}

/// The cores this process may run on, ascending.
///
/// Empty when the platform does not report it (or on failure); callers then
/// fall back to core indices and let the OS refuse.
pub fn allowed_cores() -> Vec<usize> {
    #[cfg(target_os = "linux")]
    {
        linux::allowed()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::os::raw::{c_int, c_ulong};

    /// glibc's `cpu_set_t` is 128 bytes; the kernel accepts any size that
    /// covers the configured CPUs.
    const MASK_WORDS: usize = 16;
    type CpuMask = [c_ulong; MASK_WORDS];

    extern "C" {
        fn sched_setaffinity(pid: c_int, cpusetsize: usize, mask: *const CpuMask) -> c_int;
        fn sched_getaffinity(pid: c_int, cpusetsize: usize, mask: *mut CpuMask) -> c_int;
    }

    pub(super) fn pin(core: usize) -> bool {
        if core >= MASK_WORDS * c_ulong::BITS as usize {
            return false;
        }
        let mut mask = [0 as c_ulong; MASK_WORDS];
        mask[core / c_ulong::BITS as usize] |= 1 << (core % c_ulong::BITS as usize);
        // SAFETY: the kernel only reads `mask`, which lives for the call and
        // is `size_of::<CpuMask>()` bytes; pid 0 means the calling thread.
        unsafe { sched_setaffinity(0, std::mem::size_of::<CpuMask>(), &mask) == 0 }
    }

    pub(super) fn allowed() -> Vec<usize> {
        let mut mask = [0 as c_ulong; MASK_WORDS];
        // SAFETY: the kernel writes at most `size_of::<CpuMask>()` bytes into
        // `mask`, which lives for the call; pid 0 means the calling thread.
        if unsafe { sched_getaffinity(0, std::mem::size_of::<CpuMask>(), &mut mask) } != 0 {
            return Vec::new();
        }
        (0..MASK_WORDS * c_ulong::BITS as usize)
            .filter(|&core| {
                mask[core / c_ulong::BITS as usize] & (1 << (core % c_ulong::BITS as usize)) != 0
            })
            .collect()
    }
}

#[cfg(windows)]
mod win {
    use std::os::raw::c_void;

    type Handle = *mut c_void;

    extern "system" {
        fn GetCurrentThread() -> Handle;
        fn SetThreadAffinityMask(thread: Handle, mask: usize) -> usize;
    }

    pub(super) fn pin(core: usize) -> bool {
        if core >= usize::BITS as usize {
            return false;
        }
        // SAFETY: GetCurrentThread returns a pseudo-handle that is valid to
        // pass to any thread call; SetThreadAffinityMask only changes the
        // calling thread's CPU mask.
        unsafe { SetThreadAffinityMask(GetCurrentThread(), 1usize << core) != 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_promote_current_thread_does_not_panic() {
        // Run promotion on a dedicated background thread to avoid mutating test runner thread priority
        let handle = std::thread::spawn(|| {
            let res_logged = promote_current_thread_to_realtime("test-thread");
            let res_silent = promote_current_thread_to_realtime_silent();
            // Outcome depends on OS permissions (e.g. CAP_SYS_NICE / root on Linux),
            // but must return a boolean without panicking.
            assert_eq!(res_logged, res_silent);
        });
        handle.join().expect("thread panicked");
    }

    /// Pinning is real, not just a flag: the thread's own mask shows it.
    #[cfg(target_os = "linux")]
    #[test]
    fn pinning_a_thread_to_a_core_is_visible_in_its_mask() {
        let Some(&core) = allowed_cores().first() else {
            return; // the platform would not report a mask; nothing to check
        };
        let handle = std::thread::spawn(move || {
            assert!(pin_current_thread_to_core(core), "pin to core {core}");
            allowed_cores()
        });
        let mask = handle.join().expect("thread panicked");
        assert_eq!(
            mask,
            vec![core],
            "the thread runs on exactly the pinned core"
        );
    }
}
