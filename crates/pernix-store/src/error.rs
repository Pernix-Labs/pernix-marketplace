//! `StoreError`: every store failure and report as one typed enum (R15).

use core::fmt;
use std::path::{Path, PathBuf};

use pernix_model::{GitSha, HistoryError, IdError, ItemId, Millis, ProjectEventId, TextError};

use crate::frontmatter::FmError;
use crate::text::TimeText;

/// Every failure and every report a store operation returns (R15.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    // setup (R6, R7, R16)
    NotARepo {
        path: PathBuf,
    },
    BareRepo {
        path: PathBuf,
    },
    GitMissing,
    GitUnsupported {
        found: Box<str>,
        need: &'static str,
    },
    /// `worktree`: `path` is a worktree of this repo on another branch. `gone`: `path` is missing,
    /// and git still lists a worktree there that is not on `pernix`.
    PathOccupied {
        path: PathBuf,
        worktree: bool,
        gone: bool,
    },
    /// git lists a worktree at `path` that is not on `pernix`, and on this disk `path` is the live
    /// data folder `data`: their names differ only in case, or are the same where git on Windows
    /// wrote the folder's own case for both.
    DataFolderTwin {
        path: PathBuf,
        data: Box<Path>,
    },
    /// `origin`: the branch is the remote's, there is no local one.
    ForeignBranch {
        origin: bool,
    },
    /// `main`: `path` is the main checkout, not a linked worktree. `gone`: `path` is missing, and
    /// git still lists it because the worktree is locked.
    BranchCheckedOutElsewhere {
        path: PathBuf,
        main: bool,
        gone: bool,
    },
    SchemaTooNew {
        found: u32,
        supported: u32,
    },
    UserUnset,
    BadLogin {
        login: Box<str>,
    },
    // writes (R4, R7, R8, R9, R12)
    Locked {
        holder: Box<str>,
    },
    NotOwnItem {
        login: Box<str>,
    },
    Sealed {
        item: ItemId,
    },
    TooLarge {
        limit: u64,
        size: u64,
    },
    /// `item.md` head block over the 64 KiB the reader accepts (K18).
    FrontmatterTooLarge {
        item: ItemId,
        limit: u64,
        size: u64,
    },
    IdentityUnset,
    NotFound {
        item: ItemId,
    },
    /// `save-charter.base` is not the current charter rev (project-store D4); `(version, rev)`
    /// of the current charter, `None` when there is none. Code `stale-charter`.
    StaleCharter {
        current: Option<(u32, ProjectEventId)>,
    },
    // seal restore (R4)
    /// Not sealed, or its seal check is `Match` (R4.7).
    NotTampered {
        item: ItemId,
    },
    /// Item dir differs between worktree, index and HEAD, or holds pending writes (R4.6).
    /// `paths` item-relative.
    Unclean {
        item: ItemId,
        paths: Box<[PathBuf]>,
    },
    /// The commit that added `seal` is missing or not a store commit (R4.3).
    SealSourceMissing {
        item: ItemId,
    },
    /// Restore wrote the sealed bytes but the seal check is still `Mismatch` (R4.9).
    RestoreIncomplete {
        item: ItemId,
    },
    // data (R2, R3, R13, R14)
    Corrupt {
        path: PathBuf,
        line: u32,
        reason: Corruption,
    },
    DuplicateItem {
        id: ItemId,
        repos: Box<[u16]>,
    },
    // reports inside Outcome (operation succeeded)
    /// `kept`: the quarantine folder with the bytes, `None` when there were none (only deletions).
    /// `off_board`: the item has no `item.md` any more, as a new one after a `git reset`.
    ForeignEdit {
        item: Option<ItemId>,
        paths: Box<[PathBuf]>,
        kept: Option<Box<Path>>,
        off_board: bool,
    },
    LateForSealed {
        item: ItemId,
        paths: Box<[PathBuf]>,
    },
    ForeignCommit {
        sha: GitSha,
        paths: Box<[PathBuf]>,
    },
    MergeKeptBoth {
        path: PathBuf,
    },
    Lww {
        item: ItemId,
        won_at: Millis,
        lost_at: Millis,
    },
    WorktreeRepaired {
        restored: u32,
        lost_pending: bool,
    },
    /// The index of the data worktree was behind the data branch; both are joined now. `items`:
    /// how many it lacked, in full or in part, or held in an older version; 0 when only other
    /// files were behind.
    IndexJoined {
        items: usize,
    },
    /// git could not read the index of the data folder: the file is at `kept` now, and a join
    /// makes a new one.
    IndexBroken {
        kept: PathBuf,
    },
    /// The data folder `path` is missing and git cannot read its `index`. Only that index names the
    /// git objects of the writes not committed yet, so nothing is moved and the repo stays closed.
    IndexBrokenFolderGone {
        path: PathBuf,
        index: Box<Path>,
    },
    Tampered {
        item: ItemId,
    },
    /// Restore wrote back the sealed version of `paths` (item-relative, R4.4).
    SealRestored {
        item: ItemId,
        paths: Box<[PathBuf]>,
    },
    /// `pernix.machine` is set but not a valid machine name; items carry no marker (R5.12).
    /// Never holds the configured value (R5.8).
    MachineInvalid,
    // git and network (R10-R11, R15, R16)
    GitBusy {
        op: GitOp,
    },
    GitTimeout {
        op: GitOp,
    },
    /// `stderr`: first 512 B.
    Git {
        op: GitOp,
        code: Option<i32>,
        stderr: Box<str>,
    },
    AuthFailed {
        remote: Box<str>,
    },
    /// Auth failed and the job had disabled prompting helpers (`PROMPTING` names, R13.3).
    CredentialsNeeded {
        remote: Box<str>,
        op: GitOp,
        filtered: Box<[Box<str>]>,
    },
    Network {
        remote: Box<str>,
        detail: Box<str>,
    },
    PushRaced {
        tries: u8,
    },
    PushRejected {
        remote: Box<str>,
        reason: Box<str>,
    },
    Io {
        path: PathBuf,
        kind: std::io::ErrorKind,
    },
}

/// Why a file failed to parse (`StoreError::Corrupt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corruption {
    Frontmatter(FmError),
    Json,
    Value(TextError),
    Id(IdError),
    Time,
    /// Unknown enum or op name.
    Name,
    Seq(HistoryError),
    Schema,
    /// A sealed-tree path with an empty, `.` or `..` component (R4.8).
    UnsafePath,
}

/// The git step that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GitOp {
    Bootstrap,
    Save,
    Commit,
    Fetch,
    Merge,
    Push,
    Config,
}

impl fmt::Display for GitOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bootstrap => "bootstrap",
            Self::Save => "save",
            Self::Commit => "commit",
            Self::Fetch => "fetch",
            Self::Merge => "merge",
            Self::Push => "push",
            Self::Config => "config",
        })
    }
}

impl fmt::Display for Corruption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frontmatter(k) => write!(f, "bad frontmatter ({k:?})"),
            Self::Json => f.write_str("bad JSON line"),
            Self::Value(e) => write!(f, "bad value ({e:?})"),
            Self::Id(e) => write!(f, "bad id ({e:?})"),
            Self::Time => f.write_str("bad time"),
            Self::Name => f.write_str("unknown name"),
            Self::Seq(e) => write!(f, "bad history order ({e:?})"),
            Self::Schema => f.write_str("bad schema marker"),
            Self::UnsafePath => f.write_str("sealed tree path leaves the item dir"),
        }
    }
}

/// Text on one line: CR and LF become spaces (R15.2).
struct OneLine<'a>(&'a str);

impl fmt::Display for OneLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for part in self
            .0
            .split(['\n', '\r'])
            .filter(|p| !p.is_empty())
            .enumerate()
        {
            if part.0 > 0 {
                f.write_str(" ")?;
            }
            f.write_str(part.1)?;
        }
        Ok(())
    }
}

struct Paths<'a>(&'a [PathBuf]);

impl fmt::Display for Paths<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, p) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            show(f, p)?;
        }
        Ok(())
    }
}

fn show(f: &mut fmt::Formatter<'_>, p: &Path) -> fmt::Result {
    write!(f, "{}", OneLine(&p.to_string_lossy()))
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotARepo { path } => {
                f.write_str("not a git repository: ")?;
                show(f, path)?;
                f.write_str(" — run inside a git checkout")
            }
            Self::BareRepo { path } => {
                f.write_str("bare repository: ")?;
                show(f, path)?;
                f.write_str(" — use a repository with a working tree")
            }
            Self::GitMissing => f.write_str("git not found — install git 2.31 or newer on PATH"),
            Self::GitUnsupported { found, need } => write!(
                f,
                "git {} is too old — install git {need} or newer",
                OneLine(found)
            ),
            // Its index can hold staged work: a move keeps it, a prune or a remove does not.
            Self::PathOccupied { path, gone: true, .. } => {
                show(f, path)?;
                f.write_str(" is missing, and git lists a worktree there that is not on branch pernix — make that folder again, empty, run `git worktree repair` in this repo, unlock the worktree if it is locked, then run `git worktree move \"")?;
                show(f, path)?;
                f.write_str("\" <new path>`")
            }
            // Its index can hold writes not committed yet: a switch keeps them, a prune does not.
            Self::PathOccupied { path, worktree: true, .. } => {
                show(f, path)?;
                f.write_str(" is not on branch pernix — run `git switch pernix` in it, and if that branch was renamed, rename it back first")
            }
            Self::PathOccupied { path, worktree: false, .. } => {
                show(f, path)?;
                f.write_str(" exists and is not the pernix data worktree — move it away")
            }
            // Moved by hand and repaired by path: `git worktree move` of the data folder can pick
            // the other registration, and a `repair` with both at one path mixes them up.
            Self::DataFolderTwin { path, data } => {
                f.write_str("git lists a worktree on another branch at ")?;
                show(f, path)?;
                f.write_str(", which is the data folder ")?;
                show(f, data)?;
                f.write_str(" on this disk — to keep both, move ")?;
                show(f, data)?;
                f.write_str(" to a free path, run `git worktree repair \"<free path>\"` in this repo, make ")?;
                show(f, path)?;
                f.write_str(" again, empty, run `git worktree repair`, unlock that worktree if it is locked, run `git worktree move \"")?;
                show(f, path)?;
                f.write_str("\" <new path>`, then `git worktree move \"<free path>\" \"")?;
                show(f, data)?;
                f.write_str("\"`")
            }
            // A board whose marker was deleted looks the same: a rename takes its items away.
            Self::ForeignBranch { origin: false } => f.write_str(
                "branch pernix has no pernix.toml at its root — if it holds a board, restore pernix.toml from its history and commit it there, else rename that branch",
            ),
            // The fetch leaves a stale `origin/pernix` behind, and an open adopts it.
            Self::ForeignBranch { origin: true } => f.write_str(
                "branch pernix on origin has no pernix.toml at its root — if it holds a board, restore pernix.toml from its history and push it, else rename it on origin and run `git branch -dr origin/pernix` in this repo",
            ),
            Self::BranchCheckedOutElsewhere { path, main, gone } => {
                f.write_str("branch pernix is checked out at ")?;
                show(f, path)?;
                // Its index holds the writes not committed yet: a remove drops them, an unlock
                // lets the next open recover them.
                if *gone {
                    f.write_str(" — run `git worktree unlock \"")?;
                    show(f, path)?;
                    return f.write_str("\"` in this repo");
                }
                f.write_str(if *main {
                    " — switch it to another branch"
                } else {
                    " — commit its changes, then switch that worktree to another branch or remove it"
                })
            }
            Self::SchemaTooNew { found, supported } => write!(
                f,
                "pernix.toml schema {found} is newer than supported {supported} — upgrade pernix, reads continue"
            ),
            Self::UserUnset => f.write_str(
                "git config pernix.user is unset — pass a login or set pernix.user in this repo",
            ),
            Self::BadLogin { login } => write!(
                f,
                "invalid GitHub login \"{}\" — use 1-39 chars of a-z, 0-9 and inner -",
                OneLine(login)
            ),
            Self::Locked { holder } => write!(
                f,
                "data branch locked by {} — stop that process or wait for it",
                OneLine(holder)
            ),
            Self::NotOwnItem { login } => write!(
                f,
                "item belongs to login {}, outside your logins — it is read only here",
                OneLine(login)
            ),
            Self::Sealed { item } => {
                write!(f, "item {item} is sealed — terminal items are read only")
            }
            Self::TooLarge { limit, size } => write!(
                f,
                "attachment of {size} bytes exceeds the {limit} byte limit — shrink or split it"
            ),
            Self::FrontmatterTooLarge { item, limit, size } => write!(
                f,
                "item {item} frontmatter of {size} bytes exceeds the {limit} byte limit — shorten its lists"
            ),
            Self::IdentityUnset => f.write_str(
                "git user.name or user.email is unset — set both, pending writes are kept",
            ),
            Self::NotFound { item } => write!(f, "item {item} not found — refresh the board"),
            Self::StaleCharter { current } => {
                f.write_str("the charter changed since you opened it; ")?;
                match current {
                    Some((v, rev)) => write!(f, "current version {v} ({rev})"),
                    None => f.write_str("no charter is saved"),
                }
            }
            Self::NotTampered { .. } => f.write_str(
                "this item is not tampered (never sealed, or it matches its seal); nothing to restore",
            ),
            Self::Unclean { paths, .. } => write!(
                f,
                "{} local edit(s) in this item: {}. Commit or discard the local edit, or delete it if git ignores it, then restore.",
                paths.len(),
                Paths(paths)
            ),
            Self::SealSourceMissing { .. } => f.write_str(
                "the commit that sealed this item is not in the pernix branch history; nothing changed",
            ),
            Self::RestoreIncomplete { item } => write!(
                f,
                "restore of item {item} did not match its seal — inspect its files and the pernix branch history, then restore again"
            ),
            Self::Corrupt { path, line, reason } => {
                show(f, path)?;
                write!(
                    f,
                    ":{line}: {reason} — fix the file or restore it from the pernix branch history"
                )
            }
            Self::DuplicateItem { id, repos } => write!(
                f,
                "item {id} found in repos {repos:?} — using the first, remove the other clone from the project"
            ),
            Self::ForeignEdit {
                item,
                paths,
                kept,
                off_board,
            } => {
                match item {
                    Some(i) => write!(f, "foreign edit of item {i}: ")?,
                    None => f.write_str("foreign edit in the data worktree: ")?,
                }
                write!(f, "{} — ", Paths(paths))?;
                if let Some(dir) = kept {
                    f.write_str("content kept in ")?;
                    show(f, dir)?;
                    f.write_str(", listed in ")?;
                    show(f, &dir.with_extension("jsonl"))?;
                    f.write_str(", ")?;
                }
                f.write_str(if *off_board {
                    "the item is not on the board"
                } else {
                    "store version restored"
                })
            }
            Self::LateForSealed { item, paths } => write!(
                f,
                "late data for sealed item {item}: {} — bytes kept in quarantine, item unchanged",
                Paths(paths)
            ),
            Self::ForeignCommit { sha, paths } => write!(
                f,
                "commit {sha} not made by pernix changed {} — check the named items",
                Paths(paths)
            ),
            Self::MergeKeptBoth { path } => {
                f.write_str("both sides changed ")?;
                show(f, path)?;
                f.write_str(" — kept ours, theirs is in quarantine")
            }
            Self::Lww {
                item,
                won_at,
                lost_at,
            } => write!(
                f,
                "item {item} edited on two clones — kept the write of {}, the write of {} is in its history",
                TimeText(*won_at),
                TimeText(*lost_at)
            ),
            Self::WorktreeRepaired {
                restored,
                lost_pending,
            } => {
                write!(
                    f,
                    "data worktree repaired, {restored} pending writes restored"
                )?;
                if *lost_pending {
                    f.write_str(" — uncommitted writes were lost with it, recheck recent changes")
                } else {
                    f.write_str(" — nothing to do")
                }
            }
            Self::IndexJoined { items } => {
                f.write_str("the git index of the data folder was behind branch pernix")?;
                if *items > 0 {
                    write!(f, " for {items} item(s)")?;
                }
                f.write_str(" — joined both, no item removed")
            }
            Self::IndexBroken { kept } => {
                f.write_str("git could not read the git index of the data folder — made a new one from branch pernix and the files on disk, the broken file is kept at ")?;
                show(f, kept)
            }
            Self::IndexBrokenFolderGone { path, index } => {
                f.write_str("the data folder ")?;
                show(f, path)?;
                f.write_str(" is missing and git cannot read its index ")?;
                show(f, index)?;
                f.write_str(" — keep that index file, uncommitted changes may exist only in git objects that it names. Put the data folder back from the trash or a copy, and Pernix repairs the index")
            }
            Self::Tampered { item } => write!(
                f,
                "sealed item {item} changed on disk — inspect its files and the pernix branch history"
            ),
            Self::SealRestored { item, paths } => write!(
                f,
                "sealed item {item} restored to its sealed version: {}",
                Paths(paths)
            ),
            Self::MachineInvalid => f.write_str(
                "git config pernix.machine is not a valid machine name — items are written without it, set a valid name",
            ),
            Self::GitBusy { op } => write!(
                f,
                "git {op} busy: another git process holds a lock — data kept, retry shortly"
            ),
            Self::GitTimeout { op } => {
                write!(f, "git {op} timed out — check the remote and retry")
            }
            Self::Git { op, code, stderr } => {
                write!(f, "git {op} failed")?;
                if let Some(c) = code {
                    write!(f, " (exit {c})")?;
                }
                write!(f, ": {} — read the git message above", OneLine(stderr))
            }
            Self::AuthFailed { remote } => write!(
                f,
                "authentication to {} failed — check your git credentials",
                OneLine(remote)
            ),
            Self::CredentialsNeeded {
                remote,
                op,
                filtered,
            } => write!(
                f,
                "git {op} to {} needs credentials from a helper disabled for background jobs ({}) — run the {op} once in a terminal",
                OneLine(remote),
                OneLine(&filtered.join(", "))
            ),
            Self::Network { remote, detail } => write!(
                f,
                "cannot reach {}: {} — retried at the next sync",
                OneLine(remote),
                OneLine(detail)
            ),
            Self::PushRaced { tries } => write!(
                f,
                "push lost the race {tries} times — local commits kept, retried at the next sync"
            ),
            Self::PushRejected { remote, reason } => write!(
                f,
                "push rejected by {} ({}) — local commits kept, allow the branch or set pernix.push=false",
                OneLine(remote),
                OneLine(reason)
            ),
            Self::Io { path, kind } => {
                show(f, path)?;
                write!(f, ": {kind} — check permissions and free disk space")
            }
        }
    }
}

impl std::error::Error for StoreError {}

impl StoreError {
    /// Passes without a change in the repo, so an open that failed with it is tried again
    /// (it_432d0be173).
    pub fn passes(&self) -> bool {
        matches!(
            self,
            Self::GitBusy { .. } | Self::GitTimeout { .. } | Self::Locked { .. }
        )
    }

    /// `Display` for an error that left a repo closed at open: same reason, but the step fixes
    /// the cause (it_dd45ee26dc), or says that the open is tried again when the error `passes`.
    pub fn closed_text(&self) -> String {
        use std::io::ErrorKind as K;
        let step = match self {
            // The bind keeps a set `pernix.user`, so a login alone never replaces it.
            Self::BadLogin { .. } => {
                "run `git config --local --replace-all pernix.user <login>` in this repo"
            }
            Self::GitBusy { .. } => {
                "Pernix tries again by itself. If this stays, delete the lock file, but only if no git process runs in this repo"
            }
            Self::GitTimeout { .. } => {
                "Pernix tries again by itself. If this stays, check that git answers in this repo"
            }
            Self::Locked { .. } => "Pernix tries again by itself. If this stays, stop that process",
            Self::Git { .. } => {
                "copy the repo folder with its .git, then repair the repo or restore the file permission, as git reports"
            }
            Self::Corrupt { .. } => {
                "restore its last good version from the pernix branch history and commit it in .pernix"
            }
            Self::Io { kind, .. } => match kind {
                K::NotFound => "restore it from the pernix branch",
                K::InvalidData | K::AlreadyExists | K::IsADirectory | K::NotADirectory => {
                    "move it away"
                }
                _ => return self.to_string(),
            },
            _ => return self.to_string(),
        };
        let text = self.to_string();
        let reason = text.rsplit_once(" — ").map_or(&*text, |(r, _)| r);
        format!("{reason} — {step}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_is_one_line() {
        let e = StoreError::Git {
            op: GitOp::Push,
            code: Some(1),
            stderr: "fatal: x\r\nhint: y\n".into(),
        };
        assert_eq!(
            e.to_string(),
            "git push failed (exit 1): fatal: x hint: y — read the git message above"
        );
        let e = StoreError::ForeignEdit {
            item: None,
            paths: [PathBuf::from("a/b"), PathBuf::from("c")].into(),
            kept: Some(Path::new("d/quarantine").into()),
            off_board: false,
        };
        assert_eq!(
            e.to_string(),
            "foreign edit in the data worktree: a/b, c — content kept in d/quarantine, listed in d/quarantine.jsonl, store version restored"
        );
        let e = StoreError::Corrupt {
            path: "u/items/it_0000000001/item.md".into(),
            line: 3,
            reason: Corruption::Json,
        };
        assert!(!e.to_string().contains('\n'));
    }

    /// it_dd45ee26dc, it_432d0be173: the text names a step that fixes the cause, and says that
    /// Pernix tries again only for an error that `passes`.
    #[test]
    fn closed_text_names_a_step_or_the_next_try() {
        use std::io::ErrorKind as K;
        let op = GitOp::Bootstrap;
        let io = |kind| StoreError::Io {
            path: "p".into(),
            kind,
        };
        let git = StoreError::Git {
            op,
            code: Some(1),
            stderr: "a — b".into(),
        };
        let commit = |stderr: &str| StoreError::Git {
            op: GitOp::Commit,
            code: Some(128),
            stderr: stderr.into(),
        };
        for (e, want) in [
            (
                StoreError::GitTimeout { op },
                "git bootstrap timed out — Pernix tries again by itself. If this stays, check that git answers in this repo",
            ),
            (
                StoreError::Locked {
                    holder: "pid=1".into(),
                },
                "data branch locked by pid=1 — Pernix tries again by itself. If this stays, stop that process",
            ),
            (
                StoreError::GitBusy { op },
                "git bootstrap busy: another git process holds a lock — Pernix tries again by itself. If this stays, delete the lock file, but only if no git process runs in this repo",
            ),
            // The reason keeps a dash of its own.
            (
                git,
                "git bootstrap failed (exit 1): a — b — copy the repo folder with its .git, then repair the repo or restore the file permission, as git reports",
            ),
            // A broken index, then a broken pack index.
            (
                commit("fatal: index file corrupt"),
                "git commit failed (exit 128): fatal: index file corrupt — copy the repo folder with its .git, then repair the repo or restore the file permission, as git reports",
            ),
            (
                commit("error: index file p.idx is too small"),
                "git commit failed (exit 128): error: index file p.idx is too small — copy the repo folder with its .git, then repair the repo or restore the file permission, as git reports",
            ),
            (io(K::InvalidData), "p: invalid data — move it away"),
            (
                io(K::PermissionDenied),
                "p: permission denied — check permissions and free disk space",
            ),
            (
                StoreError::GitMissing,
                "git not found — install git 2.31 or newer on PATH",
            ),
        ] {
            assert_eq!(e.closed_text(), want);
            assert_eq!(want.contains("tries again by itself"), e.passes(), "{e}");
        }
        for e in [StoreError::GitBusy { op }, StoreError::GitTimeout { op }] {
            assert!(e.to_string().contains("retry"), "{e}");
        }
    }
}
