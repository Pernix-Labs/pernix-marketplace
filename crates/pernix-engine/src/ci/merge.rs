//! Merge executor (R8.4-R8.9): two GraphQL rounds on the CI lane's port. Pure bodies and parse,
//! plus `MergeJob::run`; `Core` decides when to merge and folds the outcome.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use pernix_model::{GitSha, ItemId};
use serde_json::{Value, json};

use super::port::{Fail, GitHub};

/// Bytes kept of a GitHub refusal message (design P3 "Rules").
const MESSAGE_MAX: usize = 512;

const PR_QUERY: &str = "query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){\
    pullRequest(number:$n){id state headRefOid mergeCommit{oid}}}}";

// No commitHeadline/commitBody: GitHub's default squash message, as `gh pr merge --squash` (DQ1).
const MERGE_MUTATION: &str = "mutation($id:ID!,$h:GitObjectID!){mergePullRequest(input:\
    {pullRequestId:$id,expectedHeadOid:$h,mergeMethod:SQUASH}){pullRequest{mergeCommit{oid}}}}";

/// One merge to run off the core lock (`run`), then `Core::fold_merge`.
pub struct MergeJob {
    pub id: ItemId,
    pub login: Box<str>,
    pub owner: Box<str>,
    pub repo: Box<str>,
    pub number: u32,
    pub head: GitSha,
    pub github: Arc<dyn GitHub>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Merged(GitSha),
    /// GitHub's first GraphQL error message, sanitized.
    Refused(Box<str>),
    /// The PR is not open at the recorded head.
    HeadMoved,
    /// An answer of the wrong shape.
    Bad,
}

#[derive(Debug)]
pub struct MergeDone {
    pub id: ItemId,
    pub number: u32,
    pub head: GitSha,
    pub res: Result<Outcome, Fail>,
}

impl MergeJob {
    pub fn run(self, cancel: &AtomicBool) -> MergeDone {
        let res = self.rounds(cancel);
        self.done(res)
    }

    /// The done record of this job with `res`; the lane uses it when a run panics.
    pub fn done(&self, res: Result<Outcome, Fail>) -> MergeDone {
        MergeDone {
            id: self.id,
            number: self.number,
            head: self.head,
            res,
        }
    }

    fn rounds(&self, cancel: &AtomicBool) -> Result<Outcome, Fail> {
        let body = query_id(&self.owner, &self.repo, self.number);
        let b = self.github.round(&self.login, &body, cancel)?;
        let node = match pr_id(&b, self.head)? {
            Ok(node) => node,
            Err(o) => return Ok(o),
        };
        let b = self
            .github
            .round(&self.login, &mutation(&node, self.head), cancel)?;
        parse(&b)
    }
}

/// Round 1 body: owner, repo and number only, in variables.
pub fn query_id(owner: &str, repo: &str, number: u32) -> Vec<u8> {
    let vars = json!({ "o": owner, "r": repo, "n": number });
    serde_json::to_vec(&json!({ "query": PR_QUERY, "variables": vars })).unwrap_or_default()
}

/// Round 2 body: node id and expected head only, in variables.
pub fn mutation(node: &str, head: GitSha) -> Vec<u8> {
    let vars = json!({ "id": node, "h": head.to_string() });
    serde_json::to_vec(&json!({ "query": MERGE_MUTATION, "variables": vars })).unwrap_or_default()
}

/// Round 1 answer: `Ok(Ok(node id))` when the PR is open at `head`; `Ok(Err(_))` an outcome to fold
/// without round 2 (an already merged PR reports its merge commit, so a requeue after a lost
/// answer records the merge).
pub fn pr_id(body: &[u8], head: GitSha) -> Result<Result<Box<str>, Outcome>, Fail> {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return Ok(Err(Outcome::Bad));
    };
    if let Some(o) = errors(&v)? {
        return Ok(Err(o));
    }
    let Some(pr) = v.pointer("/data/repository/pullRequest") else {
        return Ok(Err(Outcome::Bad));
    };
    let s = |k: &str| pr.get(k).and_then(Value::as_str);
    let (Some(id), Some(state), Some(oid)) = (s("id"), s("state"), s("headRefOid")) else {
        return Ok(Err(Outcome::Bad));
    };
    if state == "MERGED"
        && let Some(sha) = merge_oid(pr)
    {
        return Ok(Err(Outcome::Merged(sha)));
    }
    if state != "OPEN" || GitSha::parse(oid).ok() != Some(head) {
        return Ok(Err(Outcome::HeadMoved));
    }
    Ok(Ok(id.into()))
}

/// Round 2 answer.
pub fn parse(body: &[u8]) -> Result<Outcome, Fail> {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return Ok(Outcome::Bad);
    };
    if let Some(o) = errors(&v)? {
        return Ok(o);
    }
    Ok(v.pointer("/data/mergePullRequest/pullRequest")
        .and_then(merge_oid)
        .map_or(Outcome::Bad, Outcome::Merged))
}

fn merge_oid(pr: &Value) -> Option<GitSha> {
    let oid = pr.pointer("/mergeCommit/oid")?.as_str()?;
    GitSha::parse(oid).ok()
}

/// GraphQL `errors`: rate limit is transient, any other is GitHub's refusal.
fn errors(v: &Value) -> Result<Option<Outcome>, Fail> {
    let list = v
        .get("errors")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let Some(first) = list.first() else {
        return Ok(None);
    };
    if list
        .iter()
        .any(|e| e.get("type").and_then(Value::as_str) == Some("RATE_LIMITED"))
    {
        return Err(Fail::RateLimited { until: None });
    }
    let msg = first.get("message").and_then(Value::as_str).unwrap_or("");
    Ok(Some(Outcome::Refused(sanitize(msg))))
}

/// Control chars to spaces, trimmed, cut to 512 B on a char boundary; never empty (`check_reason`).
pub fn sanitize(msg: &str) -> Box<str> {
    let s: String = msg
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let s = s.trim();
    let mut end = s.len().min(MESSAGE_MAX);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    let s = s[..end].trim_end();
    if s.is_empty() {
        "GitHub refused the merge".into()
    } else {
        s.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ci::map::tests::sha;

    fn vars(body: &[u8]) -> serde_json::Map<String, Value> {
        let v: Value = serde_json::from_slice(body).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 2, "query and variables only");
        v["variables"].as_object().unwrap().clone()
    }

    #[test]
    fn bodies_carry_only_allowed_fields() {
        let q = vars(&query_id("o", "r", 7));
        assert_eq!(q, *json!({"o": "o", "r": "r", "n": 7}).as_object().unwrap());
        let m = mutation("PR_node", sha('a'));
        let mv = vars(&m);
        let h = sha('a').to_string();
        assert_eq!(mv, *json!({"id": "PR_node", "h": h}).as_object().unwrap());
        let text = String::from_utf8(m).unwrap();
        assert!(text.contains("expectedHeadOid:$h") && text.contains("SQUASH"));
        assert!(!text.contains("commitHeadline") && !text.contains("commitBody"));
    }

    fn pr(state: &str, head: GitSha, merge: Option<GitSha>) -> Vec<u8> {
        let mc = merge.map(|m| json!({ "oid": m.to_string() }));
        let pr = json!({"id": "PR_x", "state": state, "headRefOid": head.to_string(), "mergeCommit": mc});
        serde_json::to_vec(&json!({"data": {"repository": {"pullRequest": pr}}})).unwrap()
    }

    #[test]
    fn round_one() {
        let (a, b) = (sha('a'), sha('b'));
        assert_eq!(pr_id(&pr("OPEN", a, None), a), Ok(Ok("PR_x".into())));
        assert_eq!(pr_id(&pr("OPEN", b, None), a), Ok(Err(Outcome::HeadMoved)));
        assert_eq!(
            pr_id(&pr("CLOSED", a, None), a),
            Ok(Err(Outcome::HeadMoved))
        );
        assert_eq!(
            pr_id(&pr("MERGED", a, Some(b)), a),
            Ok(Err(Outcome::Merged(b)))
        );
        assert_eq!(pr_id(b"garbage", a), Ok(Err(Outcome::Bad)));
        assert_eq!(pr_id(br#"{"data":null}"#, a), Ok(Err(Outcome::Bad)));
        let nf =
            br#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND","message":"no PR"}]}"#;
        assert_eq!(pr_id(nf, a), Ok(Err(Outcome::Refused("no PR".into()))));
    }

    #[test]
    fn round_two() {
        let b = sha('b');
        let ok = json!({"data": {"mergePullRequest": {"pullRequest": {"mergeCommit": {"oid": b.to_string()}}}}});
        assert_eq!(
            parse(&serde_json::to_vec(&ok).unwrap()),
            Ok(Outcome::Merged(b))
        );
        let err = br#"{"data":{"mergePullRequest":null},"errors":[{"message":"Base branch\nwas modified"},{"message":"second"}]}"#;
        assert_eq!(
            parse(err),
            Ok(Outcome::Refused("Base branch was modified".into()))
        );
        assert_eq!(parse(br#"{"data":null}"#), Ok(Outcome::Bad));
        assert_eq!(parse(b"\x00not json"), Ok(Outcome::Bad));
        let rl = br#"{"errors":[{"type":"RATE_LIMITED","message":"slow down"}]}"#;
        assert_eq!(parse(rl), Err(Fail::RateLimited { until: None }));
    }

    #[test]
    fn sanitize_rule() {
        assert_eq!(&*sanitize("  \u{7}  "), "GitHub refused the merge");
        let long = "é".repeat(400);
        let s = sanitize(&long);
        assert!(s.len() <= MESSAGE_MAX && s.chars().all(|c| c == 'é'));
        assert!(pernix_model::text::check_reason(&s).is_ok());
    }
}
