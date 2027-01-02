//! R5 / C2 uninstall and purge. Deletes only path-table paths, after `resolve` refused a data
//! dir that is a symlink, not owned, a filesystem root, home or an ancestor of it, or a repo.
//! Never opens a path listed in `<data>/repos`, a `.pernix/` worktree or `.git/config`.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::lock::{
    INSTALL_LOCK, INSTALL_SIDECAR, InstallLock, RUN_DIR, now_ms, private_dir, write_atomic,
};
use crate::manager::{Def, Manager};
use crate::paths::{Base, BinDir, Os};
use crate::record;
use crate::stop::{Bounds, OpError, Stopped, halt};
use crate::swap::Daemon;

/// Data dir entries plain uninstall deletes (step 4). `install.lock` stays: unlinking it would
/// let a concurrent install lock an unlinked inode while a third run locks a new file. Its
/// sidecar goes with our own lock.
pub const UNINSTALL: [&str; 4] = ["logs", RUN_DIR, "service", record::FILE];

/// R11 uninstall marker: written last by uninstall, kept by `--purge`, deleted by install.
pub const UNINSTALLED: &str = "uninstalled";

/// Data dir entries `--purge` deletes besides [`UNINSTALL`]; plus `watch.jsonl.*`, `reads.json.*`,
/// `identities.json.*`, `settings.json.*`, `*.tmp` and the directories [`DIRS`].
pub const KNOWN: [&str; 9] = [
    "cli.token",
    "session.key",
    "sessions",
    "logins",
    "repos",
    "watch.jsonl",
    "reads.json",
    "identities.json",
    "settings.json",
];

/// Foreman messages with their images, Help's chats and its list of terminals: directories, so
/// not in [`KNOWN`].
const DIRS: [&str; 3] = ["messages", "chats", "help"];

/// Entries that make a data dir pernix's; `resolve` refuses an existing dir with none.
pub const MARKERS: [&str; 6] = [
    record::FILE,
    "cli.token",
    "session.key",
    INSTALL_LOCK,
    "run/pernixd.lock",
    "run/pernixd.pid",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Symlink,
    NotOwned,
    FilesystemRoot,
    Home,
    /// Home unset or not canonicalizable: the home/ancestor check cannot run (fail closed).
    HomeUnknown,
    Repo,
    /// No [`MARKERS`] entry: not a dir pernix created.
    NotAPernixDir,
    Io(String),
}

impl Reason {
    fn as_str(&self) -> &str {
        match self {
            Reason::Symlink => "symlink",
            Reason::NotOwned => "not-owned",
            Reason::FilesystemRoot => "filesystem-root",
            Reason::Home => "home",
            Reason::HomeUnknown => "home-unknown",
            Reason::Repo => "repo",
            Reason::NotAPernixDir => "not-a-pernix-dir",
            Reason::Io(e) => e,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub path: PathBuf,
    pub reason: Reason,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "refusing to remove {}: {}",
            self.path.display(),
            self.reason.as_str()
        )
    }
}

impl std::error::Error for Refusal {}

impl Refusal {
    /// `not-a-pernix-dir` only: the data dir as absent, so uninstall still removes binaries
    /// and definitions but never locks or deletes in the dir.
    pub fn skip_data(&self) -> Option<Resolved> {
        (self.reason == Reason::NotAPernixDir).then(|| Resolved {
            data: self.path.clone(),
            exists: false,
        })
    }
}

/// A data dir `resolve` accepted for deletion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    data: PathBuf,
    exists: bool,
}

impl Resolved {
    pub fn data(&self) -> &Path {
        &self.data
    }
}

fn home(b: &Base<'_>) -> Option<PathBuf> {
    let h = if b.os == Os::Windows {
        &b.userprofile
    } else {
        &b.home
    };
    h.as_deref().filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Step 1 checks, before any change. `euid` is the owner to require (unix; injected by tests);
/// Windows compares the owner SID with the token user.
pub fn resolve(data: &Path, base: &Base<'_>, euid: u32) -> Result<Resolved, Refusal> {
    let refuse = |reason| Refusal {
        path: data.to_path_buf(),
        reason,
    };
    let io = |e: io::Error| refuse(Reason::Io(e.to_string()));
    let meta = match std::fs::symlink_metadata(data) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Resolved {
                data: data.to_path_buf(),
                exists: false,
            });
        }
        Err(e) => return Err(io(e)),
    };
    if meta.file_type().is_symlink() {
        return Err(refuse(Reason::Symlink));
    }
    #[cfg(unix)]
    let owned = crate::owner::owned_by(data, euid).map_err(io)?;
    #[cfg(windows)]
    let owned = {
        let _ = euid;
        crate::owner::owned_by_me(data).map_err(io)?
    };
    if !owned {
        return Err(refuse(Reason::NotOwned));
    }
    let canon = data.canonicalize().map_err(io)?;
    if canon.parent().is_none() {
        return Err(refuse(Reason::FilesystemRoot));
    }
    let h = home(base)
        .and_then(|h| h.canonicalize().ok())
        .ok_or_else(|| refuse(Reason::HomeUnknown))?;
    if h.starts_with(&canon) {
        return Err(refuse(Reason::Home));
    }
    // `.git` in the dir or any ancestor; under home the walk stops before home, so a home
    // kept in git (dotfiles) still uninstalls `~/.pernix`.
    let stop = canon.starts_with(&h).then_some(h.as_path());
    if canon
        .ancestors()
        .take_while(|a| Some(*a) != stop)
        .any(|a| std::fs::symlink_metadata(a.join(".git")).is_ok())
    {
        return Err(refuse(Reason::Repo));
    }
    if !MARKERS
        .iter()
        .any(|m| std::fs::symlink_metadata(data.join(m)).is_ok())
    {
        return Err(refuse(Reason::NotAPernixDir));
    }
    Ok(Resolved {
        data: data.to_path_buf(),
        exists: true,
    })
}

/// What uninstall touches besides the data dir.
pub struct Uninstall<'a> {
    pub resolved: &'a Resolved,
    pub def: &'a Def,
    pub bin: &'a BinDir,
    pub os: Os,
    pub purge: bool,
    pub command: &'a str,
    pub bounds: Bounds,
    /// `%SystemRoot%` for the Windows self-delete (`None` elsewhere).
    pub systemroot: Option<&'a Path>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub stopped: Option<Stopped>,
    pub unregistered: bool,
    pub removed: Vec<PathBuf>,
    /// Unknown data dir entries kept by `--purge`.
    pub kept: Vec<PathBuf>,
    /// Lines for the human (`left <path>; …`).
    pub notes: Vec<String>,
    /// The uninstall marker written by step 7.
    pub marker: Option<PathBuf>,
    /// `--purge` kept `<data>` with `install.lock` and the marker.
    pub purge_kept_marker: bool,
}

impl Report {
    /// R5.4: nothing was installed.
    pub fn nothing(&self) -> bool {
        self.stopped.is_none_or(|s| s == Stopped::NotRunning)
            && !self.unregistered
            && self.removed.is_empty()
    }
}

fn rm_file(p: &Path, r: &mut Report) -> io::Result<()> {
    match std::fs::remove_file(p) {
        Ok(()) => {
            r.removed.push(p.to_path_buf());
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Removes `p` without following it: a dir recursively, anything else unlinked.
fn rm_any(p: &Path, r: &mut Report) -> io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            std::fs::remove_dir_all(p)?;
            r.removed.push(p.to_path_buf());
            Ok(())
        }
        // A link to a dir, or a junction: `remove_file` refuses it, `remove_dir` takes only the link.
        #[cfg(windows)]
        Ok(m) if std::os::windows::fs::FileTypeExt::is_symlink_dir(&m.file_type()) => {
            std::fs::remove_dir(p)?;
            r.removed.push(p.to_path_buf());
            Ok(())
        }
        Ok(_) => rm_file(p, r),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn known(name: &str) -> bool {
    KNOWN.contains(&name)
        || UNINSTALL.contains(&name)
        || name.starts_with("watch.jsonl.")
        || name.starts_with("reads.json.")
        || name.starts_with("identities.json.")
        || name.starts_with("settings.json.")
        || name.ends_with(".tmp")
}

/// Steps 2-7 (design "Uninstall and purge").
pub fn uninstall(
    u: &Uninstall<'_>,
    mgr: &mut dyn Manager,
    daemon: &dyn Daemon,
) -> Result<Report, OpError> {
    let data = u.resolved.data();
    let mut r = Report::default();

    // 2. Lock, stop (no disable: unregister follows), unregister, definition.
    let lock = if u.resolved.exists {
        Some(InstallLock::acquire(data, u.command)?)
    } else {
        None
    };
    let state = mgr.query(u.def)?;
    r.stopped = Some(halt(data, u.def, mgr, daemon, u.bounds)?);
    if state.loaded {
        mgr.unregister(u.def)?;
        r.unregistered = true;
    }
    if let Some(f) = &u.def.file {
        rm_file(f, &mut r)?;
    }

    // 3. Bin dir: our names only, unlinked; never the dir itself on unix.
    let bin = u.bin.path();
    let exe = if u.os == Os::Windows { ".exe" } else { "" };
    for base in ["pernixd", "pernix"] {
        for suffix in ["", ".new", ".old"] {
            let p = bin.join(format!("{base}{exe}{suffix}"));
            let res = rm_file(&p, &mut r);
            if u.os == Os::Windows && base == "pernix" && suffix.is_empty() && res.is_err() {
                // The running `pernix.exe`: rename aside, delete after exit (DQ2 = a).
                let old = bin.join("pernix.exe.old");
                let _ = std::fs::remove_file(&old);
                std::fs::rename(&p, &old)?;
                r.removed.push(p);
                self_delete(u, &mut r);
            } else {
                res?;
            }
        }
    }
    if u.os == Os::Windows {
        // Only when empty; `rd` in the self-delete line covers the running case.
        if std::fs::remove_dir(bin).is_ok()
            && let Some(parent) = bin.parent()
        {
            let _ = std::fs::remove_dir(parent);
        }
    }

    // 4-5. Data dir, under the lock. `install.lock` and the marker stay, also with `--purge`.
    if u.resolved.exists {
        for n in UNINSTALL {
            rm_any(&data.join(n), &mut r)?;
        }
        if u.purge {
            for n in DIRS {
                rm_any(&data.join(n), &mut r)?;
            }
            for e in std::fs::read_dir(data)? {
                let e = e?;
                let p = e.path();
                let name = e.file_name();
                let is_dir = e.file_type()?.is_dir();
                if name == INSTALL_LOCK || name == INSTALL_SIDECAR || name == UNINSTALLED {
                    continue;
                }
                // A KNOWN name that is a directory is not ours: keep it.
                if name.to_str().is_some_and(known) && !is_dir {
                    rm_file(&p, &mut r)?;
                } else {
                    r.kept.push(p);
                }
            }
            if !r.kept.is_empty() {
                r.notes.push(format!(
                    "kept {} unknown entries in {}",
                    r.kept.len(),
                    data.display()
                ));
            }
        }
    }

    // 7. Marker, last, under the lock (R11.1): an absent data dir is created for it.
    let _lock = match lock {
        Some(l) => Some(l),
        None if std::fs::symlink_metadata(data).is_err() => {
            private_dir(data)?;
            Some(InstallLock::acquire(data, u.command)?)
        }
        // `not-a-pernix-dir` (`skip_data`): never write in a dir not ours, so no marker.
        None => return Ok(r),
    };
    let marker = data.join(UNINSTALLED);
    let line = format!("uninstalled by pernix daemon uninstall at {}\n", now_ms());
    write_atomic(&marker, line.as_bytes(), 0o600)?;
    r.marker = Some(marker);
    r.purge_kept_marker = u.purge;
    Ok(r)
}

#[cfg(windows)]
fn self_delete(u: &Uninstall<'_>, r: &mut Report) {
    let note = match u.systemroot {
        Some(root) => match crate::selfdel::spawn(u.bin, root) {
            Ok(Ok(())) => return,
            Ok(Err(unsafe_path)) => unsafe_path.to_string(),
            Err(e) => format!(
                "left {}\\pernix.exe.old ({e}); the next install removes it",
                u.bin.path().display()
            ),
        },
        None => format!(
            "left {}\\pernix.exe.old; the next install removes it",
            u.bin.path().display()
        ),
    };
    r.notes.push(note);
}

#[cfg(not(windows))]
fn self_delete(u: &Uninstall<'_>, r: &mut Report) {
    // `Os::Windows` paths on another host (tests): text only, nothing spawned.
    let _ = u.systemroot;
    r.notes.push(match crate::selfdel::cmdline(u.bin) {
        Ok(_) => format!(
            "left {}\\pernix.exe.old; the next install removes it",
            u.bin.path().display()
        ),
        Err(e) => e.to_string(),
    });
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::swap::Faults;
    use crate::swap::tests::{Dmn, Env, FAST, Mgr, env};
    use std::borrow::Cow;
    use std::rc::Rc;

    fn base(home: &Path) -> Base<'static> {
        Base {
            os: Os::Linux,
            home: Some(Cow::Owned(home.as_os_str().to_owned())),
            userprofile: None,
            localappdata: None,
            xdg_config_home: None,
        }
    }

    fn me() -> u32 {
        crate::owner::euid()
    }

    fn refused(data: &Path, home: &Path, euid: u32) -> Reason {
        resolve(data, &base(home), euid).unwrap_err().reason
    }

    #[test]
    fn purge_refuses_symlink() {
        let e = env("p-sym");
        let real = e.root.join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &e.data).unwrap();
        let err = resolve(&e.data, &base(&e.home), me()).unwrap_err();
        assert_eq!(err.reason, Reason::Symlink);
        assert_eq!(
            err.to_string(),
            format!("refusing to remove {}: symlink", e.data.display())
        );
    }

    #[test]
    fn purge_refuses_not_owned() {
        let e = env("p-own");
        std::fs::create_dir_all(&e.data).unwrap();
        std::fs::write(e.data.join(record::FILE), b"{}").unwrap();
        assert_eq!(
            refused(&e.data, &e.home, me().wrapping_add(1)),
            Reason::NotOwned
        );
        assert!(resolve(&e.data, &base(&e.home), me()).is_ok());
    }

    #[test]
    fn purge_refuses_home() {
        let e = env("p-home");
        assert_eq!(refused(&e.home, &e.home, me()), Reason::Home);
    }

    #[test]
    fn purge_refuses_ancestor_of_home() {
        let e = env("p-anc");
        assert_eq!(refused(&e.root, &e.home, me()), Reason::Home);
    }

    #[test]
    fn purge_refuses_root() {
        use std::os::unix::fs::MetadataExt as _;
        let e = env("p-root");
        let root_uid = std::fs::metadata("/").unwrap().uid();
        assert_eq!(
            refused(Path::new("/"), &e.home, root_uid),
            Reason::FilesystemRoot
        );
    }

    #[test]
    fn purge_refuses_repo() {
        let e = env("p-repo");
        std::fs::create_dir_all(e.data.join(".git")).unwrap();
        assert_eq!(refused(&e.data, &e.home, me()), Reason::Repo);
        std::fs::remove_dir(e.data.join(".git")).unwrap();
        std::fs::write(e.data.join(".git"), "gitdir: x").unwrap();
        assert_eq!(refused(&e.data, &e.home, me()), Reason::Repo);
    }

    #[test]
    fn purge_refuses_when_home_unset() {
        let e = env("p-nohome");
        std::fs::create_dir_all(&e.data).unwrap();
        let mut b = base(&e.home);
        b.home = None;
        let err = resolve(&e.data, &b, me()).unwrap_err();
        assert_eq!(err.reason, Reason::HomeUnknown);
        assert_eq!(
            err.to_string(),
            format!("refusing to remove {}: home-unknown", e.data.display())
        );
        b.home = Some(Cow::Borrowed("".as_ref()));
        assert_eq!(
            resolve(&e.data, &b, me()).unwrap_err().reason,
            Reason::HomeUnknown
        );
    }

    #[test]
    fn purge_refuses_when_home_unresolvable() {
        let e = env("p-badhome");
        std::fs::create_dir_all(&e.data).unwrap();
        let missing = e.root.join("no-such-home");
        assert_eq!(refused(&e.data, &missing, me()), Reason::HomeUnknown);
    }

    /// Round 2: an owned dir without a pernix marker is never deleted, nested in a repo or not.
    #[test]
    fn purge_refuses_not_a_pernix_dir() {
        let e = env("p-marker");
        for n in ["logs", RUN_DIR, "service"] {
            std::fs::create_dir_all(e.data.join(n)).unwrap();
        }
        let err = resolve(&e.data, &base(&e.home), me()).unwrap_err();
        assert_eq!(err.reason, Reason::NotAPernixDir);
        assert_eq!(
            err.to_string(),
            format!("refusing to remove {}: not-a-pernix-dir", e.data.display())
        );
        std::fs::remove_dir(e.data.join(RUN_DIR)).unwrap();
        for m in MARKERS {
            let p = e.data.join(m);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"m").unwrap();
            assert!(resolve(&e.data, &base(&e.home), me()).is_ok(), "{m}");
            std::fs::remove_file(&p).unwrap();
        }
    }

    /// Ruling change: a `.git` in any ancestor refuses (`repo`), up to but not including home
    /// for a dir under home, up to `/` outside it. A git-tracked home still uninstalls.
    #[test]
    fn purge_refuses_dir_inside_checkout() {
        let e = env("p-anc-git");
        let inside = e.home.join("work/sub/data");
        let outside = e.root.join("mono/sub/data");
        for (repo, d) in [
            (e.home.join("work"), &inside),
            (e.root.join("mono"), &outside),
        ] {
            std::fs::create_dir_all(repo.join(".git")).unwrap();
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join(record::FILE), b"{}").unwrap();
            assert_eq!(refused(d, &e.home, me()), Reason::Repo, "{}", d.display());
        }
        // Dotfiles: home is a work tree; `~/.pernix` with a marker resolves.
        std::fs::create_dir_all(e.home.join(".git")).unwrap();
        std::fs::create_dir_all(&e.data).unwrap();
        std::fs::write(e.data.join(record::FILE), b"{}").unwrap();
        assert!(resolve(&e.data, &base(&e.home), me()).is_ok());
    }

    fn uninstall_env(e: &Env, purge: bool) -> Report {
        let resolved = resolve(&e.data, &base(&e.home), me()).unwrap();
        let u = Uninstall {
            resolved: &resolved,
            def: &e.def,
            bin: &e.bin,
            os: Os::Linux,
            purge,
            command: "pernix daemon uninstall",
            bounds: FAST,
            systemroot: None,
        };
        let mut m = Mgr(Rc::clone(&e.world));
        uninstall(&u, &mut m, &Dmn(Rc::clone(&e.world))).unwrap()
    }

    /// A file in each of [`DIRS`].
    const IN_DIRS: [&str; 3] = [
        "messages/ms_0123456789/message.json",
        "chats/ch_0123456789/chat.json",
        "help/terminals.json",
    ];

    fn seed(e: &Env) {
        e.install("0.0.1", &Faults::none()).unwrap();
        for n in [
            "cli.token",
            "session.key",
            "sessions",
            "logins",
            "repos",
            "watch.jsonl",
            "watch.jsonl.1",
            "reads.json",
            "reads.json.bad-1",
            "identities.json",
            "identities.json.bad-1",
            "settings.json",
            "settings.json.bad-1",
            "settings.json.tmp",
            "x.tmp",
        ] {
            std::fs::write(e.data.join(n), b"k").unwrap();
        }
        std::fs::create_dir_all(e.data.join("logs")).unwrap();
        std::fs::write(e.data.join("logs/pernixd.log"), b"l").unwrap();
        for f in IN_DIRS {
            let f = e.data.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b"m").unwrap();
        }
        std::fs::write(e.bin.path().join("other-tool"), b"t").unwrap();
    }

    #[test]
    fn uninstall_keeps_data_and_foreign_bins() {
        let e = env("p-uninst");
        seed(&e);
        let r = uninstall_env(&e, false);
        assert_eq!(r.stopped, Some(Stopped::Graceful));
        assert!(r.unregistered && !r.nothing());
        assert!(e.world.borrow().registered.is_none());
        assert!(!e.def.file.as_ref().unwrap().exists());
        let bins: Vec<_> = std::fs::read_dir(e.bin.path())
            .unwrap()
            .map(|x| x.unwrap().file_name())
            .collect();
        assert_eq!(bins, ["other-tool"], "bin dir names only");
        for gone in UNINSTALL {
            assert!(!e.data.join(gone).exists(), "{gone}");
        }
        // F7: the lock file stays, so a concurrent install never locks an unlinked inode.
        assert!(e.data.join(INSTALL_LOCK).exists(), "install.lock kept");
        for kept in KNOWN {
            assert_eq!(std::fs::read(e.data.join(kept)).unwrap(), b"k", "{kept}");
        }
        for kept in IN_DIRS {
            assert_eq!(std::fs::read(e.data.join(kept)).unwrap(), b"m", "{kept}");
        }
        // Second run: nothing installed.
        assert!(uninstall_env(&e, false).nothing());
    }

    #[test]
    fn purge_keeps_unknown_entries() {
        let e = env("p-purge");
        seed(&e);
        std::fs::write(e.data.join("notes.txt"), b"mine").unwrap();
        std::fs::create_dir_all(e.data.join("repos.d")).unwrap();
        let repo = e.root.join("repo");
        std::fs::create_dir_all(repo.join(".pernix")).unwrap();
        std::fs::write(repo.join(".pernix/item"), b"i").unwrap();
        // `repos` as a directory is not ours: kept, never entered.
        std::fs::remove_file(e.data.join("repos")).unwrap();
        std::os::unix::fs::symlink(&repo, e.data.join("sessions.tmp")).unwrap();
        std::fs::create_dir_all(e.data.join("repos")).unwrap();
        let r = uninstall_env(&e, true);
        let mut kept: Vec<_> = r
            .kept
            .iter()
            .map(|p| p.file_name().unwrap().to_owned())
            .collect();
        kept.sort();
        assert_eq!(kept, ["notes.txt", "repos", "repos.d"]);
        assert!(
            e.data.join(INSTALL_LOCK).exists(),
            "kept entries: install.lock kept"
        );
        assert_eq!(
            r.notes,
            [format!("kept 3 unknown entries in {}", e.data.display())]
        );
        for n in [
            "cli.token",
            "watch.jsonl.1",
            "reads.json",
            "reads.json.bad-1",
            "identities.json",
            "identities.json.bad-1",
            "x.tmp",
            "sessions.tmp",
            "settings.json",
            "settings.json.bad-1",
            "settings.json.tmp",
            "messages",
            "chats",
            "help",
        ] {
            assert!(std::fs::symlink_metadata(e.data.join(n)).is_err(), "{n}");
        }
        assert_eq!(
            std::fs::read(repo.join(".pernix/item")).unwrap(),
            b"i",
            "symlink target untouched"
        );

        std::fs::remove_file(e.data.join("notes.txt")).unwrap();
        std::fs::remove_dir(e.data.join("repos.d")).unwrap();
        std::fs::remove_dir(e.data.join("repos")).unwrap();
        let r = uninstall_env(&e, true);
        assert!(r.kept.is_empty() && r.notes.is_empty());
        assert_eq!(
            names(&e.data),
            [INSTALL_LOCK, UNINSTALLED],
            "R11.2: dir kept"
        );
    }

    /// A link with one of the purged names goes itself; what it points at stays.
    #[test]
    fn purge_removes_links_and_keeps_their_targets() {
        let e = env("p-links");
        seed(&e);
        let outside = e.root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("mine"), b"o").unwrap();
        std::fs::remove_dir_all(e.data.join("chats")).unwrap();
        std::fs::remove_dir_all(e.data.join("help")).unwrap();
        std::fs::remove_file(e.data.join("settings.json")).unwrap();
        for (target, link) in [
            (outside.clone(), "chats"),
            (outside.clone(), "help"),
            (outside.join("mine"), "settings.json"),
        ] {
            std::os::unix::fs::symlink(target, e.data.join(link)).unwrap();
        }
        let r = uninstall_env(&e, true);
        assert!(r.kept.is_empty(), "{:?}", r.kept);
        assert_eq!(names(&e.data), [INSTALL_LOCK, UNINSTALLED]);
        assert_eq!(names(&outside), ["mine"]);
        assert_eq!(std::fs::read(outside.join("mine")).unwrap(), b"o");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|x| x.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn uninstall_writes_marker() {
        use std::os::unix::fs::PermissionsExt as _;
        let e = env("p-mark");
        seed(&e);
        let r = uninstall_env(&e, false);
        let m = e.data.join(UNINSTALLED);
        assert_eq!(r.marker.as_deref(), Some(m.as_path()));
        assert!(!r.purge_kept_marker);
        let text = std::fs::read_to_string(&m).unwrap();
        let ms = text
            .strip_prefix("uninstalled by pernix daemon uninstall at ")
            .and_then(|t| t.strip_suffix('\n'))
            .unwrap();
        assert!(ms.parse::<u64>().unwrap() > 0, "{text}");
        let mode = std::fs::metadata(&m).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(!e.data.join("uninstalled.tmp").exists());
        assert!(!e.data.join(INSTALL_SIDECAR).exists(), "lock released");
    }

    #[test]
    fn uninstall_creates_data_for_marker() {
        use std::os::unix::fs::PermissionsExt as _;
        let e = env("p-mark-new");
        assert!(!e.data.exists());
        let r = uninstall_env(&e, false);
        assert!(r.nothing());
        let mode = std::fs::metadata(&e.data).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert_eq!(names(&e.data), [INSTALL_LOCK, UNINSTALLED]);
    }

    #[test]
    fn uninstall_failure_writes_no_marker() {
        let e = env("p-mark-fail");
        seed(&e);
        let _held = InstallLock::acquire(&e.data, "pernix daemon stop").unwrap();
        let resolved = resolve(&e.data, &base(&e.home), me()).unwrap();
        let u = Uninstall {
            resolved: &resolved,
            def: &e.def,
            bin: &e.bin,
            os: Os::Linux,
            purge: false,
            command: "pernix daemon uninstall",
            bounds: FAST,
            systemroot: None,
        };
        let mut m = Mgr(Rc::clone(&e.world));
        let err = uninstall(&u, &mut m, &Dmn(Rc::clone(&e.world))).unwrap_err();
        assert!(matches!(err, OpError::Busy(_)), "{err}");
        assert!(!e.data.join(UNINSTALLED).exists());
    }

    #[test]
    fn purge_keeps_marker_and_dir() {
        let e = env("p-mark-purge");
        seed(&e);
        let r = uninstall_env(&e, true);
        assert!(r.kept.is_empty() && r.notes.is_empty());
        assert!(r.purge_kept_marker);
        assert_eq!(r.marker, Some(e.data.join(UNINSTALLED)));
        assert_eq!(names(&e.data), [INSTALL_LOCK, UNINSTALLED]);
        // A second purge keeps the old marker out of `kept` and rewrites it.
        let r = uninstall_env(&e, true);
        assert!(r.kept.is_empty() && r.notes.is_empty());
        assert_eq!(names(&e.data), [INSTALL_LOCK, UNINSTALLED]);
    }

    #[test]
    fn purge_after_marker_passes_resolve() {
        let e = env("p-mark-resolve");
        seed(&e);
        uninstall_env(&e, true);
        assert!(resolve(&e.data, &base(&e.home), me()).is_ok());
        assert!(uninstall_env(&e, true).nothing());
    }

    #[test]
    fn windows_running_cli_renamed_aside() {
        // Pure text path on unix hosts: `Os::Windows` names in a scratch bin dir.
        let e = env("p-win");
        std::fs::create_dir_all(e.bin.path()).unwrap();
        std::fs::write(e.bin.path().join("pernixd.exe"), b"d").unwrap();
        let resolved = resolve(&e.data, &base(&e.home), me()).unwrap();
        let u = Uninstall {
            resolved: &resolved,
            def: &e.def,
            bin: &e.bin,
            os: Os::Windows,
            purge: false,
            command: "pernix daemon uninstall",
            bounds: FAST,
            systemroot: None,
        };
        let mut m = Mgr(Rc::clone(&e.world));
        let r = uninstall(&u, &mut m, &Dmn(Rc::clone(&e.world))).unwrap();
        assert!(!e.bin.path().exists(), "empty Windows bin dir removed");
        assert!(r.notes.is_empty());
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    /// A junction (the directory link that needs no right) goes itself; its target stays.
    #[test]
    fn rm_any_removes_a_junction_and_keeps_its_target() {
        let root = std::env::temp_dir().join(format!("pernix-purge-link-{}", std::process::id()));
        let (link, target) = (root.join("chats"), root.join("outside"));
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("mine"), b"o").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&link, &target])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let mut r = Report::default();
        rm_any(&link, &mut r).unwrap();
        assert_eq!(r.removed, std::slice::from_ref(&link));
        assert!(std::fs::symlink_metadata(&link).is_err());
        assert_eq!(std::fs::read(target.join("mine")).unwrap(), b"o");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
