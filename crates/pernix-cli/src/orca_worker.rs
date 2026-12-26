//! Orca dispose calls (C10, DD3): `worker-show`, `worker-list`, `worker-release`,
//! `terminal list`, `terminal close`, `worktree rm`, from the CLI only. Field ladders of
//! claude-marketplace `dispose-worker.sh` at `b4650fd`.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use pernix_model::text::parse_dispatch_id;
use serde_json::Value;

use crate::spawn;

/// Kill bound of every dispose call.
pub const ORCA_CALL_KILL: Duration = Duration::from_secs(30);

/// A settled dispatch has stopped for good; any other status (incl. one a later Orca adds) is live.
/// `succeeded` / `abandoned` are the concise view's worker states.
pub fn settled(status: &str) -> bool {
    matches!(
        status,
        "completed" | "failed" | "circuit_broken" | "succeeded" | "abandoned"
    )
}

/// `worker-show` fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Show {
    /// `.result.dispatch.status // .result.state // "unknown"`.
    pub status: Box<str>,
    pub handle: Option<Box<str>>,
    /// `<repo>::<path>`.
    pub worktree: Option<Box<str>>,
    /// First `kind: worktree` effect's action (`created_*`, `reused`).
    pub action: Option<Box<str>>,
    pub run: Option<Box<str>>,
    /// Orca keeps it open (`retainedReason: user_requested`; only `--full` has it): started with
    /// `--keep-open` or in a new worktree.
    pub kept: bool,
    /// The dispatch that owns the terminal: a revision takes it over from the one before.
    pub owner: Option<Box<str>>,
}

/// One `worker-list` row, normalised to the full shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub dispatch: Box<str>,
    pub status: Box<str>,
    pub handle: Option<Box<str>>,
}

/// `worker-release` receipt: state and archive (`source:status`, a string, or `none`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub state: Box<str>,
    pub archive: Box<str>,
}

/// `terminal list`: handles live now (`connected || writable`; neither field = listed is live).
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub handles: HashSet<Box<str>>,
    /// Pane key (`tabId:leafId`, or `recordedPaneKey`) and handle of each live row.
    pub panes: Vec<(Box<str>, Box<str>)>,
    pub truncated: bool,
}

fn call(exe: &Path, args: &[&str]) -> Option<Value> {
    call_in(exe, args, ORCA_CALL_KILL)
}

fn call_in(exe: &Path, args: &[&str], kill: Duration) -> Option<Value> {
    let a: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    let out = spawn::run_inherit(exe, &a, kill).ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

/// The full record (`--json --full`); an Orca without `--full` rejects it, so retry concise.
fn full(exe: &Path, args: &[&str]) -> Option<Value> {
    let with = |tail: &[&'static str]| {
        let mut a = args.to_vec();
        a.extend_from_slice(tail);
        call(exe, &a)
    };
    with(&["--json", "--full"]).or_else(|| with(&["--json"]))
}

/// A non-empty string at `ptr`.
fn s(v: &Value, ptr: &str) -> Option<Box<str>> {
    v.pointer(ptr)
        .and_then(Value::as_str)
        .filter(|x| !x.is_empty())
        .map(Into::into)
}

pub fn worker_show(exe: &Path, dispatch: &str) -> Option<Show> {
    full(
        exe,
        &["orchestration", "worker-show", "--dispatch", dispatch],
    )
    .map(|v| parse_show(&v))
}

pub fn parse_show(v: &Value) -> Show {
    let handle = [
        "/result/worker/agentTerminalHandle",
        "/result/terminalResource/terminalHandle",
        "/result/dispatch/assigneeHandle",
        "/result/terminal",
    ]
    .iter()
    .find_map(|p| s(v, p));
    let action = v
        .pointer("/result/worker/effects")
        .and_then(Value::as_array)
        .and_then(|es| es.iter().find(|e| e["kind"] == "worktree"))
        .and_then(|e| s(e, "/action"));
    Show {
        status: s(v, "/result/dispatch/status")
            .or_else(|| s(v, "/result/state"))
            .unwrap_or_else(|| "unknown".into()),
        handle,
        worktree: s(v, "/result/worker/worktreeId"),
        action,
        run: s(v, "/result/dispatch/runId"),
        kept: s(v, "/result/terminalResource/retainedReason").as_deref() == Some("user_requested"),
        owner: s(v, "/result/terminalResource/ownerDispatchId"),
    }
}

/// Every page: `worker-list` caps at 100 rows and pages oldest-first, so live rows sit late.
/// `None` when any page fails: a partial list would hide live dispatches from the guards.
pub fn worker_list(exe: &Path, run: Option<&str>) -> Option<Vec<Row>> {
    let mut rows = Vec::new();
    let mut cursor: Option<Box<str>> = None;
    let mut seen = HashSet::new();
    loop {
        let mut a = vec!["orchestration", "worker-list"];
        if let Some(r) = run {
            a.extend(["--run", r]);
        }
        a.extend(["--limit", "100"]);
        if let Some(c) = &cursor {
            a.extend(["--cursor", c]);
        }
        let page = full(exe, &a)?;
        rows.extend(parse_rows(&page));
        let next = s(&page, "/result/page/nextCursor").or_else(|| s(&page, "/result/nextCursor"));
        let more = page.pointer("/result/page/hasMore") == Some(&Value::Bool(true))
            || page
                .pointer("/result/nextCursor")
                .is_some_and(|c| !c.is_null());
        // A cursor seen before would page forever.
        match next {
            Some(c) if more && seen.insert(c.clone()) => cursor = Some(c),
            _ => break,
        }
    }
    Some(rows)
}

pub fn parse_rows(page: &Value) -> Vec<Row> {
    let Some(ws) = page.pointer("/result/workers").and_then(Value::as_array) else {
        return Vec::new();
    };
    ws.iter()
        .filter_map(|w| {
            // Orca's id is printed and joined into archive paths: drop rows whose id is malformed.
            let dispatch = s(w, "/dispatchId").filter(|d| parse_dispatch_id(d).is_ok())?;
            Some(Row {
                dispatch,
                status: s(w, "/dispatchStatus")
                    .or_else(|| s(w, "/state"))
                    .unwrap_or_else(|| "unknown".into()),
                handle: s(w, "/agentTerminalHandle").or_else(|| s(w, "/terminal")),
            })
        })
        .collect()
}

/// Archives worker output before any close. `None`: the call failed (`cli_error`, no archive).
pub fn worker_release(exe: &Path, dispatch: &str) -> Option<Release> {
    let v = full(
        exe,
        &["orchestration", "worker-release", "--dispatch", dispatch],
    )?;
    Some(parse_release(&v))
}

pub fn parse_release(v: &Value) -> Release {
    let a = v.pointer("/result/archive");
    let archive = match a {
        Some(Value::String(x)) => x.as_str().into(),
        Some(a) if a.get("source").is_some_and(|x| !x.is_null()) => format!(
            "{}:{}",
            a["source"].as_str().unwrap_or_default(),
            a["status"].as_str().unwrap_or("unknown")
        )
        .into(),
        _ => "none".into(),
    };
    Release {
        state: s(v, "/result/state").unwrap_or_else(|| "cli_error".into()),
        archive,
    }
}

/// Ground truth for liveness. A failed call reads as no live terminal.
pub fn terminal_list(exe: &Path) -> Live {
    terminal_read(exe).unwrap_or_default()
}

/// `terminal list`, None when the call failed.
pub fn terminal_read(exe: &Path) -> Option<Live> {
    call(exe, &["terminal", "list", "--limit", "500", "--json"])
        .filter(|v| v["ok"] != false)
        .map(|v| parse_live(&v))
}

pub fn parse_live(v: &Value) -> Live {
    let mut live = Live {
        truncated: v.pointer("/result/truncated") == Some(&Value::Bool(true)),
        ..Live::default()
    };
    let rows = v
        .pointer("/result/terminals")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| {
            let (c, w) = (&t["connected"], &t["writable"]);
            if c.is_boolean() || w.is_boolean() {
                *c == true || *w == true
            } else {
                true
            }
        });
    for t in rows {
        let Some(h) = s(t, "/handle") else { continue };
        if let (Some(tab), Some(leaf)) = (s(t, "/tabId"), s(t, "/leafId")) {
            live.panes.push((format!("{tab}:{leaf}").into(), h.clone()));
        }
        if let Some(p) = s(t, "/recordedPaneKey") {
            live.panes.push((p, h.clone()));
        }
        live.handles.insert(h);
    }
    live
}

/// Force close; the result is advisory (liveness is re-read from `terminal list`).
pub fn terminal_close(exe: &Path, handle: &str, kill: Duration) -> bool {
    call_in(
        exe,
        &["terminal", "close", "--terminal", handle, "--json"],
        kill,
    )
    .is_some()
}

/// `orca worktree rm --worktree id:<wt> [--force]`; the caller checks the path afterwards.
pub fn worktree_rm(exe: &Path, worktree: &str, force: bool, kill: Duration) -> bool {
    let id = format!("id:{worktree}");
    let mut a = vec!["worktree", "rm", "--worktree", &id];
    if force {
        a.push("--force");
    }
    a.push("--json");
    call_in(exe, &a, kill).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn show_ladders() {
        let full = json!({"result": {"dispatch": {"status": "completed", "runId": "run_1"},
            "worker": {"agentTerminalHandle": "t1", "worktreeId": "r::/p",
                "effects": [{"kind": "terminal", "action": "x"}, {"kind": "worktree", "action": "created_child"}]}}});
        assert_eq!(
            parse_show(&full),
            Show {
                status: "completed".into(),
                handle: Some("t1".into()),
                worktree: Some("r::/p".into()),
                action: Some("created_child".into()),
                run: Some("run_1".into()),
                kept: false,
                owner: None,
            }
        );
        let concise = json!({"result": {"state": "succeeded", "terminal": "t2"}});
        let s = parse_show(&concise);
        assert_eq!((&*s.status, s.handle.as_deref()), ("succeeded", Some("t2")));
        let res = json!({"result": {"terminalResource": {"terminalHandle": "t3"}, "dispatch": {"assigneeHandle": "t4"}}});
        assert_eq!(parse_show(&res).handle.as_deref(), Some("t3"));
        assert_eq!(&*parse_show(&json!({})).status, "unknown");
    }

    #[test]
    fn rows_normalised() {
        let p = json!({"result": {"workers": [
            {"dispatchId": "ctx_00000000000a", "dispatchStatus": "dispatched", "agentTerminalHandle": "t1"},
            {"dispatchId": "ctx_00000000000b", "state": "succeeded", "terminal": "t2"},
            {"dispatchId": "ctx_00000000000c"},
            {"dispatchId": "../x", "state": "succeeded"},
            {"dispatchId": "/abs", "state": "succeeded"},
            {"state": "x"}]}});
        let r = parse_rows(&p);
        assert_eq!(r.len(), 3);
        assert_eq!(
            (&*r[1].status, r[1].handle.as_deref()),
            ("succeeded", Some("t2"))
        );
        assert_eq!((&*r[2].status, r[2].handle.as_deref()), ("unknown", None));
    }

    #[test]
    fn release_archive_shapes() {
        let a = |v: Value| parse_release(&json!({"result": v})).archive;
        assert_eq!(&*a(json!({"archive": "s3:done"})), "s3:done");
        assert_eq!(
            &*a(json!({"archive": {"source": "tr", "status": "ok"}})),
            "tr:ok"
        );
        assert_eq!(&*a(json!({"archive": {"source": "tr"}})), "tr:unknown");
        assert_eq!(&*a(json!({"archive": {"source": null}})), "none");
        assert_eq!(&*a(json!({})), "none");
        assert_eq!(&*parse_release(&json!({})).state, "cli_error");
    }

    #[test]
    fn live_is_connected_or_writable() {
        let v = json!({"result": {"truncated": true, "terminals": [
            {"handle": "a", "connected": true}, {"handle": "b", "connected": false, "writable": false},
            {"handle": "c", "writable": true}, {"handle": "d"}]}});
        let l = parse_live(&v);
        let mut h: Vec<&str> = l.handles.iter().map(|x| &**x).collect();
        h.sort_unstable();
        assert_eq!(h, ["a", "c", "d"]);
        assert!(l.truncated);
    }

    #[test]
    fn settled_set() {
        for s in [
            "completed",
            "failed",
            "circuit_broken",
            "succeeded",
            "abandoned",
        ] {
            assert!(settled(s), "{s}");
        }
        for s in ["dispatched", "unknown", ""] {
            assert!(!settled(s), "{s}");
        }
    }
}
