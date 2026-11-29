//! Outside measurement of a process (moved from `crates/pernix-cli/tests/perf.rs`, which keeps
//! its copy): CPU time, resident bytes now and peak.

use std::time::Duration;

/// What the OS reports for one process.
#[derive(Clone, Copy, Debug)]
pub struct Usage {
    /// User + system time.
    pub cpu: Duration,
    /// Resident bytes now.
    pub rss: u64,
    /// Lifetime peak (macOS physical footprint, Linux `VmHWM`).
    pub peak: u64,
}

#[cfg(target_os = "macos")]
pub fn usage(pid: u32) -> Usage {
    #[allow(unsafe_code, reason = "zeroed plain-old-data struct")]
    // SAFETY: `rusage_info_v4` is integers only; all-zero is a valid value.
    let mut ri: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    let pid = i32::try_from(pid).expect("pid");
    #[allow(unsafe_code, reason = "FFI call filling a stack struct")]
    // SAFETY: `ri` is a zeroed `rusage_info_v4`, the flavor `proc_pid_rusage` fills.
    let rc = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V4,
            (&raw mut ri).cast::<libc::rusage_info_t>(),
        )
    };
    assert_eq!(
        rc,
        0,
        "proc_pid_rusage: {}",
        std::io::Error::last_os_error()
    );
    #[allow(
        deprecated,
        reason = "libc's mach_timebase_info is the one in our pins (no mach2 crate)"
    )]
    let (numer, denom) = {
        let mut tb = libc::mach_timebase_info { numer: 0, denom: 0 };
        #[allow(unsafe_code, reason = "FFI out-parameter call")]
        // SAFETY: plain out-parameter call.
        unsafe {
            libc::mach_timebase_info(&raw mut tb);
        }
        (tb.numer, tb.denom)
    };
    let ticks = u128::from(ri.ri_user_time + ri.ri_system_time);
    let ns = ticks * u128::from(numer) / u128::from(denom.max(1));
    Usage {
        cpu: Duration::from_nanos(u64::try_from(ns).expect("ns")),
        rss: ri.ri_resident_size,
        peak: ri.ri_lifetime_max_phys_footprint,
    }
}

/// Whole-process CPU clock (ns, readable for self or a child), `status` `VmRSS`
/// and `VmHWM`. Not `/proc/<pid>/stat`: its 10 ms ticks would eat R1.8's 10 ms tolerance.
#[cfg(target_os = "linux")]
pub fn usage(pid: u32) -> Usage {
    let pid = i32::try_from(pid).expect("pid");
    let mut clk: libc::clockid_t = 0;
    #[allow(unsafe_code, reason = "FFI out-parameter call")]
    // SAFETY: plain out-parameter call into a stack `clockid_t`.
    let rc = unsafe { libc::clock_getcpuclockid(pid, &raw mut clk) };
    assert_eq!(
        rc,
        0,
        "clock_getcpuclockid: {}",
        std::io::Error::from_raw_os_error(rc)
    );
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    #[allow(unsafe_code, reason = "FFI out-parameter call")]
    // SAFETY: `clk` came from `clock_getcpuclockid`; `ts` is a stack `timespec`.
    let rc = unsafe { libc::clock_gettime(clk, &raw mut ts) };
    assert_eq!(rc, 0, "clock_gettime: {}", std::io::Error::last_os_error());
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).expect("status");
    let kb = |key: &str| -> u64 {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| v.split_whitespace().next())
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("{key}"))
    };
    Usage {
        cpu: Duration::new(
            u64::try_from(ts.tv_sec).expect("sec"),
            u32::try_from(ts.tv_nsec).expect("nsec"),
        ),
        rss: kb("VmRSS:") * 1024,
        peak: kb("VmHWM:") * 1024,
    }
}
