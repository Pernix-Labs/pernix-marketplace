//! `pernix migrate` (migrate spec): pure source parsers, grouping and report, and the command
//! flow of design D8. Sources are read with `fs::read` only; the daemon writes every item.

pub mod group;
pub mod plan;
pub mod registry;
pub mod report;
pub mod specs;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pernix_model::text::{parse_project_key, parse_repo_key};
use pernix_model::wire::{
    ErrorKind, MigrateRequest, MigrateResult, MigrateStatus, ProjectMigratePart,
    ProjectMigrateRequest, ProjectMigrateResult, RepoState, SystemStatus,
};
use pernix_model::{FILE_MAX, ItemId, ProjectKey};
use serde::Deserialize;

use self::group::{Ctx, origin_parts};
use self::report::{Collision, ItemLine, Part, PartLine, Report, Skip, Warn};
use self::specs::{Entry, FileIn};
use crate::cli::{Global, MigrateArgs};
use crate::exit::{self, Local};
use crate::http::{self, Body, Head, Headers, Method};
use crate::{Env, conn, out};

/// Body cap of `POST /api/repos/migrate` (`pernix_api` `MIGRATE_MAX`).
pub const MIGRATE_MAX: usize = 32 << 20;
/// Last stderr line of exit 40 (D8).
pub const RERUN: &str = "rerun the same pernix migrate command to finish; created items, charter and rulings report existing";

/// A source failure before any request: exit 5 (missing, unreadable) or 2 (inside `.pernix/`).
fn local(err: &mut dyn Write, path: &Path, e: &dyn std::fmt::Display) -> u8 {
    let _ = writeln!(err, "migrate: {}: {e}", path.display());
    Local::Local.code()
}

fn refuse_pernix(err: &mut dyn Write, path: &Path) -> u8 {
    let _ = writeln!(
        err,
        "migrate: {}: source inside the repo's .pernix/ data worktree",
        path.display()
    );
    Local::Usage.code()
}

/// Canonical `p`; exit 2 when it lies inside `pernix`, exit 5 when missing.
fn canon(p: &Path, pernix: Option<&Path>, err: &mut dyn Write) -> Result<PathBuf, u8> {
    let c = fs::canonicalize(p).map_err(|e| local(err, p, &e))?;
    if pernix.is_some_and(|d| c.starts_with(d)) {
        return Err(refuse_pernix(err, p));
    }
    Ok(c)
}

/// A listed entry, canonical; `None` when it cannot be resolved (dangling symlink, no access),
/// which the scan skips (review r2 #4). Exit 2 when it lies inside `pernix`.
fn canon_entry(p: &Path, pernix: &Path, err: &mut dyn Write) -> Result<Option<PathBuf>, u8> {
    match fs::canonicalize(p) {
        Err(_) => Ok(None),
        Ok(c) if c.starts_with(pernix) => Err(refuse_pernix(err, p)),
        Ok(c) => Ok(Some(c)),
    }
}

const UNREADABLE: &str = "unreadable";

/// Length first; a file over `FILE_MAX` is not read (`bytes` empty).
fn read_file(p: &Path) -> io::Result<(u64, Vec<u8>)> {
    let len = fs::metadata(p)?.len();
    if len > FILE_MAX {
        return Ok((len, Vec::new()));
    }
    Ok((len, fs::read(p)?))
}

/// A foreman file (`name` in the canonical foreman `dir`), whole; over `FILE_MAX` is an
/// unreadable source. A symlink resolving outside `dir` is skipped (`None`), never read.
fn read_whole(
    dir: &Path,
    name: &str,
    pernix: &Path,
    skips: &mut Vec<Skip>,
    err: &mut dyn Write,
) -> Result<Option<Vec<u8>>, u8> {
    let p = dir.join(name);
    // A missing file is a missing source (exit 5); a present but unresolvable one is skipped.
    if fs::symlink_metadata(&p).is_err() {
        canon(&p, Some(pernix), err)?;
    }
    let Some(c) = canon_entry(&p, pernix, err)? else {
        skips.push(Skip::new(name, None, None, UNREADABLE));
        return Ok(None);
    };
    if !c.starts_with(dir) {
        skips.push(Skip::new(
            name,
            None,
            None,
            "symlink outside the foreman dir",
        ));
        return Ok(None);
    }
    let Ok((len, b)) = read_file(&c) else {
        skips.push(Skip::new(name, None, None, UNREADABLE));
        return Ok(None);
    };
    if len > FILE_MAX {
        return Err(local(err, &p, &format!("over {FILE_MAX} bytes")));
    }
    Ok(Some(b))
}

const OUTSIDE: &str = "symlink outside docs/specs";

/// Entries directly under the canonical `root` (`docs/specs`) and the files of each dir (D8
/// step 3). An entry resolving outside `root` (a symlink) is skipped, never read.
fn read_specs(
    root: &Path,
    pernix: &Path,
    skips: &mut Vec<Skip>,
    err: &mut dyn Write,
) -> Result<Vec<Entry>, u8> {
    let mut out = Vec::new();
    for e in fs::read_dir(root).map_err(|e| local(err, root, &e))? {
        let e = e.map_err(|e| local(err, root, &e))?;
        let name: Box<str> = e.file_name().to_string_lossy().into();
        let shown = format!("{}/{name}", specs::ROOT);
        let Some(p) = canon_entry(&e.path(), pernix, err)? else {
            skips.push(Skip::new(&shown, None, None, UNREADABLE));
            continue;
        };
        if !p.starts_with(root) {
            skips.push(Skip::new(&shown, None, None, OUTSIDE));
            continue;
        }
        if !p.is_dir() {
            out.push(Entry::File(name));
            continue;
        }
        let (mut files, mut dirs) = (Vec::new(), Vec::new());
        let Ok(rd) = fs::read_dir(&p) else {
            skips.push(Skip::new(&shown, None, None, UNREADABLE));
            continue;
        };
        for f in rd {
            let Ok(f) = f else {
                skips.push(Skip::new(&shown, None, None, UNREADABLE));
                continue;
            };
            let n: Box<str> = f.file_name().to_string_lossy().into();
            let path = format!("{shown}/{n}");
            let Some(fp) = canon_entry(&f.path(), pernix, err)? else {
                skips.push(Skip::new(&path, None, None, UNREADABLE));
                continue;
            };
            if !fp.starts_with(root) {
                skips.push(Skip::new(&path, None, None, OUTSIDE));
                continue;
            }
            if fp.is_dir() {
                dirs.push(n);
                continue;
            }
            let Ok((len, bytes)) = read_file(&fp) else {
                skips.push(Skip::new(&path, None, None, UNREADABLE));
                continue;
            };
            files.push(FileIn {
                name: n,
                len,
                bytes,
            });
        }
        out.push(Entry::Dir { name, files, dirs });
    }
    Ok(out)
}

/// The CLI listener and its token.
struct Daemon {
    data: PathBuf,
    listener: PathBuf,
    token: [u8; 64],
    timeout: Duration,
    terminal: Option<Box<str>>,
    agent: Option<Box<str>>,
}

impl Daemon {
    fn open(global: &Global, env: &Env, err: &mut dyn Write) -> Option<Daemon> {
        let Some(data) = conn::data_dir(global.data_dir.as_deref(), env) else {
            let _ = writeln!(err, "no data dir: set HOME or pass --data-dir");
            return None;
        };
        let listener = match conn::listener(&data) {
            Ok(l) => l,
            Err(e) => {
                conn::unreachable(err, &data, &data.join("run").join("pipe"), &e);
                return None;
            }
        };
        let token = match conn::token(&data) {
            Ok(t) => t,
            Err(e) => {
                conn::unreachable(err, &data, &listener, &e);
                return None;
            }
        };
        Some(Daemon {
            data,
            listener,
            token,
            timeout: Duration::from_secs(global.timeout),
            terminal: crate::build::claim(env),
            agent: crate::build::agent(env),
        })
    }

    fn call(
        &self,
        method: Method,
        path: &str,
        body: &[u8],
        health: bool,
        err: &mut dyn Write,
    ) -> Result<(Head, Vec<u8>), Local> {
        let mut c = conn::connect(&self.listener, self.timeout).map_err(|_| Local::Unreachable)?;
        let _ = c.set_read_timeout(Some(self.timeout));
        let h = Headers {
            token: &self.token,
            terminal: self.terminal.as_deref(),
            agent: self.agent.as_deref(),
            key: None,
        };
        if health && let Some(r) = http::healthz(&mut c, &h, err)? {
            return Ok(r);
        }
        let b = if body.is_empty() {
            Body::Empty
        } else {
            Body::Json(body)
        };
        let head = http::request(&mut c, method, path, &h, b)?;
        let body = http::read_body(&mut c, &head)?;
        Ok((head, body))
    }

    /// Prints a transport failure; returns its code.
    fn lost(&self, err: &mut dyn Write, l: Local) -> u8 {
        match l {
            Local::Unreachable => {
                conn::unreachable(err, &self.data, &self.listener, &io::Error::other("lost"));
            }
            Local::Protocol => {} // `healthz` printed the mismatch line
            _ => {
                let _ = writeln!(err, "internal: unexpected response from pernixd");
            }
        }
        l.code()
    }
}

/// A daemon error answer printed as `<kind>: <message>`; its exit code.
fn refused(head: &Head, body: &[u8], err: &mut dyn Write) -> u8 {
    if !head.json {
        let _ = writeln!(err, "internal: HTTP {} from pernixd", head.status);
        return Local::Internal.code();
    }
    out::error(err, body).unwrap_or_else(|l| {
        let _ = writeln!(err, "internal: undecodable error body from pernixd");
        l.code()
    })
}

/// A pernixd without the project routes is named before any write (F4, R12.2): exit 16 with
/// the `pernix project` upgrade line. A `not-found` project is fine: migrate may create it.
fn project_routes(d: &Daemon, project: &ProjectKey, err: &mut dyn Write) -> Result<(), u8> {
    let path = format!(
        "/api/project?project={}",
        crate::build::pct(project.as_str())
    );
    let (head, body) = d
        .call(Method::Get, &path, &[], false, err)
        .map_err(|l| d.lost(err, l))?;
    if head.status == 404 && head.json && crate::project::no_route(&body) {
        let v = d
            .call(Method::Get, "/healthz", &[], false, &mut io::sink())
            .ok()
            .and_then(|(_, b)| serde_json::from_slice::<serde_json::Value>(&b).ok());
        let v = v
            .as_ref()
            .and_then(|v| v["version"].as_str())
            .unwrap_or("unknown");
        let _ = writeln!(
            err,
            "pernixd {v} does not know pernix project; upgrade pernixd"
        );
        return Err(exit::code(ErrorKind::NotFound));
    }
    Ok(())
}

/// `GET /api/system` through a `Value`: rows borrow strings, and escaped text (a Windows path
/// or pipe name) cannot borrow from the body bytes.
fn system(v: &serde_json::Value) -> Option<SystemStatus<'_>> {
    SystemStatus::deserialize(v).ok()
}

/// The target repo row of `GET /api/system` (D3): repo key, project key, project warning.
fn target_repo(
    d: &Daemon,
    repo: &Path,
    shown: &Path,
    err: &mut dyn Write,
) -> Result<
    (
        pernix_model::RepoKey,
        pernix_model::ProjectKey,
        Option<String>,
    ),
    u8,
> {
    let (head, body) = d
        .call(Method::Get, "/api/system", &[], true, err)
        .map_err(|l| d.lost(err, l))?;
    if head.status != 200 {
        return Err(refused(&head, &body, err));
    }
    let v = serde_json::from_slice::<serde_json::Value>(&body).ok();
    let sys = v.as_ref().and_then(system).ok_or_else(|| {
        let _ = writeln!(err, "internal: unexpected response from pernixd");
        Local::Internal.code()
    })?;
    let row = sys
        .repos
        .iter()
        .find(|r| fs::canonicalize(r.path).is_ok_and(|p| p == repo));
    let Some(row) = row else {
        let _ = writeln!(
            err,
            "{}: repo {} is not open in pernixd",
            out::name(&ErrorKind::NotFound),
            shown.display()
        );
        return Err(exit::code(ErrorKind::NotFound));
    };
    let closed = matches!(
        row.state,
        RepoState::NeedsLogin | RepoState::SkippedNotGit | RepoState::Unreadable { .. }
    );
    if row.login.is_none() || closed {
        // The daemon's words for a closed repo (`Slot::refusal`). A repo still opening keeps its
        // login, so it passes this check and the daemon answers `first fetch pending`.
        let why = match row.state {
            RepoState::NeedsLogin => format!(
                "needs a login: run `pernix repo login {} --login <login>`",
                row.repo
            ),
            RepoState::SkippedNotGit => {
                "is not a git checkout, so pernix does not open it".to_owned()
            }
            RepoState::Unreadable { reason } => format!(
                "cannot be read: {reason}, then run `pernix repo login {} --login <login>`",
                row.repo
            ),
            _ => "is not open".to_owned(),
        };
        let _ = writeln!(
            err,
            "{}: repo {}: {why}",
            out::name(&ErrorKind::Unavailable),
            shown.display()
        );
        return Err(exit::code(ErrorKind::Unavailable));
    }
    let key = parse_repo_key(row.repo).map_err(|_| {
        let _ = writeln!(err, "internal: unexpected repo key from pernixd");
        Local::Internal.code()
    })?;
    if let Some(p) = row.project.and_then(|p| parse_project_key(p).ok()) {
        return Ok((key, p, None));
    }
    let p = parse_project_key(row.name)
        .or_else(|_| parse_project_key(row.repo))
        .map_err(|_| {
            let _ = writeln!(err, "internal: unexpected repo key from pernixd");
            Local::Internal.code()
        })?;
    let w = format!("repo has no project; items use project {}", p.as_str());
    Ok((key, p, Some(w)))
}

/// D8 steps 1-6; exit codes per the D8 table.
pub fn run(
    args: &MigrateArgs,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match flow(args, global, env, out, err) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn flow(
    args: &MigrateArgs,
    global: &Global,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    // 2. Canonical paths; the R2.2 check before any read.
    let shown = args.repo.clone().unwrap_or_else(|| PathBuf::from("."));
    let repo = canon(&shown, None, err)?;
    let pernix = fs::canonicalize(repo.join(".pernix")).unwrap_or_else(|_| repo.join(".pernix"));
    let specs_dir = canon(&repo.join(specs::ROOT), Some(&pernix), err)?;
    let foreman = match &args.foreman {
        Some(f) => Some(canon(f, Some(&pernix), err)?),
        None => None,
    };
    // 3. Read every source.
    let mut link_skips = Vec::new();
    let entries = read_specs(&specs_dir, &pernix, &mut link_skips, err)?;
    let (plan, registry) = match &foreman {
        Some(f) => (
            read_whole(f, plan::PATH, &pernix, &mut link_skips, err)?.map(|b| plan::parse(&b)),
            read_whole(f, registry::PATH, &pernix, &mut link_skips, err)?
                .map(|b| registry::parse(&b)),
        ),
        None => (None, None),
    };
    // 4. Parse and group.
    let ctx = Ctx {
        target: group::target_name(&repo),
        foreman_inside: foreman.as_deref().is_some_and(|f| group::inside(f, &repo)),
        foreman_repo: foreman.as_deref().map_or_else(
            || "unknown".into(),
            |f| group::foreman_repo(f, |p| p.symlink_metadata().is_ok()),
        ),
    };
    let parsed = specs::parse(&entries);
    let g = group::group(&parsed, plan.as_ref(), registry.as_ref(), &ctx);
    link_skips.extend(g.skips);
    let mut rep = Report {
        skips: link_skips,
        warnings: g.warnings,
        ..Report::default()
    };
    // 5. Target repo.
    let Some(d) = Daemon::open(global, env, err) else {
        return Err(Local::Unreachable.code());
    };
    let (repo_key, project, warn) = target_repo(&d, &repo, &shown, err)?;
    if let Some(w) = warn {
        rep.warnings.push(Warn::new(&ctx.target, None, w));
    }
    let parts = project_parts(plan.as_ref());
    if !parts.is_empty() {
        project_routes(&d, &project, err)?;
    }
    // 6. One request per record, source order.
    let fail_at: Option<usize> = env
        .pernix_test_migrate_fail_at
        .as_deref()
        .and_then(|v| v.to_str()?.parse().ok())
        .filter(|_| cfg!(feature = "fake"));
    let seam = |n: usize, err: &mut dyn Write| {
        let _ = writeln!(
            err,
            "{}: test seam: request {n} failed",
            out::name(&ErrorKind::Store)
        );
        exit::code(ErrorKind::Store)
    };
    let mut fail = |rep: &Report, created: usize, code: u8, err: &mut dyn Write| {
        print(rep, global, out);
        if created == 0 {
            return code;
        }
        let _ = writeln!(err, "{RERUN}");
        exit::Migrate::Partial.code()
    };
    let mut seen: Vec<(ItemId, Box<str>)> = Vec::new();
    let mut created = 0usize;
    let sent = g.records.len();
    for (i, r) in g.records.into_iter().enumerate() {
        let (path, line) = origin_parts(&r.item.origin);
        let req = MigrateRequest {
            repo: repo_key,
            project,
            dry_run: args.dry_run,
            item: r.item,
        };
        // shortcut: these wire types have no fallible serialize path; an empty body is refused.
        let body = serde_json::to_vec(&req).unwrap_or_default();
        if body.len() > MIGRATE_MAX {
            rep.skips
                .push(Skip::new(&path, line, None, "item over 32 MiB"));
            continue;
        }
        let answer = if fail_at == Some(i + 1) {
            Err(seam(i + 1, err))
        } else {
            match d.call(Method::Post, "/api/repos/migrate", &body, false, err) {
                Err(l) => Err(d.lost(err, l)),
                Ok((head, b)) if head.status != 200 => Err(refused(&head, &b, err)),
                Ok((_, b)) => serde_json::from_slice::<MigrateResult>(&b).map_err(|_| {
                    let _ = writeln!(err, "internal: unexpected response from pernixd");
                    Local::Internal.code()
                }),
            }
        };
        let res = match answer {
            Ok(res) => res,
            Err(code) => return Err(fail(&rep, created, code, err)),
        };
        let source = req.item.source;
        let mut warnings = res.warnings.into_vec().into_iter();
        let held = seen.iter().find(|(id, k)| *id == res.id && *k != source);
        if res.result == MigrateStatus::Collision {
            let a = warnings
                .next()
                .unwrap_or_else(|| "unrecorded source key".into());
            rep.collisions.push(Collision { a, b: source });
        } else if let Some((_, a)) = held {
            rep.collisions.push(Collision {
                a: a.clone(),
                b: source,
            });
        } else {
            if res.result == MigrateStatus::Created && !args.dry_run {
                created += 1;
            }
            rep.items.push(ItemLine {
                id: res.id,
                source: source.clone(),
                ty: req.item.ty,
                status: req.item.status,
                result: res.result,
                active: r.active,
            });
            seen.push((res.id, source));
        }
        rep.warnings
            .extend(warnings.map(|w| Warn::new(&path, line, w)));
    }
    // 7. Project parts (project-store D10): the charter, then the rulings in file order.
    let path = format!(
        "/api/project/migrate?project={}",
        crate::build::pct(project.as_str())
    );
    for (k, (part, kind, line, end)) in parts.into_iter().enumerate() {
        let n = sent + k + 1;
        let req = ProjectMigrateRequest {
            repo: repo_key,
            dry_run: args.dry_run,
            part,
        };
        // shortcut: these wire types have no fallible serialize path; an empty body is refused.
        let body = serde_json::to_vec(&req).unwrap_or_default();
        let answer = if fail_at == Some(n) {
            Err(seam(n, err))
        } else {
            match d.call(Method::Post, &path, &body, false, err) {
                Err(l) => Err(d.lost(err, l)),
                Ok((head, b)) if head.status != 200 => Err(refused(&head, &b, err)),
                Ok((_, b)) => serde_json::from_slice::<ProjectMigrateResult>(&b).map_err(|_| {
                    let _ = writeln!(err, "internal: unexpected response from pernixd");
                    Local::Internal.code()
                }),
            }
        };
        let res = match answer {
            Ok(res) => res,
            Err(code) => return Err(fail(&rep, created, code, err)),
        };
        if res.result == MigrateStatus::Created && !args.dry_run {
            created += 1;
        }
        rep.project.push(PartLine {
            part: kind,
            result: res.result,
            line,
            end,
        });
    }
    print(&rep, global, out);
    if args.dry_run {
        let _ = writeln!(err, "dry run: nothing written");
    }
    Ok(())
}

/// Charter first, then the rulings in file order, each with its plan.md lines.
fn project_parts(plan: Option<&plan::Plan>) -> Vec<(ProjectMigratePart, Part, u32, Option<u32>)> {
    let Some(p) = plan else {
        return Vec::new();
    };
    let charter = p.charter.iter().map(|c| {
        let part = ProjectMigratePart::Charter {
            text: c.text.clone(),
            origin: format!("{}:{}-{}", plan::PATH, c.start, c.end).into(),
        };
        (part, Part::Charter, c.start, Some(c.end))
    });
    let rulings = p.rulings.iter().map(|r| {
        let part = ProjectMigratePart::Ruling {
            quote: r.quote.clone(),
            given: r.given,
            origin: format!("{}:{}", plan::PATH, r.line).into(),
        };
        (part, Part::Ruling, r.line, None)
    });
    charter.chain(rulings).collect()
}

fn print(rep: &Report, global: &Global, out: &mut dyn Write) {
    let _ = if global.json {
        writeln!(out, "{}", rep.json())
    } else {
        out.write_all(rep.text().as_bytes())
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows `GET /api/system`: escaped `cliSocket` and repo `path` decode through `system`.
    #[test]
    fn system_status_with_escaped_windows_paths_decodes() {
        let daemon = r#"{"version":"0.0.1","build":"b","uptimeMs":1,"uiAddr":"127.0.0.1:1","ui":"ok","cliSocket":"\\\\.\\pipe\\pernix","startsAtLogin":null,"orcaInstallDir":null,"web":"embedded"}"#;
        let section = r#"{"section":"terminals","path":"cli","ageMs":null}"#;
        let orca = format!(
            r#"{{"state":{{"unavailable":{{"reason":"no-socket","since":1}}}},"lastGoodRead":null,"terminals":3,"projects":1,"sections":[{}]}}"#,
            [section; 9].join(",")
        );
        let repo = r#"{"repo":"r1","name":"r","path":"C:\\repos\\r","project":"p","login":"u","lastPush":null,"lastFetch":null,"items":0,"state":"in-sync"}"#;
        let body = format!(
            r#"{{"daemon":{daemon},"orca":{orca},"sync":{{"reposScanned":0,"lastPush":null,"lastFetch":null,"commitsWaiting":0,"ownLogins":[]}},"repos":[{repo}]}}"#
        );
        assert!(serde_json::from_slice::<SystemStatus<'_>>(body.as_bytes()).is_err());
        let v = serde_json::from_slice(body.as_bytes()).unwrap();
        let s = system(&v).unwrap();
        assert_eq!(s.daemon.cli_socket, r"\\.\pipe\pernix");
        assert_eq!(s.repos[0].path, r"C:\repos\r");
    }
}
