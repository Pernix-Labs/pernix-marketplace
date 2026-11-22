//! CLI peer classification by process ancestry, fail closed (DE6, R4.7-R4.11).
//!
//! Residual risk (R4.11): a process that detaches from its terminal (double fork + `setsid`,
//! env cleared) or that another service starts outside its chain passes as `Outside`.
//! Verification guards mistakes, not a same-user impersonator.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use pernix_engine::verify::TermIndex;
use pernix_model::Handle;
use pernix_model::text::parse_handle;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Os;
#[cfg(target_os = "macos")]
pub use macos::Os;
#[cfg(windows)]
pub use windows::Os;

/// Ancestry walk cap.
pub const MAX_HOPS: u32 = 64;
/// The env var that marks an Orca terminal.
pub const ORCA_ENV: &str = "ORCA_TERMINAL_HANDLE";
/// The Orca app executable an install dir holds (Windows, Linux).
const ORCA_APP: &str = if cfg!(windows) { "Orca.exe" } else { "orca" };
const ORCA_CLI: &str = if cfg!(windows) { "orca.exe" } else { "orca" };
/// macOS: Orca's app bundle and its terminal host's bundle (the shell's ancestor via `login`).
const ORCA_BUNDLES: [&str; 2] = ["/Orca.app/", "/Orca Agents.app/"];
/// macOS `p_comm` of those bundles' main executables, matched exactly when the path is unreadable.
const ORCA_COMMS: [&str; 2] = ["Orca", "Orca Agents"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Exe basename; macOS: file name of the `proc_pidpath` path, else `p_comm` (first 16 bytes).
    pub basename: Box<str>,
    pub path: Option<Box<str>>,
}

/// Process table reads, no spawn. Scripted in unit tests.
pub trait ProcInfo {
    fn uid(&self, pid: u32) -> io::Result<u32>;
    fn parent(&self, pid: u32) -> io::Result<Option<u32>>;
    /// `ORCA_TERMINAL_HANDLE` value when set.
    fn orca_env(&self, pid: u32) -> io::Result<Option<Box<str>>>;
    fn session_leader(&self, pid: u32) -> io::Result<Option<u32>>;
    fn image(&self, pid: u32) -> io::Result<Image>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrcaHint<'a> {
    pub install_dir: Option<&'a Path>,
    /// Any `OrcaState` except `Unavailable { DiscoveryMissing | DiscoveryInvalid }`.
    pub running: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerClass {
    /// `Human` + `cli-human`.
    Outside,
    /// `NotVerified(InOrcaTerminalWithoutClaim)`; `handle` when it is in `TermIndex`.
    Inside { handle: Option<Handle> },
    /// `NotVerified(PeerUnknown)`.
    Unknown,
}

/// Peer, walk, session leader, else `Outside`. Linux: the walk ends at a foreign or unreadable
/// uid. macOS: a foreign-uid ancestor (`/usr/bin/login`) is skipped, not env-read and not
/// evidence; the walk goes on to launchd. Orca ancestor on macOS: exe path containing
/// `/Orca.app/` or `/Orca Agents.app/`, else (path unreadable) `p_comm` exactly `Orca` or
/// `Orca Agents`.
///
/// Residual risk (R4.11): a process that detaches from its terminal (double fork + `setsid`,
/// env cleared), or that an agent has another service start outside its chain (launchd,
/// `at`/cron, a Terminal.app window via AppleScript), passes as `Outside`; so does a process
/// Orca starts outside a terminal; on Windows also a process whose ancestors exited (ppid
/// reused) or an Orca build under another image name and install dir.
pub fn classify(
    pid: u32,
    me: u32,
    procs: &dyn ProcInfo,
    hint: &OrcaHint<'_>,
    terms: &TermIndex,
) -> PeerClass {
    let rules = Rules {
        procs,
        hint,
        terms,
        os: if cfg!(windows) {
            Plat::Windows
        } else if cfg!(target_os = "macos") {
            Plat::Mac
        } else {
            Plat::Linux
        },
    };
    rules.classify(pid, me).unwrap_or(PeerClass::Unknown)
}

/// `Err(())` = fail closed (`Unknown`).
type Verdict = Result<PeerClass, ()>;

enum End {
    Root,
    Boundary,
    Cap,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Plat {
    Linux,
    Mac,
    /// No uid walk, no env, no session leader; basename and install-dir rules.
    Windows,
}

struct Rules<'a> {
    procs: &'a dyn ProcInfo,
    hint: &'a OrcaHint<'a>,
    terms: &'a TermIndex,
    os: Plat,
}

impl Rules<'_> {
    fn windows(&self) -> bool {
        self.os == Plat::Windows
    }

    fn classify(&self, pid: u32, me: u32) -> Verdict {
        if !self.windows() && self.procs.uid(pid).map_err(drop)? != me {
            return Err(());
        }
        if let Some(c) = self.inside(pid)? {
            return Ok(c);
        }
        let mut p = pid;
        let mut end = End::Cap;
        for _ in 0..MAX_HOPS {
            match self.procs.parent(p).map_err(drop)? {
                Some(q) if q > 1 && q != p => p = q,
                _ => {
                    end = End::Root;
                    break;
                }
            }
            if !self.windows() {
                match self.procs.uid(p) {
                    Ok(u) if u == me => {}
                    // `p` (foreign or `EPERM` uid) is evidence of neither side; macOS reads every
                    // ppid, so the walk goes on.
                    Ok(_) if self.os == Plat::Mac => continue,
                    Err(e)
                        if e.kind() == io::ErrorKind::PermissionDenied && self.os == Plat::Mac =>
                    {
                        continue;
                    }
                    Ok(_) => {
                        end = End::Boundary;
                        break;
                    }
                    Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                        end = End::Boundary;
                        break;
                    }
                    Err(_) => return Err(()),
                }
            }
            if let Some(c) = self.inside(p)? {
                return Ok(c);
            }
        }
        match end {
            End::Cap => Err(()), // a chain this long (or a ppid cycle) is not explained
            End::Boundary => Ok(PeerClass::Outside),
            End::Root if self.windows() => {
                let blind = self.hint.install_dir.is_none() && self.hint.running;
                if blind {
                    Err(())
                } else {
                    Ok(PeerClass::Outside)
                }
            }
            End::Root => self.session(pid, me),
        }
    }

    /// Re-parented peer: Inside rules on a same-uid session leader.
    fn session(&self, pid: u32, me: u32) -> Verdict {
        match self.procs.session_leader(pid).map_err(drop)? {
            Some(s) if self.same_uid(s, me)? => Ok(self.inside(s)?.unwrap_or(PeerClass::Outside)),
            _ => Ok(PeerClass::Outside),
        }
    }

    /// `Ok(false)` = boundary (foreign uid or `EPERM`); other read errors fail closed.
    fn same_uid(&self, p: u32, me: u32) -> Result<bool, ()> {
        match self.procs.uid(p) {
            Ok(u) => Ok(u == me),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(false),
            Err(_) => Err(()),
        }
    }

    /// Inside rules on one process; any read failure fails closed.
    fn inside(&self, p: u32) -> Result<Option<PeerClass>, ()> {
        if !self.windows()
            && let Some(v) = self.procs.orca_env(p).map_err(drop)?
        {
            return Ok(Some(PeerClass::Inside {
                handle: self.named(&v),
            }));
        }
        let img = self.procs.image(p).map_err(drop)?;
        let path = img.path.as_deref();
        let hit = match self.os {
            Plat::Windows => {
                img.basename.eq_ignore_ascii_case("Orca.exe")
                    || path.is_some_and(|x| self.under_install_dir(x))
            }
            Plat::Mac => match path {
                Some(x) => ORCA_BUNDLES.iter().any(|b| x.contains(b)) || self.under_install_dir(x),
                None => ORCA_COMMS.contains(&&*img.basename),
            },
            Plat::Linux => path.is_some_and(|x| self.under_install_dir(x)),
        };
        Ok(hit.then_some(PeerClass::Inside { handle: None }))
    }

    fn under_install_dir(&self, path: &str) -> bool {
        let Some(dir) = self.hint.install_dir.and_then(Path::to_str) else {
            return false;
        };
        let dir = dir.trim_end_matches(['/', '\\']);
        let head = path.get(..dir.len());
        let same = if self.windows() {
            head.is_some_and(|h| h.eq_ignore_ascii_case(dir))
        } else {
            head == Some(dir)
        };
        same && matches!(path.as_bytes().get(dir.len()), Some(b'/' | b'\\'))
    }

    /// Only a well-formed handle that `TermIndex` knows is named.
    fn named(&self, v: &str) -> Option<Handle> {
        let h = parse_handle(v).ok()?;
        self.terms.row(v).map(|_| h)
    }
}

/// Orca install dir, first hit wins: flag, walk up from the `orca` CLI (`orca_cli`, else a
/// `PATH` scan), known per-user / machine paths holding the Orca executable.
pub fn install_dir(
    flag: Option<&Path>,
    orca_cli: Option<&Path>,
    path_var: Option<&OsStr>,
    known: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(f) = flag {
        return Some(f.to_path_buf());
    }
    let cli = orca_cli.map(Path::to_path_buf).or_else(|| {
        path_var
            .into_iter()
            .flat_map(std::env::split_paths)
            .filter(|d| !d.as_os_str().is_empty())
            .map(|d| d.join(ORCA_CLI))
            .find(|p| p.is_file())
    });
    // The CLI's own dir is skipped: there `orca` is the CLI itself (and `orca.exe` matches
    // `Orca.exe` on a case-insensitive file system).
    let from_cli = cli.as_deref().and_then(Path::parent).and_then(|d| {
        d.ancestors()
            .skip(1)
            .find(|a| a.join(ORCA_APP).is_file())
            .map(Path::to_path_buf)
    });
    from_cli.or_else(|| known.iter().find(|d| d.join(ORCA_APP).is_file()).cloned())
}

/// Known per-user / machine install dirs for `install_dir`.
pub fn known_dirs(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    if cfg!(windows) {
        let local = var("LOCALAPPDATA").map(|d| Path::new(&d).join("Programs").join("Orca"));
        let machine = var("ProgramFiles").map(|d| Path::new(&d).join("Orca"));
        local.into_iter().chain(machine).collect()
    } else {
        let home = var("HOME").map(|h| Path::new(&h).join(".local/share/Orca"));
        std::iter::once(PathBuf::from("/opt/Orca"))
            .chain(home)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::fs;

    use super::*;

    const ME: u32 = 501;

    struct P {
        uid: io::Result<u32>,
        ppid: Option<u32>,
        env: io::Result<Option<&'static str>>,
        sid: Option<u32>,
        base: &'static str,
        path: Option<&'static str>,
    }

    fn p(uid: u32, ppid: u32, base: &'static str) -> P {
        P {
            uid: Ok(uid),
            ppid: Some(ppid),
            env: Ok(None),
            sid: None,
            base,
            path: None,
        }
    }

    fn eperm<T>() -> io::Result<T> {
        Err(io::ErrorKind::PermissionDenied.into())
    }

    fn copy<T: Copy>(r: &io::Result<T>) -> io::Result<T> {
        r.as_ref().map(|v| *v).map_err(|e| e.kind().into())
    }

    /// Injected process table; records every pid it is asked about.
    struct Table {
        rows: HashMap<u32, P>,
        read: std::cell::RefCell<HashSet<u32>>,
    }

    impl Table {
        fn new(rows: impl IntoIterator<Item = (u32, P)>) -> Table {
            Table {
                rows: rows.into_iter().collect(),
                read: Default::default(),
            }
        }
        fn get(&self, pid: u32) -> io::Result<&P> {
            self.read.borrow_mut().insert(pid);
            self.rows
                .get(&pid)
                .ok_or_else(|| io::Error::from_raw_os_error(3)) // ESRCH
        }
        fn was_read(&self, pid: u32) -> bool {
            self.read.borrow().contains(&pid)
        }
    }

    impl ProcInfo for Table {
        fn uid(&self, pid: u32) -> io::Result<u32> {
            copy(&self.get(pid)?.uid)
        }
        fn parent(&self, pid: u32) -> io::Result<Option<u32>> {
            Ok(self.get(pid)?.ppid)
        }
        fn orca_env(&self, pid: u32) -> io::Result<Option<Box<str>>> {
            copy(&self.get(pid)?.env).map(|v| v.map(Box::from))
        }
        fn session_leader(&self, pid: u32) -> io::Result<Option<u32>> {
            Ok(self.get(pid)?.sid)
        }
        fn image(&self, pid: u32) -> io::Result<Image> {
            let r = self.get(pid)?;
            Ok(Image {
                basename: r.base.into(),
                path: r.path.map(Box::from),
            })
        }
    }

    const HINT: OrcaHint<'static> = OrcaHint {
        install_dir: None,
        running: false,
    };
    /// Not shaped like a `Handle`, so `TermIndex` is never consulted.
    const ENV: &str = "set-by-orca";

    fn run(t: &Table, os: Plat, hint: &OrcaHint<'_>) -> PeerClass {
        let terms = TermIndex::default();
        let rules = Rules {
            procs: t,
            hint,
            terms: &terms,
            os,
        };
        rules.classify(100, ME).unwrap_or(PeerClass::Unknown)
    }

    fn linux(t: &Table) -> PeerClass {
        run(t, Plat::Linux, &HINT)
    }

    fn mac(t: &Table) -> PeerClass {
        run(t, Plat::Mac, &HINT)
    }

    /// Same verdict on Linux and macOS.
    fn unix(t: &Table) -> PeerClass {
        let v = linux(t);
        assert_eq!(mac(t), v, "macOS differs from Linux");
        v
    }

    const INSIDE: PeerClass = PeerClass::Inside { handle: None };

    fn with_env(mut r: P) -> P {
        r.env = Ok(Some(ENV));
        r
    }

    /// Root `login`; its env is `EPERM`, so an env read on it would fail closed.
    fn login(ppid: u32) -> P {
        let mut r = p(0, ppid, "login");
        r.env = eperm();
        r
    }

    /// `pernix(100) -> zsh(101) -> login(102, uid 0) -> Terminal(103) -> launchd(1)`.
    fn mac_chain() -> Vec<(u32, P)> {
        let mut term = p(ME, 1, "Terminal");
        term.path = Some("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal");
        vec![
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, term),
        ]
    }

    #[test]
    fn env_on_grandparent_is_inside() {
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "bash")),
            (102, with_env(p(ME, 1, "zsh"))),
        ]);
        assert_eq!(unix(&t), INSIDE);
    }

    #[test]
    fn orca_app_ancestor_is_inside() {
        let mut orca = p(ME, 1, "Orca");
        orca.path = Some("/Applications/Orca.app/Contents/MacOS/Orca");
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, orca),
        ]);
        assert_eq!(mac(&t), INSIDE);
        assert_eq!(
            linux(&t),
            PeerClass::Outside,
            "Linux: install-dir rule only"
        );
    }

    #[test]
    fn mac_comm_rule_only_when_path_unreadable() {
        for (comm, want) in [
            ("Orca", INSIDE),
            ("Orca Agents", INSIDE),
            ("Orca Helper", PeerClass::Outside),
            ("orca", PeerClass::Outside),
        ] {
            let t = Table::new([(100, p(ME, 101, "pernix")), (101, p(ME, 1, comm))]);
            assert_eq!(mac(&t), want, "{comm}");
        }
        let mut other = p(ME, 1, "Orca");
        other.path = Some("/usr/local/bin/Orca");
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, other)]);
        assert_eq!(mac(&t), PeerClass::Outside, "a readable path decides");
    }

    #[test]
    fn linux_exe_under_install_dir_is_inside() {
        let mut orca = p(ME, 1, "orca");
        orca.path = Some("/opt/Orca/orca");
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, orca)]);
        let hint = OrcaHint {
            install_dir: Some(Path::new("/opt/Orca")),
            running: true,
        };
        assert_eq!(run(&t, Plat::Linux, &hint), INSIDE);
        let sibling = OrcaHint {
            install_dir: Some(Path::new("/opt/Orc")),
            running: true,
        };
        assert_eq!(run(&t, Plat::Linux, &sibling), PeerClass::Outside);
    }

    #[test]
    fn mac_terminal_chain_through_root_login_is_outside() {
        let t = Table::new(mac_chain());
        assert_eq!(mac(&t), PeerClass::Outside);
        assert!(t.was_read(103), "the walk passes login to Terminal");
    }

    #[test]
    fn linux_terminal_chain_stops_at_login() {
        let t = Table::new(mac_chain());
        assert_eq!(linux(&t), PeerClass::Outside);
        assert!(!t.was_read(103), "Terminal is above the boundary");
    }

    /// `pernix -> zsh -> login (root) -> Orca Agents` (Orca's terminal host) `-> launchd`.
    #[test]
    fn mac_bare_orca_shell_through_root_login_is_inside() {
        let mut host = p(ME, 1, "Orca Agents");
        host.path = Some("/h/orca/daemon-host/Orca Agents.app/Contents/MacOS/Orca Agents");
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, host),
        ]);
        assert_eq!(mac(&t), INSIDE);
        assert_eq!(linux(&t), PeerClass::Outside);
    }

    #[test]
    fn mac_terminal_chain_with_env_on_zsh_is_inside() {
        let mut rows = mac_chain();
        rows[1].1 = with_env(p(ME, 102, "zsh"));
        assert_eq!(unix(&Table::new(rows)), INSIDE);
    }

    #[test]
    fn plain_shell_root_login_unreadable_is_human() {
        let mut above = p(ME, 1, "Terminal");
        above.uid = eperm();
        above.env = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, above),
        ]);
        assert_eq!(unix(&t), PeerClass::Outside);
    }

    #[test]
    fn orca_terminal_orca_env_stripped_is_refused() {
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "sh")),
            (102, with_env(p(ME, 103, "zsh"))),
            (103, p(ME, 1, "Orca Helper")),
        ]);
        assert!(matches!(unix(&t), PeerClass::Inside { .. }));
    }

    fn above_login_with_env() -> Table {
        Table::new([
            (100, p(ME, 101, "pernix")),
            (101, p(ME, 102, "zsh")),
            (102, login(103)),
            (103, with_env(p(ME, 1, "zsh"))),
        ])
    }

    /// Linux.
    #[test]
    fn foreign_uid_boundary_ends_walk() {
        let t = above_login_with_env();
        assert_eq!(linux(&t), PeerClass::Outside);
        assert!(
            !t.was_read(103),
            "the process above the boundary is never read"
        );
    }

    #[test]
    fn mac_foreign_uid_is_skipped_and_not_env_read() {
        // `login`'s env is EPERM: reading it would give Unknown.
        assert_eq!(mac(&above_login_with_env()), INSIDE);
    }

    #[test]
    fn linux_non_dumpable_same_uid_ancestor_is_unknown() {
        // Non-dumpable: `/proc/p/status` Uid is still `me`, `environ` is EPERM.
        let mut nd = p(ME, 102, "x");
        nd.env = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, nd),
            (102, p(ME, 1, "zsh")),
        ]);
        assert_eq!(linux(&t), PeerClass::Unknown);
    }

    #[test]
    fn unreadable_is_refused() {
        let mut peer = p(ME, 101, "pernix");
        peer.env = eperm();
        let t = Table::new([(100, peer), (101, p(ME, 1, "zsh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);

        let mut shell = p(ME, 102, "zsh");
        shell.env = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, shell),
            (102, p(ME, 1, "x")),
        ]);
        assert_eq!(unix(&t), PeerClass::Unknown);
    }

    #[test]
    fn unreadable_peer_record_is_unknown() {
        let mut peer = p(ME, 101, "pernix");
        peer.uid = eperm();
        assert_eq!(unix(&Table::new([(100, peer)])), PeerClass::Unknown);
        assert_eq!(unix(&Table::new([])), PeerClass::Unknown);
    }

    #[test]
    fn root_peer_is_unknown() {
        let t = Table::new([(100, p(0, 101, "pernix")), (101, p(ME, 1, "zsh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);
    }

    #[test]
    fn ancestor_gone_mid_walk_is_unknown() {
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, p(ME, 102, "zsh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);
    }

    #[test]
    fn ancestor_uid_eperm_is_boundary() {
        let mut odd = p(ME, 103, "x");
        odd.uid = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix")),
            (101, odd),
            (103, with_env(p(ME, 1, "zsh"))),
        ]);
        assert_eq!(linux(&t), PeerClass::Outside);
        // design.md: macOS skips `p` and walks on, so the Orca ancestor above it still counts.
        assert_eq!(mac(&t), INSIDE);
    }

    #[test]
    fn root_session_leader_is_skipped() {
        let mut peer = p(ME, 1, "pernix");
        peer.sid = Some(50);
        let t = Table::new([(100, peer), (50, with_env(p(0, 1, "login")))]);
        assert_eq!(unix(&t), PeerClass::Outside);
    }

    #[test]
    fn same_uid_session_leader_with_env_is_inside() {
        let mut peer = p(ME, 1, "pernix");
        peer.sid = Some(50);
        let t = Table::new([(100, peer), (50, with_env(p(ME, 1, "zsh")))]);
        assert_eq!(unix(&t), INSIDE);

        let mut leader = p(ME, 1, "zsh");
        leader.env = eperm();
        let mut peer = p(ME, 1, "pernix");
        peer.sid = Some(50);
        assert_eq!(
            unix(&Table::new([(100, peer), (50, leader)])),
            PeerClass::Unknown
        );
    }

    #[test]
    fn hop_cap_ends_walk() {
        // A ppid cycle that never reaches pid 1.
        let t = Table::new([(100, p(ME, 101, "pernix")), (101, p(ME, 100, "sh"))]);
        assert_eq!(unix(&t), PeerClass::Unknown);
        let deep = (100..100 + MAX_HOPS + 5).map(|i| (i, p(ME, i + 1, "sh")));
        assert_eq!(unix(&Table::new(deep)), PeerClass::Unknown);
    }

    #[test]
    fn known_handle_lookup_skipped_for_malformed_value() {
        let t = Table::new([(100, with_env(p(ME, 1, "pernix")))]);
        assert_eq!(unix(&t), PeerClass::Inside { handle: None });
    }

    fn win(t: &Table, install_dir: Option<&Path>, running: bool) -> PeerClass {
        run(
            t,
            Plat::Windows,
            &OrcaHint {
                install_dir,
                running,
            },
        )
    }

    #[test]
    fn windows_orca_exe_above_foreign_owner_is_inside() {
        let mut svc = p(0, 102, "conhost.exe");
        svc.uid = eperm();
        let t = Table::new([
            (100, p(ME, 101, "pernix.exe")),
            (101, svc),
            (102, p(ME, 0, "ORCA.EXE")),
        ]);
        assert_eq!(win(&t, None, true), INSIDE);
    }

    #[test]
    fn windows_path_under_install_dir_is_inside() {
        let mut host = p(ME, 0, "pty-host.exe");
        host.path = Some(r"C:\Users\u\AppData\Local\Programs\orca\pty-host.exe");
        let t = Table::new([(100, p(ME, 101, "pernix.exe")), (101, host)]);
        let dir = Path::new(r"C:\Users\u\AppData\Local\Programs\Orca");
        assert_eq!(win(&t, Some(dir), true), INSIDE);
    }

    #[test]
    fn windows_no_install_dir_orca_running_is_unknown() {
        let t = Table::new([(100, p(ME, 101, "pernix.exe")), (101, p(ME, 0, "cmd.exe"))]);
        assert_eq!(win(&t, None, true), PeerClass::Unknown);
    }

    #[test]
    fn windows_no_install_dir_orca_not_running_is_outside() {
        let t = Table::new([(100, p(ME, 101, "pernix.exe")), (101, p(ME, 0, "cmd.exe"))]);
        assert_eq!(win(&t, None, false), PeerClass::Outside);
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let d = std::env::temp_dir().join(format!("pernix-peer-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            Scratch(d)
        }
        fn file(&self, rel: &str) -> PathBuf {
            let f = self.0.join(rel);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(&f, b"").unwrap();
            f
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn install_dir_flag_wins() {
        let s = Scratch::new("flag");
        let cli = s.file(&format!("app/resources/bin/{ORCA_CLI}"));
        s.file(&format!("app/{ORCA_APP}"));
        let flag = Path::new("/flag/dir");
        assert_eq!(
            install_dir(Some(flag), Some(&cli), None, &[]).as_deref(),
            Some(flag)
        );
    }

    #[test]
    fn install_dir_walks_up_from_cli() {
        let s = Scratch::new("cli");
        let cli = s.file(&format!("app/resources/bin/{ORCA_CLI}"));
        s.file(&format!("app/{ORCA_APP}"));
        let want = s.0.join("app");
        assert_eq!(install_dir(None, Some(&cli), None, &[]), Some(want.clone()));
        let path =
            std::env::join_paths([s.0.join("empty"), s.0.join("app/resources/bin")]).unwrap();
        assert_eq!(install_dir(None, None, Some(&path), &[]), Some(want));
    }

    #[test]
    fn install_dir_known_paths_need_the_executable() {
        let s = Scratch::new("known");
        let empty = s.0.join("empty");
        s.file(&format!("good/{ORCA_APP}"));
        let good = s.0.join("good");
        let known = [empty.clone(), good.clone()];
        assert_eq!(install_dir(None, None, None, &known), Some(good));
        assert_eq!(install_dir(None, None, None, &[empty]), None);
        // CLI found but no app above it: falls through to known paths.
        let cli = s.file(&format!("lone/bin/{ORCA_CLI}"));
        assert_eq!(
            install_dir(None, Some(&cli), None, &known[1..]),
            Some(s.0.join("good"))
        );
    }

    #[test]
    fn known_dirs_per_os() {
        let dirs = known_dirs(|_| Some("/h".into()));
        assert_eq!(dirs.len(), 2);
    }
}
