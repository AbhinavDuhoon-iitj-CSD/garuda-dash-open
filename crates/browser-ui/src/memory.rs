//! Process memory measurement and returning freed heap pages to the OS.

use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// Minimum interval between automatic OS memory-trim calls.
pub const TRIM_DEBOUNCE_INTERVAL: Duration = Duration::from_secs(4);

/// Debounce guard preventing rapid consecutive automatic heap trims.
#[derive(Debug, Default)]
pub struct TrimDebouncer {
    last_trim: Option<Instant>,
}

impl TrimDebouncer {
    pub fn should_run(&self, now: Instant, min_interval: Duration) -> bool {
        self.last_trim
            .map(|last| now.saturating_duration_since(last) >= min_interval)
            .unwrap_or(true)
    }

    pub fn record(&mut self, now: Instant) {
        self.last_trim = Some(now);
    }

    pub fn try_acquire(&mut self, now: Instant, min_interval: Duration) -> bool {
        if self.should_run(now, min_interval) {
            self.last_trim = Some(now);
            true
        } else {
            false
        }
    }
}

/// Ask the system allocator to hand unused pages back to the OS.
///
/// Servo 0.9.0 is built here without `use-jemalloc`, so its Rust heap lives in
/// the system allocator and these calls apply to it. SpiderMonkey's GC heap and
/// GPU memory are not affected.
pub fn reclaim_os_memory() {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut libc::c_void, goal: usize) -> usize;
        }
        // Safety: a null zone means "all zones" and a goal of 0 means "as much as possible".
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // Safety: `malloc_trim` is thread-safe and takes no pointers.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Memory used by this process in MiB: physical footprint on macOS (the figure
/// Activity Monitor shows), resident set size elsewhere.
pub fn process_memory_mb(sys: &mut System, pid: Pid) -> u64 {
    #[cfg(target_os = "macos")]
    {
        let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
        // Safety: the buffer matches the `RUSAGE_INFO_V2` flavor requested.
        let rc = unsafe {
            libc::proc_pid_rusage(
                pid.as_u32() as libc::c_int,
                libc::RUSAGE_INFO_V2,
                info.as_mut_ptr().cast(),
            )
        };
        if rc == 0 {
            // Safety: the call succeeded and the buffer started zeroed.
            return unsafe { info.assume_init() }.ri_phys_footprint / (1024 * 1024);
        }
    }
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::new().with_memory(),
    );
    sys.process(pid)
        .map(|p| p.memory() / (1024 * 1024))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reclaim_is_safe_to_repeat() {
        reclaim_os_memory();
        reclaim_os_memory();
    }

    #[test]
    fn reports_own_memory() {
        let mut sys = System::new();
        assert!(process_memory_mb(&mut sys, Pid::from_u32(std::process::id())) > 0);
    }

    #[test]
    fn trim_debouncer_enforces_cooldown() {
        let mut debouncer = TrimDebouncer::default();
        let t0 = Instant::now();
        assert!(debouncer.try_acquire(t0, Duration::from_secs(4)));
        assert!(!debouncer.try_acquire(t0 + Duration::from_secs(2), Duration::from_secs(4)));
        assert!(!debouncer.try_acquire(t0 + Duration::from_millis(3999), Duration::from_secs(4)));
        assert!(debouncer.try_acquire(t0 + Duration::from_secs(4), Duration::from_secs(4)));
    }
}
