//! Data worktree: resolve main checkout and common dir, bootstrap, adopt, repair,
//! `info/exclude` (R6, R1.2, R1.6, R7.1-R7.3, R13.6, D16 worktree part).

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::crash::{self, CrashPoint};
use crate::error::{Corruption, GitOp, StoreError};
use crate::git::Git;
use crate::layout::{ATTRIBUTES_FILE, SCHEMA_FILE, TMP_PREFIX, validate_login};

pub(crate) const DATA_DIR: &str = ".pernix";
pub(crate) const BRANCH: &str = "refs/heads/pernix";
pub(crate) const REMOTE_BRANCH: &str = "refs/remotes/origin/pernix";
pub(crate) const SCHEMA: u32 = 1;
const SCHEMA_TOML: &str = "schema = 1\n";
const ATTRIBUTES: &str = "* -text -filter -ident -working-tree-encoding\n*.jsonl merge=union\n";
const EXCLUDE_LINE: &[u8] = b".pernix/";

/// Where one repo lives on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Paths {
    /// Main checkout: first entry of `worktree list`.
    pub(crate) main: PathBuf,
    /// `<common>`: the shared `.git` dir.
    pub(crate) common: PathBuf,
    /// `<main>/.pernix`.
    pub(crate) data: PathBuf,
    /// `<common>/worktrees/<id>` of the data worktree, once it exists.
    pub(crate) data_admin: Option<PathBuf>,
}

/// What bootstrap had to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    /// Branch and worktree were already in place.
    Present,
    Created,
    Adopted,
    Repaired,
}

/// Config values bootstrap reads once (one `config --get-regexp`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) user: Option<Box<str>>,
    pub(crate) push: Option<Box<str>>,
    /// `auto` or `manual`: how `pernix.user` was bound (2026-12-05 ruling).
    pub(crate) bind: Option<Box<str>>,
    pub(crate) name: Option<Box<str>>,
    pub(crate) email: Option<Box<str>>,
    pub(crate) ssh: Option<Box<str>>,
    pub(crate) origin: Option<Box<str>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Boot {
    /// Lowercased `pernix.user`.
    pub(crate) login: Box<str>,
    pub(crate) how: How,
    /// `WorktreeRepaired` when the data worktree was re-added.
    pub(crate) reports: Vec<StoreError>,
    /// `SchemaTooNew` when the marker is newer than `SCHEMA`: refuse writes, allow reads (R1.6).
    pub(crate) too_new: Option<StoreError>,
    pub(crate) config: Config,
}

/// One `worktree list --porcelain -z` record.
#[derive(Debug, Default)]
struct Wt {
    path: PathBuf,
    pernix: bool,
    bare: bool,
    prunable: bool,
}

/// Resolves main checkout, common dir and data dir from any path in any worktree (R6.2, R6.9).
pub(crate) fn locate(git: &Git, path: &Path) -> Result<Paths, StoreError> {
    let not_repo = || StoreError::NotARepo {
        path: path.to_path_buf(),
    };
    if !path.is_dir() {
        return Err(not_repo());
    }
    let args = [
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
        "--is-bare-repository",
    ];
    let out = match git.run(GitOp::Bootstrap, path, &args) {
        Err(StoreError::Git { stderr, .. }) if stderr.contains("not a git repository") => {
            return Err(not_repo());
        }
        r => r?,
    };
    let mut lines = out.split(|&b| b == b'\n');
    let common = os_path(lines.next().unwrap_or_default());
    let list = worktrees(git, path)?;
    let bare = lines.next() == Some(b"true".as_slice());
    let Some(first) = list.first().filter(|w| !w.bare && !bare) else {
        return Err(StoreError::BareRepo {
            path: path.to_path_buf(),
        });
    };
    let data = first.path.join(DATA_DIR);
    Ok(Paths {
        main: first.path.clone(),
        data_admin: admin_of(&common, &data),
        common,
        data,
    })
}

/// What `prepare` found: refusals passed, nothing written yet (fetch-off-core-lock C1).
#[derive(Debug)]
pub(crate) struct Prep {
    pub(crate) config: Config,
    /// Lowercased `pernix.user`, or the login it will be set to.
    pub(crate) login: Box<str>,
    list: Vec<Wt>,
    /// Index in `list` of the live worktree holding `pernix`.
    live: Option<usize>,
    exists: bool,
    /// Tip of the local data branch.
    local: Option<String>,
}

impl Prep {
    /// No local data branch and an `origin` to fetch it from.
    pub(crate) fn needs_fetch(&self) -> bool {
        self.local.is_none() && self.config.origin.is_some()
    }
}

/// Sets up, adopts or repairs the data branch and worktree; idempotent (R6, R7.1-R7.3).
#[cfg(test)]
pub(crate) fn bootstrap(
    git: &Git,
    paths: &mut Paths,
    login: Option<&str>,
) -> Result<Boot, StoreError> {
    let prep = prepare(git, paths, login)?;
    let tip = if prep.needs_fetch() {
        let job = crate::remote::FetchJob {
            git: git.clone(),
            dir: paths.main.clone(),
        };
        // Best effort: no remote branch or no network just means create (R6.1).
        job.run().0.ok().flatten()
    } else {
        None
    };
    complete(git, paths, prep, tip, None)
}

/// Bootstrap up to the local tip probe: config, login, refusals, marker. Writes nothing.
pub(crate) fn prepare(git: &Git, paths: &Paths, login: Option<&str>) -> Result<Prep, StoreError> {
    let main = &paths.main;
    let config = read_config(git, main)?;
    let login = match (&config.user, login) {
        (Some(u), _) => validate_login(u)?,
        (None, Some(l)) => validate_login(l)?,
        (None, None) => return Err(StoreError::UserUnset),
    };

    // Refusals first, so a refused bootstrap writes nothing.
    let list = worktrees(git, main)?;
    let tmp = new_wt(paths);
    let live = list
        .iter()
        .position(|w| w.pernix && !w.prunable && w.path != tmp);
    if let Some(i) = live.filter(|&i| list[i].path != paths.data) {
        return Err(StoreError::BranchCheckedOutElsewhere {
            path: list[i].path.clone(),
            main: i == 0, // git lists the main checkout first
            gone: matches!(list[i].path.try_exists(), Ok(false)),
        });
    }
    let exists = paths.data.symlink_metadata().is_ok();
    let ours = admin_of(&paths.common, &paths.data).is_some();
    // Two registrations at one path: `repair` can give the folder the index of the other one.
    // A `repair` on Windows writes the case on disk for both, so git can list them at one path.
    let other = list
        .iter()
        .find(|w| !w.pernix && is_data(paths, &w.path))
        .map(|w| &w.path);
    if let Some(p) = other.filter(|_| ours) {
        return Err(StoreError::DataFolderTwin {
            path: p.clone(),
            data: paths.data.clone().into(),
        });
    }
    if other.is_some() || exists && live.is_none() && !ours {
        let gone = !exists;
        return Err(StoreError::PathOccupied {
            // The steps for a missing folder name the worktree as git lists it.
            path: other.filter(|_| gone).unwrap_or(&paths.data).clone(),
            worktree: list
                .iter()
                .any(|w| w.path == paths.data && !w.pernix && !w.prunable),
            gone,
        });
    }

    let local = rev(git, main, BRANCH)?;
    if let Some(tip) = &local {
        marker(git, main, tip, false)?;
    }
    Ok(Prep {
        config,
        login,
        list,
        live,
        exists,
        local,
    })
}

/// Bootstrap after the first fetch: adopt `remote_tip` (or a remote ref an earlier fetch
/// left), else create; then the data worktree, exclude line and `pernix.user`.
pub(crate) fn complete(
    git: &Git,
    paths: &mut Paths,
    prep: Prep,
    remote_tip: Option<String>,
    crash: Option<CrashPoint>,
) -> Result<Boot, StoreError> {
    let Prep {
        config,
        login,
        list,
        live,
        exists,
        local,
    } = prep;
    let main = paths.main.clone();
    let mut how = How::Present;
    if local.is_none() {
        let remote = match remote_tip {
            Some(tip) => Some(tip),
            None => rev(git, &main, REMOTE_BRANCH)?,
        };
        let tip = if let Some(tip) = remote {
            marker(git, &main, &tip, true)?;
            how = How::Adopted;
            tip
        } else {
            if config.name.is_none() || config.email.is_none() {
                return Err(StoreError::IdentityUnset);
            }
            how = How::Created;
            orphan(
                git,
                &main,
                &[(ATTRIBUTES_FILE, ATTRIBUTES), (SCHEMA_FILE, SCHEMA_TOML)],
            )?
        };
        git.run(GitOp::Bootstrap, &main, &["update-ref", BRANCH, &tip, ""])?;
    }

    let mut reports = Vec::new();
    let tmp = new_wt(paths);
    let stale = list
        .iter()
        .find(|w| w.pernix && (w.prunable || w.path == tmp));
    let admin = if exists {
        admin_of(&paths.common, &paths.data)
    } else {
        stale.and_then(|w| admin_for(&paths.common, &w.path))
    }
    .filter(|a| a.join("index").is_file());
    if exists {
        let _ = fs::remove_dir_all(new_dir(paths)); // left by a cut repair; harmless if it stays
        if live.is_none() {
            // Ours by admin dir but registered at another path: the repo moved (R6.4).
            repair(git, paths)?;
            how = How::Repaired;
        }
    } else {
        // No `.pernix/` exclude line: this clone never had a data worktree, so nothing was lost.
        let had = has_exclude(&read_exclude(&paths.common)?);
        let restored = if let Some(admin) = &admin {
            revive(git, paths, admin, crash)?
        } else {
            // Registered without an index: nothing in it to keep.
            for wt in stale.map(|w| &w.path).into_iter().chain([&tmp]) {
                if let Some(a) = admin_for(&paths.common, wt) {
                    fs::remove_dir_all(&a).map_err(|e| io(&a, &e))?;
                }
            }
            // A live registration of the missing folder is a locked one: git refuses it.
            let at = if live.is_some() { &paths.data } else { &tmp };
            let admin = register(git, paths, at)?;
            revive(git, paths, &admin, crash)?
        };
        if admin.is_some() || how == How::Present {
            reports.push(StoreError::WorktreeRepaired {
                restored,
                lost_pending: admin.is_none() && had,
            });
        }
        if how == How::Present {
            how = How::Repaired;
        }
    }

    ensure_exclude(&paths.common)?;
    if config.user.is_none() {
        git.run(
            GitOp::Config,
            &main,
            &["config", "--local", "pernix.user", &login],
        )?;
    }
    paths.data_admin = admin_of(&paths.common, &paths.data);
    Ok(Boot {
        login,
        how,
        reports,
        too_new: too_new(&paths.data)?,
        config,
    })
}

/// `SchemaTooNew` when the worktree's marker is newer than `SCHEMA` (R1.6).
pub(crate) fn too_new(data: &Path) -> Result<Option<StoreError>, StoreError> {
    let found = schema(data)?;
    Ok((found > SCHEMA).then_some(StoreError::SchemaTooNew {
        found,
        supported: SCHEMA,
    }))
}

/// Appends `.pernix/` to `<common>/info/exclude` once, keeping prior bytes and line endings (R6.5).
pub(crate) fn ensure_exclude(common: &Path) -> Result<(), StoreError> {
    let info = common.join("info");
    let path = info.join("exclude");
    let mut bytes = read_exclude(common)?;
    if has_exclude(&bytes) {
        return Ok(());
    }
    let eol: &[u8] = if bytes.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.extend_from_slice(eol);
    }
    bytes.extend_from_slice(EXCLUDE_LINE);
    bytes.extend_from_slice(eol);
    fs::create_dir_all(&info).map_err(|e| io(&info, &e))?;
    let tmp = info.join(format!("{TMP_PREFIX}exclude"));
    fs::write(&tmp, &bytes).map_err(|e| io(&tmp, &e))?;
    fs::rename(&tmp, &path).map_err(|e| io(&path, &e))
}

/// Bytes of `<common>/info/exclude`, empty when missing.
fn read_exclude(common: &Path) -> Result<Vec<u8>, StoreError> {
    let path = common.join("info").join("exclude");
    match fs::read(&path) {
        Ok(b) => Ok(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(io(&path, &e)),
    }
}

fn has_exclude(bytes: &[u8]) -> bool {
    bytes
        .split(|&b| b == b'\n')
        .any(|l| l.strip_suffix(b"\r").unwrap_or(l) == EXCLUDE_LINE)
}

/// Orphan commit holding `files` (root blobs), message and trailer of the store; returns its oid.
fn orphan(git: &Git, dir: &Path, files: &[(&str, &str)]) -> Result<String, StoreError> {
    let mut tree = String::new();
    for (name, body) in files {
        let oid = git.run_input(
            GitOp::Bootstrap,
            dir,
            &["hash-object", "-w", "--stdin"],
            body.as_bytes(),
        )?;
        tree.extend(["100644 blob ", &text(&oid), "\t", name, "\n"]);
    }
    let tree = git.run_input(GitOp::Bootstrap, dir, &["mktree"], tree.as_bytes())?;
    let commit = git.run(
        GitOp::Bootstrap,
        dir,
        &[
            "commit-tree",
            "--no-gpg-sign",
            "-m",
            "pernix: init [skip ci]",
            "-m",
            "Pernix-Store: 1",
            &text(&tree),
        ],
    )?;
    Ok(text(&commit))
}

/// Tip of `r`, `None` when the ref does not exist.
fn rev(git: &Git, dir: &Path, r: &str) -> Result<Option<String>, StoreError> {
    match git.run(GitOp::Bootstrap, dir, &["rev-parse", "-q", "--verify", r]) {
        Ok(out) => Ok(Some(text(&out))),
        Err(StoreError::Git { code: Some(1), .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A `pernix` branch without `pernix.toml` at its root is not ours (R6.7). Only a root tree that
/// git could read says so: an unreadable branch can be a real board.
fn marker(git: &Git, dir: &Path, tip: &str, origin: bool) -> Result<(), StoreError> {
    let args = ["ls-tree", "--name-only", tip, SCHEMA_FILE];
    match git.run(GitOp::Bootstrap, dir, &args) {
        Ok(out) if out.is_empty() => Err(StoreError::ForeignBranch { origin }),
        Ok(_) => Ok(()),
        // git can say only "not a tree object", so name the branch.
        Err(StoreError::Git { op, code, stderr }) => {
            let branch = if origin { "origin/pernix" } else { "pernix" };
            Err(StoreError::Git {
                op,
                code,
                stderr: format!("branch {branch} at {tip}: {stderr}").into(),
            })
        }
        Err(e) => Err(e),
    }
}

/// `pernix.toml` must be exactly `schema = <u32>\n` (design "Branch layout").
fn schema(data: &Path) -> Result<u32, StoreError> {
    let path = data.join(SCHEMA_FILE);
    let bytes = fs::read(&path).map_err(|e| io(&path, &e))?;
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| s.strip_prefix("schema = ")?.strip_suffix('\n'))
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| StoreError::Corrupt {
            path: SCHEMA_FILE.into(),
            line: 1,
            reason: Corruption::Schema,
        })
}

fn read_config(git: &Git, dir: &Path) -> Result<Config, StoreError> {
    let re =
        r"^(pernix\.(user|push|bind)|user\.(name|email)|core\.sshcommand|remote\.origin\.url)$";
    let out = match git.run(GitOp::Config, dir, &["config", "-z", "--get-regexp", re]) {
        Err(StoreError::Git { code: Some(1), .. }) => return Ok(Config::default()),
        r => r?,
    };
    let mut c = Config::default();
    for rec in out.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let (key, value) = match rec.iter().position(|&b| b == b'\n') {
            Some(i) => (&rec[..i], &rec[i + 1..]),
            None => (rec, &b""[..]),
        };
        let slot = match key {
            b"pernix.user" => &mut c.user,
            b"pernix.push" => &mut c.push,
            b"pernix.bind" => &mut c.bind,
            b"user.name" => &mut c.name,
            b"user.email" => &mut c.email,
            b"core.sshcommand" => &mut c.ssh,
            b"remote.origin.url" => &mut c.origin,
            _ => continue,
        };
        *slot = Some(String::from_utf8_lossy(value).into()); // last value wins, as in git
    }
    Ok(c)
}

fn worktrees(git: &Git, dir: &Path) -> Result<Vec<Wt>, StoreError> {
    let out = git.run(
        GitOp::Bootstrap,
        dir,
        &["worktree", "list", "--porcelain", "-z"],
    )?;
    let mut list: Vec<Wt> = Vec::new();
    for field in out.split(|&b| b == 0) {
        if let Some(p) = field.strip_prefix(b"worktree ") {
            list.push(Wt {
                path: os_path(p),
                ..Wt::default()
            });
        } else if let Some(w) = list.last_mut() {
            w.pernix |= field == b"branch refs/heads/pernix";
            w.bare |= field == b"bare";
            w.prunable |= field.starts_with(b"prunable");
        }
    }
    Ok(list)
}

/// Whether `p` names the data folder the way the disk compares names. The folder itself can be
/// gone, so `.git` beside it tells whether the disk ignores case.
fn is_data(paths: &Paths, p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default();
    let ignores_case = || {
        let git = |n: &str| canonical(&paths.main.join(n)).ok();
        git(".GIT").is_some() && git(".GIT") == git(".git")
    };
    name.eq_ignore_ascii_case(DATA_DIR)
        && p.parent().map(norm) == Some(norm(&paths.main))
        && (name == DATA_DIR || ignores_case())
}

/// `<common>/worktrees/<id>` named by `<data>/.git`, on any branch. Matched by id, so it also
/// finds the admin dir after the repo moved.
fn linked(common: &Path, data: &Path) -> Option<PathBuf> {
    let link = fs::read(data.join(".git")).ok()?;
    let target = os_path(link.strip_prefix(b"gitdir: ")?.trim_ascii_end());
    Some(common.join("worktrees").join(target.file_name()?))
}

/// `linked`, if it exists and has `pernix` checked out.
fn admin_of(common: &Path, data: &Path) -> Option<PathBuf> {
    let admin = linked(common, data)?;
    let head = fs::read(admin.join("HEAD")).ok()?;
    (head.trim_ascii_end() == b"ref: refs/heads/pernix").then_some(admin)
}

/// Admin dir whose `gitdir` points at `<wt>/.git` (a registered worktree whose dir is gone).
/// `gitdir` is relative to the admin dir under `worktree.useRelativePaths` (git 2.48+).
fn admin_for(common: &Path, wt: &Path) -> Option<PathBuf> {
    let want = norm(&wt.join(".git"));
    fs::read_dir(common.join("worktrees"))
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|a| {
            fs::read(a.join("gitdir"))
                .is_ok_and(|g| norm(&a.join(os_path(g.trim_ascii_end()))) == want)
        })
}

/// Lexically resolves `.`/`..`, then canonicalizes the longest existing ancestor (the tail may be gone).
fn norm(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    let mut tail = Vec::new();
    let mut base = out.as_path();
    while let Some(name) = base.file_name() {
        if let Ok(real) = canonical(base) {
            return tail.iter().rev().fold(real, |a: PathBuf, n| a.join(n));
        }
        tail.push(name);
        let Some(parent) = base.parent() else { break };
        base = parent;
    }
    out
}

/// Where `revive` builds the data folder. Nothing reads it, and only Pernix uses the name.
fn new_dir(paths: &Paths) -> PathBuf {
    paths.main.join(format!("{TMP_PREFIX}data"))
}

/// The data folder while `register` and `revive` build it: same name inside, so the exclude line
/// hides what a cut leaves.
fn new_wt(paths: &Paths) -> PathBuf {
    new_dir(paths).join(DATA_DIR)
}

/// Deletes `new_dir`. A checkout that outlived its daemon can still write there: that passes.
fn clear_new(paths: &Paths) -> Result<(), StoreError> {
    use std::io::ErrorKind as K;
    let tmp = new_dir(paths);
    match fs::remove_dir_all(&tmp) {
        Err(e) if e.kind() == K::DirectoryNotEmpty || cfg!(windows) && e.kind() != K::NotFound => {
            Err(StoreError::GitBusy {
                op: GitOp::Bootstrap,
            })
        }
        Err(e) if e.kind() != K::NotFound => Err(io(&tmp, &e)),
        _ => Ok(()),
    }
}

/// Registers a worktree for `pernix` at `at`, no file checked out, and gives it the index of the
/// branch; returns its admin dir. The index comes last, so without one the next open registers
/// again, and with one it goes on at `revive` (it_432d0be173).
fn register(git: &Git, paths: &Paths, at: &Path) -> Result<PathBuf, StoreError> {
    clear_new(paths)?;
    let args: [&OsStr; 6] = [
        "worktree".as_ref(),
        "add".as_ref(),
        "--quiet".as_ref(),
        "--no-checkout".as_ref(),
        at.as_os_str(),
        "pernix".as_ref(),
    ];
    git.run(GitOp::Bootstrap, &paths.main, &args)?;
    git.run(GitOp::Bootstrap, at, &["read-tree", BRANCH])?;
    let link = at.join(".git");
    // Not `admin_of`: with reftable the HEAD file names no branch.
    linked(&paths.common, at).ok_or_else(|| io(&link, &std::io::ErrorKind::NotFound.into()))
}

/// Builds the data folder from the index of its admin dir: a new one, or a deleted one with its
/// writes not committed yet (D16); returns how many files differ from the branch. The folder gets
/// its name last, so a cut or an object that git cannot give back leaves it missing and the index
/// as it was, and the next open starts again.
fn revive(
    git: &Git,
    paths: &Paths,
    admin: &Path,
    crash: Option<CrashPoint>,
) -> Result<u32, StoreError> {
    clear_new(paths)?;
    let new = new_wt(paths);
    fs::create_dir_all(&new).map_err(|e| io(&new, &e))?;
    let flag = |name: &str, p: &Path| {
        let mut f = OsString::from(name);
        f.push(p);
        f
    };
    // Not through the `.git` file: git may then register the worktree at this path.
    let args = [
        flag("--git-dir=", admin),
        flag("--work-tree=", &new),
        "checkout-index".into(),
        "-a".into(),
    ];
    git.run(GitOp::Bootstrap, &new, &args).map_err(|e| {
        if index_broken(&e) {
            StoreError::IndexBrokenFolderGone {
                path: paths.data.clone(),
                index: admin.join("index").into(),
            }
        } else {
            e
        }
    })?;
    // An index that lacks the marker is behind; the join needs a folder that opens.
    let marker = new.join(SCHEMA_FILE);
    if !marker.exists() {
        let args = ["cat-file", "blob", &format!("{BRANCH}:{SCHEMA_FILE}")];
        let bytes = git.run(GitOp::Bootstrap, &paths.main, &args)?;
        fs::write(&marker, bytes).map_err(|e| io(&marker, &e))?;
    }
    let mut text = [
        &b"gitdir: "[..],
        admin.as_os_str().as_encoded_bytes(),
        b"\n",
    ]
    .concat();
    if cfg!(windows) {
        // git writes `/` there.
        text.iter_mut()
            .filter(|b| **b == b'\\')
            .for_each(|b| *b = b'/');
    }
    let link = new.join(".git");
    fs::write(&link, text).map_err(|e| io(&link, &e))?;
    crash::hit(crash, CrashPoint::BeforeFolderRename);
    // A rename would replace an empty folder on Unix. One with files it never replaces.
    if paths.data.symlink_metadata().is_ok() {
        return Err(StoreError::PathOccupied {
            path: paths.data.clone(),
            worktree: false,
            gone: false,
        });
    }
    fs::rename(&new, &paths.data).map_err(|e| io(&paths.data, &e))?;
    crash::hit(crash, CrashPoint::AfterFolderRename);
    let _ = fs::remove_dir(new_dir(paths)); // empty; the next open tries again
    repair(git, paths)?;
    let args = ["diff-index", "--cached", "--name-only", "-z", BRANCH];
    let out = git.run(GitOp::Bootstrap, &paths.data, &args)?;
    Ok(u32::try_from(out.iter().filter(|&&b| b == 0).count()).unwrap_or(u32::MAX))
}

/// Registers the data worktree at the path where it is. git also repairs every other worktree, and
/// one whose path means the same folder (other case on a Mac) takes over the `.git` file: put back.
fn repair(git: &Git, paths: &Paths) -> Result<(), StoreError> {
    let args: [&OsStr; 3] = [
        "worktree".as_ref(),
        "repair".as_ref(),
        paths.data.as_os_str(),
    ];
    let link = paths.data.join(".git");
    let before = fs::read(&link).map_err(|e| io(&link, &e))?;
    let admin = linked(&paths.common, &paths.data);
    git.run(GitOp::Bootstrap, &paths.main, &args)?;
    if linked(&paths.common, &paths.data) != admin {
        fs::write(&link, before).map_err(|e| io(&link, &e))?;
    }
    Ok(())
}

/// git says that the content of an index is bad. Not a pack index, and not an index that git cannot
/// open: that one can be whole.
fn index_broken(e: &StoreError) -> bool {
    let StoreError::Git { stderr, .. } = e else {
        return false;
    };
    [
        "index file corrupt",
        "index file smaller than expected",
        "broken index, expect ",
        "malformed name field in the index",
        "unordered stage entries",
        "multiple stage entries for merged file",
        "unknown index entry format",
    ]
    .iter()
    .any(|m| stderr.contains(m))
}

/// Moves the index of the data folder aside when git cannot read it, and keeps it under
/// `<common>/pernix/`. Without an index, the next scan joins the branch with the files on disk, so a
/// kill after the move leaves a state that the next open handles too.
pub(crate) fn mend_index(git: &Git, paths: &Paths) -> Result<Option<StoreError>, StoreError> {
    // Reads the whole index and no object. Any other error is left to the step that needs git.
    let args = ["ls-files", "--", SCHEMA_FILE];
    match git.run(GitOp::Bootstrap, &paths.data, &args) {
        Err(e) if index_broken(&e) => {}
        _ => return Ok(None),
    }
    // An admin dir of a linked worktree, so never the index of the user's checkout.
    let Some(admin) = linked(&paths.common, &paths.data) else {
        return Ok(None);
    };
    let dir = paths.common.join("pernix");
    let mut names = (1..).map(|n| dir.join(format!("index.broken-{n}")));
    let free = names.find(|p| p.symlink_metadata().is_err());
    let kept = free.unwrap_or_else(|| unreachable!());
    let index = admin.join("index");
    fs::rename(&index, &kept).map_err(|e| io(&index, &e))?;
    Ok(Some(StoreError::IndexBroken { kept }))
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out.trim_ascii_end()).into_owned()
}

pub(crate) fn os_path(b: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(OsStr::from_bytes(b))
    }
    #[cfg(not(unix))]
    {
        // git prints `C:/x/y`; native separators so returned paths read like the OS's own.
        PathBuf::from(String::from_utf8_lossy(b).replace('/', "\\"))
    }
}

/// `canonicalize` without Windows' `\\?\` verbatim prefix, so it compares equal to the
/// `C:\...` paths git reports (a verbatim prefix never equals a plain drive prefix).
fn canonical(p: &Path) -> std::io::Result<PathBuf> {
    let c = p.canonicalize()?;
    #[cfg(windows)]
    if let Some(s) = c.to_str() {
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{rest}")));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return Ok(PathBuf::from(rest));
        }
    }
    Ok(c)
}

fn io(path: &Path, e: &std::io::Error) -> StoreError {
    StoreError::Io {
        path: path.to_path_buf(),
        kind: e.kind(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::GitEnv;
    use crate::testutil::Scratch;
    use std::time::SystemTime;

    fn git(s: &Scratch) -> Git {
        let (clear, set) = s.env();
        let env = GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        };
        Git::resolve(&env, None).expect("resolve git")
    }

    fn boot(s: &Scratch, dir: &Path, login: Option<&str>) -> Result<(Paths, Boot), StoreError> {
        let mut g = git(s);
        let mut p = locate(&g, dir)?;
        g.common = Some(p.common.clone());
        let b = bootstrap(&g, &mut p, login)?;
        Ok((p, b))
    }

    fn real(p: &Path) -> PathBuf {
        canonical(p).expect("canonicalize")
    }

    fn sh(s: &Scratch, dir: &Path, args: &[&str]) -> String {
        s.ok(dir, args)
    }

    /// Main status clean, data worktree clean on a marker, `.pernix/` excluded once.
    fn assert_set_up(s: &Scratch, p: &Paths) {
        assert_eq!(sh(s, &p.main, &["status", "--porcelain"]), "");
        assert_eq!(
            fs::read_to_string(p.data.join(SCHEMA_FILE)).expect("marker"),
            SCHEMA_TOML
        );
        assert_eq!(
            sh(s, &p.data, &["rev-parse", "--abbrev-ref", "HEAD"]),
            "pernix\n"
        );
        let ex = fs::read(p.common.join("info").join("exclude")).expect("exclude");
        let n = ex
            .split(|&b| b == b'\n')
            .filter(|l| l.strip_suffix(b"\r").unwrap_or(l) == EXCLUDE_LINE)
            .count();
        assert_eq!(n, 1);
        assert!(p.data_admin.as_ref().is_some_and(|a| a.is_dir()));
    }

    /// Stages one new file and one deletion in the data worktree (uncommitted store writes).
    fn stage_pending(s: &Scratch, p: &Paths) {
        fs::create_dir_all(p.data.join("u")).expect("dir");
        fs::write(p.data.join("u/x.txt"), "pending\n").expect("file");
        sh(s, &p.data, &["update-index", "--add", "u/x.txt"]);
        sh(
            s,
            &p.data,
            &["update-index", "--force-remove", ".gitattributes"],
        );
        fs::remove_file(p.data.join(".gitattributes")).expect("rm");
    }

    fn assert_pending_back(s: &Scratch, p: &Paths) {
        assert_eq!(
            sh(s, &p.data, &["status", "--porcelain"]),
            "D  .gitattributes\nA  u/x.txt\n"
        );
        assert_eq!(
            fs::read_to_string(p.data.join("u/x.txt")).expect("x"),
            "pending\n"
        );
        assert!(!p.data.join(".gitattributes").exists());
    }

    /// Orphan `pernix` branch with the given root files (test fixture).
    fn branch_with(s: &Scratch, repo: &Path, files: &[(&str, &str)]) -> String {
        let tip = orphan(&git(s), repo, files).expect("orphan");
        sh(s, repo, &["update-ref", BRANCH, &tip]);
        tip
    }

    /// (path, len, mtime) of every file under `dirs`.
    fn snapshot(dirs: &[&Path]) -> Vec<(PathBuf, u64, SystemTime)> {
        fn walk(d: &Path, out: &mut Vec<(PathBuf, u64, SystemTime)>) {
            for e in fs::read_dir(d).expect("read_dir").map(Result::unwrap) {
                let m = e.metadata().expect("meta");
                if m.is_dir() {
                    walk(&e.path(), out);
                } else {
                    out.push((e.path(), m.len(), m.modified().expect("mtime")));
                }
            }
        }
        let mut out = Vec::new();
        for d in dirs {
            walk(d, &mut out);
        }
        out.sort();
        out
    }

    #[test]
    fn fresh_creates_orphan_worktree_exclude_and_user() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, b) = boot(&s, &repo, Some("AvatarAps")).expect("boot");
        assert_eq!(b.how, How::Created);
        assert_eq!(&*b.login, "avataraps");
        assert!(b.reports.is_empty() && b.too_new.is_none());
        assert_eq!(p.main, real(&repo));
        assert_eq!(p.common, real(&repo).join(".git"));
        assert_eq!(p.data, real(&repo).join(DATA_DIR));
        assert_eq!(sh(&s, &repo, &["config", "pernix.user"]), "avataraps\n");
        assert_set_up(&s, &p);
        assert_eq!(
            fs::read_to_string(p.data.join(ATTRIBUTES_FILE)).expect("attrs"),
            ATTRIBUTES
        );
        assert_eq!(
            sh(&s, &repo, &["log", "--format=%P|%B", "pernix"]),
            "|pernix: init [skip ci]\n\nPernix-Store: 1\n\n"
        );
        assert_eq!(
            sh(&s, &repo, &["ls-tree", "--name-only", "pernix"]),
            ".gitattributes\npernix.toml\n"
        );
        // R6.10: main tracks nothing under .pernix even after `add -A`.
        sh(&s, &repo, &["add", "-A"]);
        sh(&s, &repo, &["commit", "-q", "--allow-empty", "-m", "all"]);
        assert!(!sh(&s, &repo, &["ls-tree", "-r", "--name-only", "main"]).contains(".pernix"));
    }

    #[test]
    fn pernix_user_wins_and_unset_writes_nothing() {
        let s = Scratch::new();
        let repo = s.repo("r");
        assert_eq!(boot(&s, &repo, None).unwrap_err(), StoreError::UserUnset);
        assert!(!repo.join(DATA_DIR).exists());
        assert!(
            !s.git(&repo, &["rev-parse", "-q", "--verify", BRANCH])
                .status
                .success()
        );
        assert_eq!(
            boot(&s, &repo, Some("bad_login")).unwrap_err(),
            StoreError::BadLogin {
                login: "bad_login".into()
            }
        );
        sh(&s, &repo, &["config", "pernix.user", "Bob"]);
        let (_, b) = boot(&s, &repo, Some("other")).expect("boot");
        assert_eq!(&*b.login, "bob");
        assert_eq!(sh(&s, &repo, &["config", "pernix.user"]), "Bob\n");
    }

    #[test]
    fn identity_unset_on_create() {
        let s = Scratch::new();
        let repo = s.repo("r");
        sh(&s, &repo, &["config", "--unset", "user.email"]);
        assert_eq!(
            boot(&s, &repo, Some("u")).unwrap_err(),
            StoreError::IdentityUnset
        );
        assert!(!repo.join(DATA_DIR).exists());
    }

    #[test]
    fn remote_only_branch_is_adopted() {
        let s = Scratch::new();
        let bare = s.bare("remote.git");
        let a = s.clone(&bare, "a");
        boot(&s, &a, Some("u")).expect("boot a");
        sh(&s, &a, &["push", "-q", "origin", "pernix"]);
        let tip = sh(&s, &a, &["rev-parse", "pernix"]);
        let b = s.clone(&bare, "b");
        let (p, boot_b) = boot(&s, &b, Some("u")).expect("boot b");
        assert_eq!(boot_b.how, How::Adopted);
        assert_eq!(sh(&s, &b, &["rev-parse", "pernix"]), tip);
        assert_set_up(&s, &p);
    }

    #[test]
    fn foreign_branch_is_refused_untouched() {
        let s = Scratch::new();
        let repo = s.repo("r");
        sh(&s, &repo, &["branch", "pernix"]);
        let tip = sh(&s, &repo, &["rev-parse", "pernix"]);
        assert_eq!(
            boot(&s, &repo, Some("u")).unwrap_err(),
            StoreError::ForeignBranch { origin: false }
        );
        assert_eq!(sh(&s, &repo, &["rev-parse", "pernix"]), tip);
        assert!(!repo.join(DATA_DIR).exists());
        // Remote-only foreign branch: not adopted.
        let bare = s.bare("remote.git");
        sh(
            &s,
            &repo,
            &["remote", "add", "origin", &bare.to_string_lossy()],
        );
        sh(&s, &repo, &["push", "-q", "origin", "pernix"]);
        sh(&s, &repo, &["branch", "-D", "pernix"]);
        assert_eq!(
            boot(&s, &repo, Some("u")).unwrap_err(),
            StoreError::ForeignBranch { origin: true }
        );
        assert!(
            !s.git(&repo, &["rev-parse", "-q", "--verify", BRANCH])
                .status
                .success()
        );
    }

    /// it_dd45ee26dc: only a root tree git could read makes a branch foreign.
    #[test]
    fn unreadable_branch_is_not_foreign() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let g = git(&s);
        let tip = branch_with(&s, &repo, &[(SCHEMA_FILE, SCHEMA_TOML)]);
        let lose = |spec: &str| {
            let oid = sh(&s, &repo, &["rev-parse", spec]);
            let (dir, file) = oid.trim_end().split_at(2);
            fs::remove_file(repo.join(".git/objects").join(dir).join(file)).expect("rm object");
        };
        lose("pernix:pernix.toml"); // the tree still names it
        assert_eq!(marker(&g, &repo, &tip, false), Ok(()));
        for (spec, origin, name) in [
            ("pernix^{tree}", false, "pernix"),
            ("pernix", true, "origin/pernix"),
        ] {
            lose(spec);
            let e = marker(&g, &repo, &tip, origin).unwrap_err();
            let want = format!("branch {name} at {tip}: fatal: ");
            assert!(
                matches!(&e, StoreError::Git { stderr, .. } if stderr.starts_with(&want)),
                "{e:?}"
            );
        }
    }

    #[test]
    fn branch_without_worktree_is_re_added() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        let tip = sh(&s, &repo, &["rev-parse", "pernix"]);
        sh(&s, &repo, &["worktree", "remove", "--force", ".pernix"]);
        assert!(has_exclude(&read_exclude(&p.common).expect("exclude")));
        let (p2, b) = boot(&s, &repo, None).expect("reboot");
        assert_eq!(b.how, How::Repaired);
        assert_eq!(
            b.reports,
            [StoreError::WorktreeRepaired {
                restored: 0,
                lost_pending: true
            }]
        );
        assert_eq!(sh(&s, &repo, &["rev-parse", "pernix"]), tip);
        assert_eq!(p2.data, p.data);
        assert_set_up(&s, &p2);
    }

    #[test]
    fn branch_without_worktree_in_clone_that_never_had_one_loses_nothing() {
        let s = Scratch::new();
        let repo = s.repo("r");
        branch_with(
            &s,
            &repo,
            &[(ATTRIBUTES_FILE, ATTRIBUTES), (SCHEMA_FILE, SCHEMA_TOML)],
        );
        let (p, b) = boot(&s, &repo, Some("u")).expect("boot");
        assert_eq!(
            b.reports,
            [StoreError::WorktreeRepaired {
                restored: 0,
                lost_pending: false
            }]
        );
        assert_set_up(&s, &p);
    }

    #[test]
    fn relative_gitdir_restores_pending() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let v = sh(&s, &repo, &["--version"]);
        let mut n = v
            .split_whitespace()
            .nth(2)
            .unwrap_or_default()
            .split('.')
            .map(|x| x.parse::<u32>().unwrap_or(0));
        if (n.next().unwrap_or(0), n.next().unwrap_or(0)) < (2, 48) {
            eprintln!("skip: {v}");
            return;
        }
        sh(&s, &repo, &["config", "worktree.useRelativePaths", "true"]);
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        let admin = p.data_admin.clone().expect("admin");
        let gitdir = fs::read(admin.join("gitdir")).expect("gitdir");
        assert!(!os_path(gitdir.trim_ascii_end()).is_absolute());
        stage_pending(&s, &p);
        fs::remove_dir_all(&p.data).expect("rm -rf");
        let (p2, b) = boot(&s, &repo, None).expect("reboot");
        assert_eq!(
            b.reports,
            [StoreError::WorktreeRepaired {
                restored: 2,
                lost_pending: false
            }]
        );
        assert_pending_back(&s, &p2);
    }

    #[test]
    fn rm_rf_restores_pending_from_orphaned_index() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        stage_pending(&s, &p);
        fs::remove_dir_all(&p.data).expect("rm -rf");
        let (p2, b) = boot(&s, &repo, None).expect("reboot");
        assert_eq!(b.how, How::Repaired);
        assert_eq!(
            b.reports,
            [StoreError::WorktreeRepaired {
                restored: 2,
                lost_pending: false
            }]
        );
        assert_pending_back(&s, &p2);
        assert_eq!(sh(&s, &repo, &["status", "--porcelain"]), "");
    }

    #[test]
    fn clean_ffdx_is_repaired() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        stage_pending(&s, &p);
        sh(&s, &repo, &["clean", "-q", "-fdx"]);
        assert!(p.data.exists(), "clean -fdx keeps the nested worktree");
        sh(&s, &repo, &["clean", "-q", "-ffdx"]);
        assert!(!p.data.exists());
        let (p2, b) = boot(&s, &repo, None).expect("reboot");
        assert_eq!(
            b.reports,
            [StoreError::WorktreeRepaired {
                restored: 2,
                lost_pending: false
            }]
        );
        assert_pending_back(&s, &p2);
    }

    #[test]
    fn admin_dir_gone_reports_lost_pending() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        stage_pending(&s, &p);
        fs::remove_dir_all(&p.data).expect("rm data");
        fs::remove_dir_all(p.data_admin.as_ref().expect("admin")).expect("rm admin");
        let (p2, b) = boot(&s, &repo, None).expect("reboot");
        assert_eq!(
            b.reports,
            [StoreError::WorktreeRepaired {
                restored: 0,
                lost_pending: true
            }]
        );
        assert_set_up(&s, &p2);
        assert_eq!(sh(&s, &p2.data, &["status", "--porcelain"]), "");
    }

    #[test]
    fn moved_repo_is_repaired() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        fs::write(p.data.join("keep"), "x").expect("file");
        sh(&s, &p.data, &["update-index", "--add", "keep"]);
        let moved = s.root.join("moved");
        fs::rename(&repo, &moved).expect("mv");
        let (p2, b) = boot(&s, &moved, None).expect("reboot");
        assert_eq!(b.how, How::Repaired);
        assert!(b.reports.is_empty());
        assert_eq!(p2.data, real(&moved).join(DATA_DIR));
        assert_eq!(sh(&s, &p2.data, &["status", "--porcelain"]), "A  keep\n");
        let list = sh(&s, &moved, &["worktree", "list", "--porcelain"]);
        assert!(!list.contains("prunable"), "{list}");
        assert_eq!(boot(&s, &moved, None).expect("again").1.how, How::Present);
    }

    /// `worktree list` without the HEAD lines.
    fn listed(s: &Scratch, repo: &Path) -> Vec<String> {
        let out = sh(s, repo, &["worktree", "list", "--porcelain"]);
        out.lines()
            .filter(|l| !l.starts_with("HEAD "))
            .map(str::to_owned)
            .collect()
    }

    /// The `.git` file of a folder put back is the one git wrote, and git agrees with it.
    #[test]
    fn folder_put_back_is_the_worktree_git_made() {
        for relative in ["false", "true"] {
            let s = Scratch::new();
            let repo = s.repo("r");
            sh(
                &s,
                &repo,
                &["config", "worktree.useRelativePaths", relative],
            );
            let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
            let admin = p.data_admin.clone().expect("admin");
            let files = [p.data.join(".git"), admin.join("gitdir")];
            let before = files.clone().map(|f| fs::read(f).expect("read"));
            let list = listed(&s, &repo);
            stage_pending(&s, &p);
            fs::remove_dir_all(&p.data).expect("rm -rf");
            // Left by a cut; never read.
            fs::create_dir_all(new_dir(&p).join(DATA_DIR).join("u")).expect("left");
            fs::write(new_dir(&p).join(DATA_DIR).join("u/x.txt"), "left").expect("left");
            let (p2, _) = boot(&s, &repo, None).expect("reboot");
            let text = |b: &[Vec<u8>; 2]| b.clone().map(|b| String::from_utf8(b).expect("utf8"));
            let after = files.clone().map(|f| fs::read(f).expect("read"));
            assert_eq!(text(&after), text(&before), "relative: {relative}");
            assert_eq!(listed(&s, &repo), list);
            let data = p2.data.to_string_lossy();
            // With relative paths git 2.54 reports a mismatch on every run, also for its own file.
            let out = s.git(&repo, &["worktree", "repair", &data]);
            assert!(out.status.success());
            assert!(relative == "true" || out.stderr.is_empty(), "{out:?}");
            let repaired = files.map(|f| fs::read(f).expect("read"));
            assert_eq!(text(&repaired), text(&before), "relative: {relative}");
            assert_eq!(p2.data_admin, Some(admin));
            assert_pending_back(&s, &p2);
            assert!(!new_dir(&p2).exists());
        }
    }

    /// Whatever takes the name of the data folder during the repair stays as it is.
    #[test]
    fn folder_that_appears_during_the_repair_is_left_alone() {
        for with in ["empty", "file in it", "file"] {
            let s = Scratch::new();
            let repo = s.repo("r");
            let (mut p, _) = boot(&s, &repo, Some("u")).expect("boot");
            stage_pending(&s, &p);
            fs::remove_dir_all(&p.data).expect("rm -rf");
            let g = git(&s);
            let prep = prepare(&g, &p, None).expect("prepare");
            if with == "file" {
                fs::write(&p.data, "mine").expect("file");
            } else {
                fs::create_dir(&p.data).expect("dir");
                if with == "file in it" {
                    fs::write(p.data.join("mine"), "x").expect("file");
                }
            }
            let before = fs::symlink_metadata(&p.data).expect("meta");
            assert_eq!(
                complete(&g, &mut p, prep, None, None).unwrap_err(),
                StoreError::PathOccupied {
                    path: p.data.clone(),
                    worktree: false,
                    gone: false,
                },
                "{with}"
            );
            let now = fs::symlink_metadata(&p.data).expect("meta");
            assert_eq!(now.modified().ok(), before.modified().ok(), "{with}");
            if with == "file" {
                assert_eq!(fs::read_to_string(&p.data).expect("kept"), "mine");
                fs::remove_file(&p.data).expect("rm");
            } else {
                let n = fs::read_dir(&p.data).expect("dir").count();
                assert_eq!(n, usize::from(with == "file in it"), "{with}");
                fs::remove_dir_all(&p.data).expect("rm");
            }
            let (p2, _) = boot(&s, &repo, None).expect("next open");
            assert_pending_back(&s, &p2);
        }
    }

    /// A locked worktree whose folder is gone stays closed with git's reason, its index as it was.
    #[test]
    fn locked_worktree_without_its_folder_stays_closed() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        stage_pending(&s, &p);
        let data = p.data.to_string_lossy().into_owned();
        sh(&s, &repo, &["worktree", "lock", &data]);
        let away = s.root.join("away");
        fs::rename(&p.data, &away).expect("mv");
        let e = boot(&s, &repo, None).unwrap_err().to_string();
        assert!(e.contains("locked"), "{e}");
        assert!(!p.data.exists());
        sh(&s, &repo, &["worktree", "unlock", &data]);
        let (p2, _) = boot(&s, &repo, None).expect("unlocked");
        assert_pending_back(&s, &p2);
    }

    #[test]
    fn moved_repo_without_its_folder_is_repaired() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        stage_pending(&s, &p);
        fs::remove_dir_all(&p.data).expect("rm -rf");
        let moved = s.root.join("moved");
        fs::rename(&repo, &moved).expect("mv");
        let (p2, _) = boot(&s, &moved, None).expect("reboot");
        assert_eq!(p2.data, real(&moved).join(DATA_DIR));
        assert_pending_back(&s, &p2);
        let list = sh(&s, &moved, &["worktree", "list", "--porcelain"]);
        assert!(!list.contains("prunable"), "{list}");
        assert_eq!(boot(&s, &moved, None).expect("again").1.how, How::Present);
    }

    #[test]
    fn occupied_path_is_left_alone() {
        let s = Scratch::new();
        let repo = s.repo("r");
        fs::create_dir(repo.join(DATA_DIR)).expect("dir");
        fs::write(repo.join(DATA_DIR).join("mine"), "x").expect("file");
        assert_eq!(
            boot(&s, &repo, Some("u")).unwrap_err(),
            StoreError::PathOccupied {
                path: real(&repo).join(DATA_DIR),
                worktree: false,
                gone: false,
            }
        );
        assert_eq!(
            fs::read_to_string(repo.join(DATA_DIR).join("mine")).expect("kept"),
            "x"
        );
        assert!(
            !s.git(&repo, &["rev-parse", "-q", "--verify", BRANCH])
                .status
                .success()
        );
    }

    #[test]
    fn checked_out_elsewhere_is_refused() {
        let s = Scratch::new();
        let repo = s.repo("r");
        boot(&s, &repo, Some("u")).expect("boot");
        sh(&s, &repo, &["worktree", "remove", "--force", ".pernix"]);
        let other = s.root.join("other");
        sh(
            &s,
            &repo,
            &["worktree", "add", "-q", &other.to_string_lossy(), "pernix"],
        );
        assert_eq!(
            boot(&s, &repo, None).unwrap_err(),
            StoreError::BranchCheckedOutElsewhere {
                path: real(&other),
                main: false,
                gone: false
            }
        );
        assert!(!repo.join(DATA_DIR).exists());
        // it_dd45ee26dc: the main checkout itself is never offered for removal.
        sh(
            &s,
            &repo,
            &["worktree", "remove", "--force", &other.to_string_lossy()],
        );
        sh(&s, &repo, &["switch", "-q", "pernix"]);
        let e = boot(&s, &repo, None).unwrap_err();
        assert_eq!(
            e,
            StoreError::BranchCheckedOutElsewhere {
                path: real(&repo),
                main: true,
                gone: false
            }
        );
        assert!(
            e.to_string().ends_with(" — switch it to another branch"),
            "{e}"
        );
    }

    #[test]
    fn bare_and_not_a_repo() {
        let s = Scratch::new();
        let bare = s.bare("b.git");
        assert_eq!(
            boot(&s, &bare, Some("u")).unwrap_err(),
            StoreError::BareRepo { path: bare.clone() }
        );
        let plain = s.root.join("plain");
        fs::create_dir(&plain).expect("dir");
        assert_eq!(
            boot(&s, &plain, Some("u")).unwrap_err(),
            StoreError::NotARepo {
                path: plain.clone()
            }
        );
        let missing = s.root.join("missing");
        assert_eq!(
            boot(&s, &missing, Some("u")).unwrap_err(),
            StoreError::NotARepo { path: missing }
        );
    }

    #[test]
    fn linked_worktree_caller_acts_on_main() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let lw = s.root.join("lw");
        sh(
            &s,
            &repo,
            &["worktree", "add", "-q", "-b", "feat", &lw.to_string_lossy()],
        );
        let (p, b) = boot(&s, &lw, Some("u")).expect("boot");
        assert_eq!(b.how, How::Created);
        assert_eq!(p.main, real(&repo));
        assert!(!lw.join(DATA_DIR).exists());
        assert_set_up(&s, &p);
        assert_eq!(sh(&s, &lw, &["status", "--porcelain"]), "");
        sh(&s, &lw, &["add", "-A"]);
        sh(&s, &lw, &["commit", "-q", "--allow-empty", "-m", "f"]);
        assert!(!sh(&s, &repo, &["ls-tree", "-r", "--name-only", "feat"]).contains(".pernix"));
        // From inside the data worktree too.
        assert_eq!(
            boot(&s, &p.data, None).expect("from data").1.how,
            How::Present
        );
    }

    #[test]
    fn idempotent_rerun_changes_nothing() {
        let s = Scratch::new();
        let repo = s.repo("r");
        let (p, _) = boot(&s, &repo, Some("u")).expect("boot");
        let refs = sh(&s, &repo, &["for-each-ref"]);
        let before = snapshot(&[&p.common, &p.data]);
        let (p2, b) = boot(&s, &repo, Some("someone-else")).expect("rerun");
        assert_eq!(snapshot(&[&p.common, &p.data]), before);
        assert_eq!(sh(&s, &repo, &["for-each-ref"]), refs);
        assert_eq!((b.how, b.reports.len(), &*b.login), (How::Present, 0, "u"));
        assert_eq!(p2, p);
        assert_set_up(&s, &p);
    }

    #[test]
    fn schema_marker_newer_or_malformed() {
        let s = Scratch::new();
        let repo = s.repo("r");
        branch_with(&s, &repo, &[(SCHEMA_FILE, "schema = 2\n")]);
        let (_, b) = boot(&s, &repo, Some("u")).expect("reads allowed");
        assert_eq!(
            b.too_new,
            Some(StoreError::SchemaTooNew {
                found: 2,
                supported: 1
            })
        );
        let s = Scratch::new();
        let repo = s.repo("r");
        branch_with(&s, &repo, &[(SCHEMA_FILE, "schema=1\n")]);
        assert_eq!(
            boot(&s, &repo, Some("u")).unwrap_err(),
            StoreError::Corrupt {
                path: SCHEMA_FILE.into(),
                line: 1,
                reason: Corruption::Schema
            }
        );
    }

    #[test]
    fn exclude_keeps_bytes_and_line_style() {
        let s = Scratch::new();
        let cases: [(&[u8], &[u8]); 6] = [
            (b"", b".pernix/\n"),
            (b"a\nb\n", b"a\nb\n.pernix/\n"),
            (b"a\nb", b"a\nb\n.pernix/\n"),
            (b"a\r\nb\r\n", b"a\r\nb\r\n.pernix/\r\n"),
            (b"a\r\nb", b"a\r\nb\r\n.pernix/\r\n"),
            (b"x\r\n.pernix/\r\ny", b"x\r\n.pernix/\r\ny"),
        ];
        for (i, (old, new)) in cases.iter().enumerate() {
            let common = s.root.join(format!("c{i}"));
            fs::create_dir_all(common.join("info")).expect("info");
            let path = common.join("info").join("exclude");
            fs::write(&path, old).expect("seed");
            ensure_exclude(&common).expect("exclude");
            ensure_exclude(&common).expect("rerun");
            assert_eq!(fs::read(&path).expect("read"), *new, "case {i}");
            assert_eq!(fs::read_dir(common.join("info")).expect("ls").count(), 1);
        }
        let fresh = s.root.join("fresh");
        ensure_exclude(&fresh).expect("missing info dir");
        assert_eq!(
            fs::read(fresh.join("info").join("exclude")).expect("read"),
            b".pernix/\n"
        );
    }
}
