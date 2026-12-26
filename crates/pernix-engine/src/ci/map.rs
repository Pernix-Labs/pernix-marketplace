//! Pure mapping: GraphQL body, response parse, D4 states, shape, aggregate, DS7 decide. No IO, no clock.

use pernix_model::text::check_title;
use pernix_model::{Check, CheckState, Ci, CommandKind, GitSha, ItemId, Millis, PrState, RedCause};
use pernix_rules::{MAX_CHECKS, check_url};
use pernix_store::parse_utc_seconds;
use serde_json::{Map, Value, json};

use super::port::Fail;

/// One item in a round: only owner, repo, PR number and commit oid reach GitHub (R2.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub id: ItemId,
    pub owner: Box<str>,
    pub repo: Box<str>,
    pub number: u32,
    pub head: GitSha,
    /// Set: find the open PR of this head branch instead of reading PR `number` (E8).
    pub branch: Option<Box<str>>,
    /// Also read the repo's workflow files: asked once per repo, only for a PR with zero checks.
    pub probe: bool,
}

/// E8: the open PRs whose head is the item's branch; only owner, repo and branch reach GitHub.
/// A fork can reuse the branch name, so the repository and head commit are checked on the reply.
const FIND: &str = "i#:repository(owner:$o#,name:$r#){pullRequests(headRefName:$b#,states:[OPEN],first:20){nodes{number isCrossRepository headRefOid}}}";

// `#` = ask index. `isRequired` always fetched so Q2(b) is a filter change only.
const ALIAS: &str = "i#:repository(owner:$o#,name:$r#){pullRequest(number:$n#){state headRefOid mergeable mergeCommit{oid}}object(oid:$s#){...on Commit{statusCheckRollup{contexts(first:100){nodes{__typename ...on CheckRun{name status conclusion detailsUrl startedAt completedAt isRequired(pullRequestNumber:$n#) checkSuite{workflowRun{url}}}...on StatusContext{context state targetUrl createdAt isRequired(pullRequestNumber:$n#)}}}}}}@}";

/// The default branch's workflow files, read into `PrObs::pr_workflow` (it_80e0f27af1).
const WF: &str = " wf:object(expression:\"HEAD:.github/workflows\"){...on Tree{entries{name object{...on Blob{text}}}}}";

/// One GraphQL request for every ask (R2.4): `{query, variables}`, ask data in variables only.
pub fn query(asks: &[Ask]) -> Vec<u8> {
    let mut params = Vec::with_capacity(asks.len());
    let mut fields = Vec::with_capacity(asks.len());
    let mut vars = Map::new();
    for (i, a) in asks.iter().enumerate() {
        vars.insert(format!("o{i}"), json!(a.owner));
        vars.insert(format!("r{i}"), json!(a.repo));
        if let Some(b) = &a.branch {
            params.push(format!("$o{i}:String!,$r{i}:String!,$b{i}:String!"));
            fields.push(FIND.replace('#', &i.to_string()));
            vars.insert(format!("b{i}"), json!(b));
            continue;
        }
        params.push(format!(
            "$o{i}:String!,$r{i}:String!,$n{i}:Int!,$s{i}:GitObjectID!"
        ));
        let wf = if a.probe { WF } else { "" };
        fields.push(ALIAS.replace('#', &i.to_string()).replace('@', wf));
        vars.insert(format!("n{i}"), json!(a.number));
        vars.insert(format!("s{i}"), json!(a.head.to_string()));
    }
    let q = format!(
        "query({}){{rateLimit{{limit remaining resetAt}} {}}}",
        params.join(","),
        fields.join(" ")
    );
    serde_json::to_vec(&json!({ "query": q, "variables": vars })).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrGh {
    Open,
    Closed,
    Merged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawCheck {
    pub name: Box<str>,
    pub state: CheckState,
    pub url: Option<Box<str>>,
    /// Workflow run URL (check runs only).
    pub run: Option<Box<str>>,
    /// Completed, else started; `None` only for a check that has not started.
    pub at: Option<Millis>,
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrObs {
    pub state: PrGh,
    pub head: GitSha,
    /// `mergeCommit.oid`; `None` when GitHub reports none (open or closed PR).
    pub merge: Option<GitSha>,
    /// `mergeable`: `CONFLICTING` -> true, `MERGEABLE` -> false, `UNKNOWN` or absent -> `None`.
    pub conflict: Option<bool>,
    pub checks: Vec<RawCheck>,
    /// Read only on a probe: some workflow file runs on pull requests.
    pub pr_workflow: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Obs {
    Pr(PrObs),
    /// A branch lookup (E8): number and head of each open PR from this repository's branch.
    Found(Vec<(u32, GitSha)>),
    /// Alias null or `NOT_FOUND`: no access or no such PR.
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    pub limit: u64,
    pub remaining: u64,
    pub reset_at: Option<Millis>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    /// One per ask, in ask order.
    pub obs: Vec<Obs>,
    pub rate: Option<Rate>,
}

fn str_at<'v>(v: &'v Value, key: &str) -> Option<&'v str> {
    v.get(key).and_then(Value::as_str)
}

fn error_is(e: &Value, kind: &str) -> bool {
    str_at(e, "type") == Some(kind)
}

/// Unknown fields ignored; wrong shape -> `BadOutput` (R2.6).
pub fn parse(body: &[u8], n: usize) -> Result<Parsed, Fail> {
    let bad = Fail::BadOutput;
    let v: Value = serde_json::from_slice(body).map_err(|_| bad)?;
    let rate = v.pointer("/data/rateLimit").and_then(|r| {
        Some(Rate {
            limit: r.get("limit")?.as_u64()?,
            remaining: r.get("remaining")?.as_u64()?,
            reset_at: str_at(r, "resetAt").and_then(parse_utc_seconds),
        })
    });
    let errors = v
        .get("errors")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    if errors.iter().any(|e| error_is(e, "RATE_LIMITED")) {
        return Err(Fail::RateLimited {
            until: rate.and_then(|r| r.reset_at),
        });
    }
    let data = v.get("data").and_then(Value::as_object).ok_or(bad)?;
    let obs = (0..n)
        .map(|i| {
            let key = format!("i{i}");
            let not_found = errors.iter().any(|e| {
                error_is(e, "NOT_FOUND")
                    && e.pointer("/path/0").and_then(Value::as_str) == Some(&key)
            });
            match data.get(&key) {
                _ if not_found => Ok(Obs::Missing),
                None => Err(bad),
                Some(Value::Null) => Ok(Obs::Missing),
                Some(repo) => {
                    // A failed workflow read is also null: unknown, never "no CI" (it_80e0f27af1).
                    let wf_failed = errors.iter().any(|e| {
                        e.pointer("/path/0").and_then(Value::as_str) == Some(&key)
                            && e.pointer("/path/1").and_then(Value::as_str) == Some("wf")
                    });
                    pr_obs(repo, wf_failed)
                }
            }
        })
        .collect::<Result<_, _>>()?;
    Ok(Parsed { obs, rate })
}

fn pr_obs(repo: &Value, wf_failed: bool) -> Result<Obs, Fail> {
    let bad = Fail::BadOutput;
    if let Some(found) = repo.get("pullRequests") {
        let nodes = found.get("nodes").and_then(Value::as_array).ok_or(bad)?;
        let mut prs = Vec::with_capacity(nodes.len());
        for n in nodes {
            let number = n.get("number").and_then(Value::as_u64);
            let number = number.and_then(|n| u32::try_from(n).ok()).ok_or(bad)?;
            let head = str_at(n, "headRefOid").and_then(|s| GitSha::parse(s).ok());
            match n.get("isCrossRepository").and_then(Value::as_bool) {
                Some(false) => prs.push((number, head.ok_or(bad)?)),
                Some(true) => {}
                None => return Err(bad),
            }
        }
        return Ok(Obs::Found(prs));
    }
    let pr = match repo.get("pullRequest") {
        Some(Value::Null) => return Ok(Obs::Missing),
        Some(pr) => pr,
        None => return Err(bad),
    };
    let state = match str_at(pr, "state") {
        Some("OPEN") => PrGh::Open,
        Some("CLOSED") => PrGh::Closed,
        Some("MERGED") => PrGh::Merged,
        _ => return Err(bad),
    };
    let head = str_at(pr, "headRefOid")
        .and_then(|s| GitSha::parse(s).ok())
        .ok_or(bad)?;
    let merge = match pr.pointer("/mergeCommit/oid") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_str().and_then(|s| GitSha::parse(s).ok()).ok_or(bad)?),
    };
    let conflict = match str_at(pr, "mergeable") {
        Some("CONFLICTING") => Some(true),
        Some("MERGEABLE") => Some(false),
        _ => None,
    };
    let checks = match repo.pointer("/object/statusCheckRollup/contexts/nodes") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(nodes)) => nodes
            .iter()
            .filter_map(|n| raw_check(n).transpose())
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(bad),
    };
    // No `.github/workflows` tree: `wf` is null.
    let pr_workflow = repo.get("wf").filter(|_| !wf_failed).map(|wf| {
        wf.get("entries")
            .and_then(Value::as_array)
            .is_some_and(|es| {
                es.iter().any(|e| {
                    let name = str_at(e, "name").unwrap_or_default();
                    let text = e.pointer("/object/text").and_then(Value::as_str);
                    (name.ends_with(".yml") || name.ends_with(".yaml"))
                        && text.is_some_and(|t| t.contains("pull_request"))
                })
            })
    });
    Ok(Obs::Pr(PrObs {
        state,
        head,
        merge,
        conflict,
        checks,
        pr_workflow,
    }))
}

/// A PR GitHub reports `CLOSED` sets `closed_at`; an open PR clears it (it_a420aa4cb8).
pub fn closed_change(pr: &PrState, obs: &Obs) -> Option<CommandKind> {
    match obs {
        Obs::Pr(o) if o.state == PrGh::Closed && pr.closed_at.is_none() => {
            Some(CommandKind::RecordClosed { closed: true })
        }
        Obs::Pr(o) if o.state == PrGh::Open && pr.closed_at.is_some() => {
            Some(CommandKind::RecordClosed { closed: false })
        }
        _ => None,
    }
}

/// R2-4: an open PR whose GitHub `mergeable` differs from the stored `conflict` is recorded.
/// GitHub runs no `pull_request` CI on a conflicting PR, so CI alone would stay pending.
pub fn conflict_change(pr: &PrState, obs: &Obs) -> Option<CommandKind> {
    match obs {
        Obs::Pr(o) if o.state == PrGh::Open && o.conflict.is_some_and(|c| c != pr.conflict) => {
            Some(CommandKind::RecordConflict {
                conflict: !pr.conflict,
            })
        }
        _ => None,
    }
}

/// Absent or null -> `None`; a string that is not GitHub UTC seconds -> `BadOutput`.
fn time(v: &Value, key: &str) -> Result<Option<Millis>, Fail> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => parse_utc_seconds(s).map(Some).ok_or(Fail::BadOutput),
        Some(_) => Err(Fail::BadOutput),
    }
}

/// `Ok(None)`: a node type that is neither a check run nor a commit status.
fn raw_check(n: &Value) -> Result<Option<RawCheck>, Fail> {
    let bad = Fail::BadOutput;
    let opt = |key: &str| str_at(n, key).map(Box::from);
    let (name, raw, url, run, at) = match str_at(n, "__typename") {
        Some("CheckRun") => {
            let raw = Raw::Run {
                status: str_at(n, "status").ok_or(bad)?,
                conclusion: str_at(n, "conclusion"),
            };
            let run = n
                .pointer("/checkSuite/workflowRun/url")
                .and_then(Value::as_str)
                .map(Box::from);
            let at = time(n, "completedAt")?.or(time(n, "startedAt")?);
            ("name", raw, opt("detailsUrl"), run, at)
        }
        Some("StatusContext") => {
            let raw = Raw::Status(str_at(n, "state").ok_or(bad)?);
            (
                "context",
                raw,
                opt("targetUrl"),
                None,
                time(n, "createdAt")?,
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(RawCheck {
        name: str_at(n, name).ok_or(bad)?.into(),
        state: state_of(raw).ok_or(bad)?,
        url,
        run,
        at,
        required: n
            .get("isRequired")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }))
}

/// A GitHub check as reported: check run status + conclusion, or commit status state.
#[derive(Clone, Copy, Debug)]
pub enum Raw<'a> {
    Run {
        status: &'a str,
        conclusion: Option<&'a str>,
    },
    Status(&'a str),
}

/// D4 table. `None` = a value GitHub did not document (round `BadOutput`).
pub fn state_of(raw: Raw<'_>) -> Option<CheckState> {
    let is = |s: &str, set: &[&str]| set.iter().any(|x| x.eq_ignore_ascii_case(s));
    let running = ["QUEUED", "IN_PROGRESS", "WAITING", "PENDING", "REQUESTED"];
    let pass = ["SUCCESS", "NEUTRAL", "SKIPPED"];
    let fail = [
        "FAILURE",
        "TIMED_OUT",
        "CANCELLED",
        "ACTION_REQUIRED",
        "STARTUP_FAILURE",
        "STALE",
    ];
    match raw {
        Raw::Run { status, .. } if !status.eq_ignore_ascii_case("COMPLETED") => {
            is(status, &running).then_some(CheckState::Running)
        }
        Raw::Run {
            conclusion: Some(c),
            ..
        } if is(c, &pass) => Some(CheckState::Pass),
        Raw::Run {
            conclusion: Some(c),
            ..
        } if is(c, &fail) => Some(CheckState::Fail),
        Raw::Run { .. } => None,
        Raw::Status(s) if is(s, &["SUCCESS"]) => Some(CheckState::Pass),
        Raw::Status(s) if is(s, &["FAILURE", "ERROR"]) => Some(CheckState::Fail),
        Raw::Status(s) if is(s, &["PENDING", "EXPECTED"]) => Some(CheckState::Running),
        Raw::Status(_) => None,
    }
}

/// Trimmed, cut to 120 chars at a char boundary; `None` if nothing valid is left.
fn check_name(s: &str) -> Option<Box<str>> {
    let t = s.trim();
    let end = t.char_indices().nth(120).map_or(t.len(), |(i, _)| i);
    let n = t.get(..end).unwrap_or(t).trim_end();
    check_title(n).is_ok().then(|| n.into())
}

fn valid_url(u: Option<&str>) -> Option<Box<str>> {
    u.filter(|u| check_url(u).is_ok()).map(Box::from)
}

/// D4 list and run URL, valid per api-gaps R3.5 (R3.6). A check with no source time keeps the
/// `at` of the stored check of the same name (`prev`), so trigger (c) does not fire per poll;
/// `now` stands in only when there is none.
pub fn shape(
    checks: &[RawCheck],
    prev: Option<&[Check]>,
    now: Millis,
) -> (Option<Box<[Check]>>, Option<Box<str>>) {
    let mut order: Vec<&RawCheck> = checks.iter().collect();
    order.sort_by(|a, b| a.name.cmp(&b.name));
    let list: Box<[Check]> = order
        .iter()
        .filter_map(|c| {
            let name = check_name(&c.name)?;
            let at = c.at.unwrap_or_else(|| {
                prev.unwrap_or_default()
                    .iter()
                    .find(|p| p.name == name)
                    .map_or(now, |p| p.at)
            });
            Some(Check {
                name,
                state: c.state,
                url: valid_url(c.url.as_deref()),
                at,
            })
        })
        .take(MAX_CHECKS)
        .collect();
    if list.is_empty() {
        return (None, None);
    }
    let run = order
        .iter()
        .find(|c| c.state == CheckState::Fail)
        .or_else(|| order.first())
        .and_then(|c| valid_url(c.run.as_deref()));
    (Some(list), run)
}

pub struct AggCtx {
    pub now: Millis,
    /// When the recorder first saw this PR head with zero checks (Q1, A3).
    pub zero_since: Millis,
    /// The PR conflicts with its base: GitHub runs no pull request checks on it.
    pub conflict: bool,
    /// The repo has CI (`Some(true)`), has none (`Some(false)`), or is not known yet.
    pub repo_has_ci: Option<bool>,
}

/// fail > running > pass over the counted checks; none counted -> `zero_checks`. The held decision point (Q1, Q2).
pub fn aggregate(checks: &[RawCheck], cx: &AggCtx) -> Ci {
    let mut any = false;
    let mut running = false;
    for c in checks.iter().filter(|c| counts(c)) {
        any = true;
        match c.state {
            CheckState::Fail => return Ci::Red(RedCause::Own),
            CheckState::Running => running = true,
            CheckState::Pass => {}
        }
    }
    match (any, running) {
        (false, _) => zero_checks(cx),
        (true, true) => Ci::Pending,
        (true, false) => Ci::Green,
    }
}

/// Q2 (a): every check counts; `required` is unused (A3).
fn counts(_c: &RawCheck) -> bool {
    true
}

/// Q1 (b) as narrowed by it_80e0f27af1: only a repo known to have no CI, with no conflict, turns
/// green 10 min after the first zero-check poll; otherwise pending (A3).
fn zero_checks(cx: &AggCtx) -> Ci {
    if !cx.conflict
        && cx.repo_has_ci == Some(false)
        && cx.now.0.saturating_sub(cx.zero_since.0) >= ZERO_WAIT
    {
        Ci::Green
    } else {
        Ci::Pending
    }
}

pub const ZERO_WAIT: i64 = 10 * 60 * 1_000;

/// `running` = any observed check running (DS1, not stored). `mismatch` = PR head != item head (D5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    NoAccess,
    Stop,
    /// PR merged and not yet recorded: record `RecordMerged { sha }` once, then stop polling.
    Merged {
        number: u32,
        sha: GitSha,
    },
    Same {
        running: bool,
        mismatch: bool,
    },
    Record {
        kind: CommandKind,
        running: bool,
        mismatch: bool,
    },
}

/// R1.5, D5, DS7 (A1). `pr` is the stored state the triggers compare against.
pub fn decide(pr: &PrState, item_head: GitSha, obs: &Obs, cx: &AggCtx) -> Decision {
    let Obs::Pr(o) = obs else {
        return Decision::NoAccess;
    };
    match o.state {
        PrGh::Open => {}
        // No merge commit reported: the PR head is the merged sha.
        PrGh::Merged if pr.merged.is_none() => {
            return Decision::Merged {
                number: pr.number,
                sha: o.merge.unwrap_or(o.head),
            };
        }
        PrGh::Merged | PrGh::Closed => return Decision::Stop,
    }
    let running = o.checks.iter().any(|c| c.state == CheckState::Running);
    let mismatch = o.head != item_head;
    let (ci, checks, run_url, record) = if mismatch {
        let differs = pr.ci != Ci::Pending || pr.checks.is_some() || pr.run_url.is_some();
        (Ci::Pending, None, None, differs)
    } else {
        let ci = aggregate(&o.checks, cx);
        let (checks, run_url) = shape(&o.checks, pr.checks.as_deref(), cx.now);
        let failed = |list: Option<&[Check]>, name: &str| {
            list.unwrap_or_default()
                .iter()
                .any(|c| c.state == CheckState::Fail && *c.name == *name)
        };
        let a = ci != pr.ci;
        let b = checks
            .as_deref()
            .unwrap_or_default()
            .iter()
            .any(|c| c.state == CheckState::Fail && !failed(pr.checks.as_deref(), &c.name));
        let c = !running && (checks != pr.checks || run_url != pr.run_url);
        (ci, checks, run_url, a || b || c)
    };
    if !record {
        return Decision::Same { running, mismatch };
    }
    Decision::Record {
        kind: CommandKind::RecordCi {
            head: item_head,
            ci,
            checks,
            run_url,
        },
        running,
        mismatch,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use pernix_model::PrVerdict;

    pub(crate) fn sha(c: char) -> GitSha {
        GitSha::parse(&c.to_string().repeat(40)).unwrap()
    }

    pub(crate) fn pr(ci: Ci) -> PrState {
        PrState {
            number: 7,
            head: sha('a'),
            ci,
            ci_at: Millis(0),
            conflict: false,
            verdict: PrVerdict::Pending,
            verdict_at: None,
            permission: None,
            merged: None,
            closed_at: None,
            cleanup_done: false,
            checks: None,
            run_url: None,
            verdict_head: None,
            merge_request: None,
            merge_refused: None,
        }
    }

    fn raw(name: &str, state: CheckState) -> RawCheck {
        RawCheck {
            name: name.into(),
            state,
            url: Some(format!("https://github.com/o/r/runs/{name}").into()),
            run: Some(format!("https://github.com/o/r/actions/runs/{name}").into()),
            at: Some(Millis(1_000)),
            required: true,
        }
    }

    fn open(head: char, checks: Vec<RawCheck>) -> Obs {
        Obs::Pr(PrObs {
            state: PrGh::Open,
            head: sha(head),
            merge: None,
            conflict: None,
            checks,
            pr_workflow: None,
        })
    }

    const CX: AggCtx = AggCtx {
        now: Millis(5_000),
        zero_since: Millis(0),
        conflict: false,
        repo_has_ci: Some(false),
    };

    /// Stored state after recording `obs` (what `record-ci` would leave).
    fn stored(obs: &Obs) -> PrState {
        let Obs::Pr(o) = obs else { panic!() };
        let (checks, run_url) = shape(&o.checks, None, CX.now);
        PrState {
            ci: aggregate(&o.checks, &CX),
            checks,
            run_url,
            ..pr(Ci::Pending)
        }
    }

    fn fixture(name: &str) -> &'static [u8] {
        match name {
            "open" => include_bytes!("../../tests/fixtures/gh/open.json"),
            "closed" => include_bytes!("../../tests/fixtures/gh/closed.json"),
            "merged" => include_bytes!("../../tests/fixtures/gh/merged.json"),
            "not_found" => include_bytes!("../../tests/fixtures/gh/not_found.json"),
            "rate_limited" => include_bytes!("../../tests/fixtures/gh/rate_limited.json"),
            "garbage" => include_bytes!("../../tests/fixtures/gh/garbage.json"),
            "billing" => include_bytes!("../../tests/fixtures/gh/billing.json"),
            _ => unreachable!(),
        }
    }

    fn ask(i: u8, owner: &str, number: u32) -> Ask {
        Ask {
            branch: None,
            id: ItemId::from_raw([i, 0, 0, 0, 1]),
            owner: owner.into(),
            repo: "r".into(),
            number,
            head: sha('a'),
            probe: false,
        }
    }

    #[test]
    fn query_golden_body_one_request_many_items() {
        let probe = Ask {
            probe: true,
            ..ask(2, "o2", 9)
        };
        let body = query(&[ask(1, "o", 7), probe]);
        let one = ALIAS.replace('#', "0").replace('@', "");
        let two = ALIAS.replace('#', "1").replace('@', WF);
        let q = format!(
            "query($o0:String!,$r0:String!,$n0:Int!,$s0:GitObjectID!,$o1:String!,$r1:String!,$n1:Int!,$s1:GitObjectID!){{rateLimit{{limit remaining resetAt}} {one} {two}}}"
        );
        let a = "a".repeat(40);
        let want = format!(
            r#"{{"query":{},"variables":{{"n0":7,"n1":9,"o0":"o","o1":"o2","r0":"r","r1":"r","s0":"{a}","s1":"{a}"}}}}"#,
            serde_json::to_string(&q).unwrap()
        );
        assert_eq!(String::from_utf8(body).unwrap(), want);
        assert!(one.starts_with("i0:repository(owner:$o0,name:$r0){pullRequest(number:$n0)"));
        assert!(one.contains("isRequired(pullRequestNumber:$n0)"));
        for f in [&one, &two] {
            let open = f.matches('{').count() + f.matches('(').count();
            let close = f.matches('}').count() + f.matches(')').count();
            assert_eq!(open, close, "balanced selection");
        }
        assert!(
            two.ends_with(&format!("{WF}}}")),
            "wf inside the repository"
        );
    }

    #[test]
    fn query_carries_only_owner_repo_number_oid() {
        let asks = [ask(1, "o", 7), ask(2, "o2", 9)];
        let v: Value = serde_json::from_slice(&query(&asks)).unwrap();
        let obj = v.as_object().unwrap();
        assert_eq!(obj.len(), 2, "query and variables only");
        let other: Value =
            serde_json::from_slice(&query(&[ask(3, "x", 1), ask(4, "y", 2)])).unwrap();
        assert_eq!(v["query"], other["query"], "query text holds no ask data");
        let vars = v["variables"].as_object().unwrap();
        assert_eq!(vars.len(), 8);
        for (i, a) in asks.iter().enumerate() {
            assert_eq!(vars[&format!("o{i}")], json!(a.owner));
            assert_eq!(vars[&format!("r{i}")], json!(a.repo));
            assert_eq!(vars[&format!("n{i}")], json!(a.number));
            assert_eq!(vars[&format!("s{i}")], json!(a.head.to_string()));
        }
    }

    #[test]
    fn parse_fixtures() {
        let p = parse(fixture("open"), 1).unwrap();
        let rate = p.rate.unwrap();
        assert_eq!((rate.limit, rate.remaining), (5000, 4990));
        assert!(rate.reset_at.is_some());
        let Obs::Pr(o) = &p.obs[0] else { panic!() };
        assert_eq!((o.state, o.head), (PrGh::Open, sha('a')));
        let states: Vec<_> = o.checks.iter().map(|c| (&*c.name, c.state)).collect();
        assert_eq!(
            states,
            [
                ("build", CheckState::Pass),
                ("test", CheckState::Running),
                ("ci/lint", CheckState::Pass)
            ]
        );
        assert!(o.checks.iter().all(|c| c.required));
        assert_eq!(
            o.checks[0].run.as_deref(),
            Some("https://github.com/o/r/actions/runs/1")
        );
        assert_eq!(o.checks[2].run, None);
        assert!(o.checks.iter().all(|c| c.at.is_some()));

        for (f, s, m) in [
            ("closed", PrGh::Closed, None),
            ("merged", PrGh::Merged, Some(sha('c'))),
        ] {
            let Obs::Pr(o) = &parse(fixture(f), 1).unwrap().obs[0] else {
                panic!()
            };
            assert_eq!((o.state, o.merge), (s, m));
        }
        let bad = br#"{"data":{"i0":{"pullRequest":{"state":"MERGED","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","mergeCommit":{"oid":"x"}}}}}"#;
        assert_eq!(parse(bad, 1), Err(Fail::BadOutput), "malformed merge oid");
        assert_eq!(parse(fixture("not_found"), 1).unwrap().obs, [Obs::Missing]);
        let null = br#"{"data":{"i0":null},"errors":[{"type":"NOT_FOUND","path":["i0"]}]}"#;
        assert_eq!(parse(null, 1).unwrap().obs, [Obs::Missing]);
        assert_eq!(
            parse(fixture("rate_limited"), 1),
            Err(Fail::RateLimited { until: None })
        );

        // Billing: GitHub refuses every job -> red, own cause.
        let Obs::Pr(o) = &parse(fixture("billing"), 1).unwrap().obs[0] else {
            panic!()
        };
        assert!(o.checks.iter().all(|c| c.state == CheckState::Fail));
        assert_eq!(aggregate(&o.checks, &CX), Ci::Red(RedCause::Own));
    }

    /// CTR-2 of review round 1 (it_80e0f27af1): a `wf` that failed is null with an error on its
    /// path. That is unknown, not a repo without CI.
    #[test]
    fn parse_failed_workflow_read_is_unknown() {
        let pr = r#"{"state":"OPEN","headRefOid":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","mergeable":"MERGEABLE"}"#;
        let failed = format!(
            r#"{{"data":{{"i0":{{"pullRequest":{pr},"object":null,"wf":null}}}},"errors":[{{"type":"INTERNAL","path":["i0","wf"]}}]}}"#
        );
        let Obs::Pr(o) = &parse(failed.as_bytes(), 1).unwrap().obs[0] else {
            panic!()
        };
        assert_eq!(o.pr_workflow, None);
    }

    #[test]
    fn parse_bad_output() {
        let bad = Err(Fail::BadOutput);
        assert_eq!(parse(fixture("garbage"), 1), bad);
        assert_eq!(parse(b"<html>502</html>", 1), bad);
        assert_eq!(parse(b"", 1), bad);
        assert_eq!(parse(br#"{"data":{}}"#, 1), bad, "alias missing");
        assert_eq!(
            parse(
                br#"{"data":{"i0":{"pullRequest":{"state":"OPEN","headRefOid":"xyz"}}}}"#,
                1
            ),
            bad
        );
        assert_eq!(
            parse(
                br#"{"data":{"i0":{"pullRequest":{"state":"DRAFTY","headRefOid":"xyz"}}}}"#,
                1
            ),
            bad
        );
        let a = "a".repeat(40);
        let node = |n: &str| {
            format!(
                r#"{{"data":{{"i0":{{"pullRequest":{{"state":"OPEN","headRefOid":"{a}"}},"object":{{"statusCheckRollup":{{"contexts":{{"nodes":[{n}]}}}}}}}}}}}}"#
            )
        };
        let ok = node(r#"{"__typename":"CheckRun","name":"b","status":"QUEUED"}"#);
        assert!(parse(ok.as_bytes(), 1).is_ok());
        for n in [
            r#"{"__typename":"CheckRun","name":"b","status":"COMPLETED","conclusion":"WHATEVER"}"#,
            r#"{"__typename":"CheckRun","status":"QUEUED"}"#,
            r#"{"__typename":"CheckRun","name":"b","status":"QUEUED","startedAt":"yesterday"}"#,
            r#"{"__typename":"StatusContext","context":"c","state":"MAYBE"}"#,
        ] {
            assert_eq!(parse(node(n).as_bytes(), 1), bad, "{n}");
        }
        let other = node(r#"{"__typename":"Future","x":1}"#);
        let Obs::Pr(o) = &parse(other.as_bytes(), 1).unwrap().obs[0] else {
            panic!()
        };
        assert!(o.checks.is_empty(), "unknown node types skipped");
    }

    #[test]
    fn state_of_table() {
        use CheckState::{Fail as F, Pass as P, Running as R};
        let run = |status, conclusion| state_of(Raw::Run { status, conclusion });
        for s in [
            "QUEUED",
            "IN_PROGRESS",
            "WAITING",
            "PENDING",
            "REQUESTED",
            "in_progress",
        ] {
            assert_eq!(run(s, None), Some(R), "{s}");
        }
        for (c, want) in [
            ("SUCCESS", P),
            ("NEUTRAL", P),
            ("SKIPPED", P),
            ("FAILURE", F),
            ("TIMED_OUT", F),
            ("CANCELLED", F),
            ("ACTION_REQUIRED", F),
            ("STARTUP_FAILURE", F),
            ("STALE", F),
            ("success", P),
        ] {
            assert_eq!(run("COMPLETED", Some(c)), Some(want), "{c}");
        }
        assert_eq!(run("COMPLETED", None), None);
        assert_eq!(run("COMPLETED", Some("NEW_THING")), None);
        assert_eq!(run("TELEPORTING", None), None);
        for (s, want) in [
            ("SUCCESS", Some(P)),
            ("FAILURE", Some(F)),
            ("ERROR", Some(F)),
            ("PENDING", Some(R)),
            ("EXPECTED", Some(R)),
            ("MAYBE", None),
        ] {
            assert_eq!(state_of(Raw::Status(s)), want, "{s}");
        }
    }

    #[test]
    fn shape_truncates_drops_bad_urls_caps_64() {
        let long = "é".repeat(130);
        let mut c = raw(&long, CheckState::Pass);
        c.url = Some("http://insecure.example/x".into());
        c.run = Some("https://github.com/o/r/actions/runs/9 bad".into());
        c.at = None;
        let blank = raw("   ", CheckState::Pass);
        let (list, run) = shape(&[c, blank], None, Millis(42));
        let list = list.unwrap();
        assert_eq!(list.len(), 1, "blank name dropped");
        assert_eq!(list[0].name.chars().count(), 120);
        assert_eq!(list[0].url, None);
        assert_eq!(list[0].at, Millis(42));
        assert_eq!(run, None);

        let many: Vec<_> = (0..70)
            .rev()
            .map(|i| raw(&format!("job{i:02}"), CheckState::Pass))
            .collect();
        let (list, _) = shape(&many, None, Millis(0));
        let list = list.unwrap();
        assert_eq!(list.len(), MAX_CHECKS);
        assert_eq!(&*list[0].name, "job00");
        assert_eq!(&*list[63].name, "job63");

        // runUrl: first failing check's run, else the first check's.
        let (_, run) = shape(
            &[raw("b", CheckState::Fail), raw("a", CheckState::Pass)],
            None,
            Millis(0),
        );
        assert_eq!(
            run.as_deref(),
            Some("https://github.com/o/r/actions/runs/b")
        );
        let (_, run) = shape(
            &[raw("b", CheckState::Pass), raw("a", CheckState::Pass)],
            None,
            Millis(0),
        );
        assert_eq!(
            run.as_deref(),
            Some("https://github.com/o/r/actions/runs/a")
        );
        // No fall-through: the chosen check has no run URL -> none.
        let mut b = raw("b", CheckState::Fail);
        b.run = None;
        let (_, run) = shape(&[b, raw("a", CheckState::Fail)], None, Millis(0));
        assert_eq!(
            run.as_deref(),
            Some("https://github.com/o/r/actions/runs/a")
        );
        let mut a = raw("a", CheckState::Fail);
        a.run = None;
        let (_, run) = shape(&[raw("b", CheckState::Fail), a], None, Millis(0));
        assert_eq!(run, None, "first failing has no run");
        let mut a = raw("a", CheckState::Pass);
        a.run = None;
        let (_, run) = shape(&[raw("b", CheckState::Pass), a], None, Millis(0));
        assert_eq!(run, None, "first check has no run");
        assert_eq!(shape(&[], None, Millis(0)), (None, None));
    }

    /// R2-4: `mergeable` is read; a change from the stored `conflict` is recorded, `UNKNOWN` is not.
    #[test]
    fn mergeable_parsed_and_conflict_recorded_on_change() {
        let a = "a".repeat(40);
        let body = |m: &str| {
            format!(
                r#"{{"data":{{"i0":{{"pullRequest":{{"state":"OPEN","headRefOid":"{a}","mergeable":"{m}"}}}}}}}}"#
            )
        };
        let obs = |m: &str| parse(body(m).as_bytes(), 1).unwrap().obs.remove(0);
        let stored = pr(Ci::Pending);
        assert_eq!(
            conflict_change(&stored, &obs("CONFLICTING")),
            Some(CommandKind::RecordConflict { conflict: true })
        );
        assert_eq!(conflict_change(&stored, &obs("MERGEABLE")), None);
        assert_eq!(conflict_change(&stored, &obs("UNKNOWN")), None);
        let conflicting = PrState {
            conflict: true,
            ..pr(Ci::Pending)
        };
        assert_eq!(
            conflict_change(&conflicting, &obs("MERGEABLE")),
            Some(CommandKind::RecordConflict { conflict: false })
        );
        assert_eq!(conflict_change(&conflicting, &obs("UNKNOWN")), None);
        assert!(ALIAS.contains("headRefOid mergeable "));
    }

    /// it_a420aa4cb8: a PR that closes unmerged is recorded once; a reopened PR clears it.
    #[test]
    fn closed_recorded_once_and_cleared_on_open() {
        let a = "a".repeat(40);
        let body = |state: &str| {
            format!(
                r#"{{"data":{{"i0":{{"pullRequest":{{"state":"{state}","headRefOid":"{a}","mergeable":"MERGEABLE"}}}}}}}}"#
            )
        };
        let obs = |state: &str| parse(body(state).as_bytes(), 1).unwrap().obs.remove(0);
        let open = pr(Ci::Pending);
        assert_eq!(
            closed_change(&open, &obs("CLOSED")),
            Some(CommandKind::RecordClosed { closed: true })
        );
        assert_eq!(closed_change(&open, &obs("OPEN")), None);
        let closed = PrState {
            closed_at: Some(Millis(1)),
            ..pr(Ci::Pending)
        };
        assert_eq!(closed_change(&closed, &obs("CLOSED")), None);
        assert_eq!(
            closed_change(&closed, &obs("OPEN")),
            Some(CommandKind::RecordClosed { closed: false })
        );
    }

    #[test]
    fn decide_closed_stop_merged_once() {
        let obs = |state, merge| {
            Obs::Pr(PrObs {
                state,
                head: sha('a'),
                merge,
                conflict: None,
                checks: vec![raw("a", CheckState::Pass)],
                pr_workflow: None,
            })
        };
        let open = pr(Ci::Pending);
        let d = |p: &PrState, o: &Obs| decide(p, sha('a'), o, &CX);
        assert_eq!(d(&open, &obs(PrGh::Closed, None)), Decision::Stop);
        let merged = |s| Decision::Merged { number: 7, sha: s };
        assert_eq!(
            d(&open, &obs(PrGh::Merged, Some(sha('c')))),
            merged(sha('c'))
        );
        assert_eq!(
            d(&open, &obs(PrGh::Merged, None)),
            merged(sha('a')),
            "no merge commit: head"
        );
        let mut done = pr(Ci::Pending);
        done.merged = Some(sha('c'));
        assert_eq!(
            d(&done, &obs(PrGh::Merged, Some(sha('c')))),
            Decision::Stop,
            "already recorded"
        );
        assert_eq!(d(&open, &Obs::Missing), Decision::NoAccess);
    }

    #[test]
    fn decide_head_mismatch_records_pending() {
        let obs = open('b', vec![raw("a", CheckState::Pass)]);
        let green = stored(&open('a', vec![raw("a", CheckState::Pass)]));
        assert_eq!(green.ci, Ci::Green);
        let d = decide(&green, sha('a'), &obs, &CX);
        assert_eq!(
            d,
            Decision::Record {
                kind: CommandKind::RecordCi {
                    head: sha('a'),
                    ci: Ci::Pending,
                    checks: None,
                    run_url: None
                },
                running: false,
                mismatch: true
            }
        );
        assert_eq!(
            decide(&pr(Ci::Pending), sha('a'), &obs, &CX),
            Decision::Same {
                running: false,
                mismatch: true
            }
        );
    }

    #[test]
    fn terminal_check_without_times_records_once() {
        let mut c = raw("build", CheckState::Pass);
        c.at = None;
        let obs = open('a', vec![c]);
        let mut st = pr(Ci::Pending);
        let mut records = 0;
        for n in 1..=3 {
            let cx = AggCtx {
                now: Millis(n * 600_000),
                zero_since: Millis(0),
                conflict: false,
                repo_has_ci: Some(true),
            };
            if let Decision::Record {
                kind:
                    CommandKind::RecordCi {
                        ci,
                        checks,
                        run_url,
                        ..
                    },
                ..
            } = decide(&st, sha('a'), &obs, &cx)
            {
                records += 1;
                st = PrState {
                    ci,
                    checks,
                    run_url,
                    ..st
                };
            }
        }
        assert_eq!(records, 1, "no fresh `at` per poll");
    }

    #[test]
    fn decide_triggers_a_b_c() {
        let is_record = |d: Decision| matches!(d, Decision::Record { .. });
        use CheckState::{Fail as F, Pass as P, Running as R};
        let obs = |v: &[(&str, CheckState)]| open('a', v.iter().map(|(n, s)| raw(n, *s)).collect());

        // (a) alone: aggregate changes, no new fail, still running.
        let mut old = stored(&obs(&[("x", R)]));
        old.ci = Ci::Green;
        assert!(is_record(decide(&old, sha('a'), &obs(&[("x", R)]), &CX)));

        // (b) alone: red stays red, a new job fails, others still run.
        let old = stored(&obs(&[("a", F), ("b", R)]));
        let new = obs(&[("a", F), ("b", F), ("c", R)]);
        assert!(is_record(decide(&old, sha('a'), &new, &CX)));

        // (c) alone: green stays green, nothing running, list changed (re-run).
        let old = stored(&obs(&[("a", P)]));
        let mut rerun = raw("a", P);
        rerun.at = Some(Millis(2_000));
        assert!(is_record(decide(
            &old,
            sha('a'),
            &open('a', vec![rerun]),
            &CX
        )));

        // none: equal observation.
        assert_eq!(
            decide(&old, sha('a'), &obs(&[("a", P)]), &CX),
            Decision::Same {
                running: false,
                mismatch: false
            }
        );
    }

    #[test]
    fn decide_running_progress_is_same() {
        use CheckState::{Pass as P, Running as R};
        let first = open('a', vec![raw("a", R), raw("b", R)]);
        let old = stored(&first);
        assert_eq!(old.ci, Ci::Pending);
        let progress = open('a', vec![raw("a", P), raw("b", R)]);
        assert_eq!(
            decide(&old, sha('a'), &progress, &CX),
            Decision::Same {
                running: true,
                mismatch: false
            }
        );
    }

    #[test]
    fn decide_final_list_once() {
        use CheckState::{Pass as P, Running as R};
        let old = stored(&open('a', vec![raw("a", P), raw("b", R)]));
        let done = open('a', vec![raw("a", P), raw("b", P)]);
        let d = decide(&old, sha('a'), &done, &CX);
        let Decision::Record {
            kind: CommandKind::RecordCi { ci, checks, .. },
            running: false,
            ..
        } = d
        else {
            panic!("{d:?}");
        };
        assert_eq!(ci, Ci::Green);
        assert_eq!(checks.unwrap().len(), 2);
        let after = stored(&done);
        assert!(matches!(
            decide(&after, sha('a'), &done, &CX),
            Decision::Same { .. }
        ));
    }
}
