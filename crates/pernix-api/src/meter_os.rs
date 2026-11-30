//! Own CPU time and resident bytes from the OS (C2, R1.3). No heap allocation; a failed call
//! leaves its field `None`.

use pernix_engine::meter::Sample;
use pernix_model::Millis;

/// One sample of this process: CPU ns (user + system) and resident bytes now.
#[must_use]
pub fn sample(mono_ms: u64, wall: Millis) -> Sample {
    let (cpu_ns, rss) = read();
    Sample {
        mono_ms,
        wall,
        cpu_ns,
        rss,
    }
}

#[cfg(target_os = "macos")]
fn read() -> (Option<u64>, Option<u64>) {
    use std::sync::OnceLock;
    static TIMEBASE: OnceLock<(u32, u32)> = OnceLock::new();
    #[allow(
        deprecated,
        reason = "libc's mach_timebase_info is the one in our pins (no mach2 crate)"
    )]
    let (numer, denom) = *TIMEBASE.get_or_init(|| {
        let mut tb = libc::mach_timebase_info { numer: 0, denom: 0 };
        #[allow(unsafe_code, reason = "FFI out-parameter call")]
        // SAFETY: `tb` is a valid out-parameter for the call's duration.
        let rc = unsafe { libc::mach_timebase_info(&raw mut tb) };
        if rc == 0 {
            (tb.numer, tb.denom)
        } else {
            (0, 0)
        }
    });
    #[allow(unsafe_code, reason = "zeroed plain-old-data struct")]
    // SAFETY: `rusage_info_v4` is integers only; all-zero is a valid value.
    let mut ri: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    #[allow(unsafe_code, reason = "FFI call filling a stack struct")]
    // SAFETY: `ri` is a `rusage_info_v4`, the struct the V4 flavor fills; pid is our own.
    let rc = unsafe {
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V4,
            (&raw mut ri).cast::<libc::rusage_info_t>(),
        )
    };
    if rc != 0 {
        return (None, None);
    }
    // Denominator 0: timebase unreadable, CPU unavailable (Error Handling 2).
    let cpu = (denom != 0).then(|| {
        let ticks = u128::from(ri.ri_user_time) + u128::from(ri.ri_system_time);
        u64::try_from(ticks * u128::from(numer) / u128::from(denom)).unwrap_or(u64::MAX)
    });
    (cpu, Some(ri.ri_resident_size))
}

#[cfg(target_os = "linux")]
fn read() -> (Option<u64>, Option<u64>) {
    (cpu_linux(), rss_linux())
}

#[cfg(target_os = "linux")]
fn cpu_linux() -> Option<u64> {
    #[allow(unsafe_code, reason = "zeroed plain-old-data struct")]
    // SAFETY: `rusage` is integers only; all-zero is a valid value.
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    #[allow(unsafe_code, reason = "FFI out-parameter call")]
    // SAFETY: `ru` is a valid out-parameter for the call's duration.
    let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, &raw mut ru) };
    if rc != 0 {
        return None;
    }
    let us = |t: libc::timeval| -> Option<u64> {
        Some(u64::try_from(t.tv_sec).ok()? * 1_000_000 + u64::try_from(t.tv_usec).ok()?)
    };
    Some((us(ru.ru_utime)? + us(ru.ru_stime)?) * 1_000)
}

/// `/proc/self/statm` field 2 (resident pages) times the page size, read into a stack buffer.
#[cfg(target_os = "linux")]
fn rss_linux() -> Option<u64> {
    use std::io::Read as _;
    use std::sync::OnceLock;
    static PAGE: OnceLock<Option<u64>> = OnceLock::new();
    let page = (*PAGE.get_or_init(|| {
        #[allow(unsafe_code, reason = "plain sysconf query")]
        // SAFETY: no pointers involved.
        let p = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        u64::try_from(p).ok().filter(|&p| p > 0)
    }))?;
    let mut buf = [0u8; 96];
    let n = std::fs::File::open("/proc/self/statm")
        .ok()?
        .read(&mut buf)
        .ok()?;
    let text = std::str::from_utf8(&buf[..n]).ok()?;
    let pages: u64 = text.split_ascii_whitespace().nth(1)?.parse().ok()?;
    Some(pages * page)
}

#[cfg(windows)]
fn read() -> (Option<u64>, Option<u64>) {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut c, mut e, mut k, mut u) = (zero, zero, zero, zero);
    #[allow(unsafe_code, reason = "FFI call with stack out-parameters")]
    // SAFETY: pseudo-handle of this process; four valid `FILETIME` out-parameters.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut c,
            &raw mut e,
            &raw mut k,
            &raw mut u,
        )
    } != 0;
    let ft = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // 100 ns units.
    let cpu = ok.then(|| (ft(k) + ft(u)) * 100);
    #[allow(unsafe_code, reason = "zeroed plain-old-data struct")]
    // SAFETY: `PROCESS_MEMORY_COUNTERS` is integers only; all-zero is a valid value.
    let mut pm: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    let cb = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).unwrap_or(0);
    pm.cb = cb;
    #[allow(unsafe_code, reason = "FFI call filling a stack struct")]
    // SAFETY: `pm` is `cb` bytes and lives for the call; pseudo-handle of this process.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &raw mut pm, cb) } != 0;
    let rss = ok.then(|| u64::try_from(pm.WorkingSetSize).unwrap_or(u64::MAX));
    (cpu, rss)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn read() -> (Option<u64>, Option<u64>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample_reads_cpu_and_rss() {
        let s = super::sample(5, pernix_model::Millis(7));
        assert_eq!((s.mono_ms, s.wall), (5, pernix_model::Millis(7)));
        if cfg!(any(target_os = "macos", target_os = "linux", windows)) {
            assert!(s.rss.is_some_and(|b| b > 1 << 20), "{s:?}");
            assert!(s.cpu_ns.is_some(), "{s:?}");
        }
    }
}
