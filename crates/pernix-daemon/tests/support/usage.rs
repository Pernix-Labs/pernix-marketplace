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

/// `/proc/<pid>/stat` CPU ticks, `status` `VmRSS` and `VmHWM`.
#[cfg(target_os = "linux")]
pub fn usage(pid: u32) -> Usage {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
    let rest = &stat[stat.rfind(')').expect("comm") + 2..];
    let f: Vec<&str> = rest.split(' ').collect();
    // Fields 14 and 15 of stat(5); `rest` starts at field 3.
    let ticks: u64 = f[11].parse::<u64>().expect("utime") + f[12].parse::<u64>().expect("stime");
    #[allow(unsafe_code, reason = "plain sysconf query")]
    // SAFETY: plain sysconf query.
    let hz = u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) }).expect("clk tck");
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
        cpu: Duration::from_millis(ticks * 1000 / hz),
        rss: kb("VmRSS:") * 1024,
        peak: kb("VmHWM:") * 1024,
    }
}
