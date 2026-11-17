//! Fixture sanitizer: stable placeholders, one mapping table per run so joins hold (R10.6).
//! Rules: design "Fixtures and recording (R10)", Sanitizer bullets.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// Recorded in `manifest.json`; bump when a rule changes.
pub const VERSION: u32 = 2;

/// Free text: replaced wholesale.
const FREE_TEXT: [&str; 17] = [
    "conversationName",
    "preview",
    "title",
    "prompt",
    "toolName",
    "toolInput",
    "lastAssistantMessage",
    "taskTitle",
    "displayName",
    "comment",
    "objective",
    "subject",
    "body",
    "payload",
    "message",
    // run/task free text in CLI views (reference recorder)
    "task_title",
    "display_name",
];
const HANDLE_KEYS: [&str; 8] = [
    "handle",
    "from_handle",
    "to_handle",
    "agentTerminalHandle",
    "terminalHandle",
    "coordinator_handle",
    "created_by_terminal_handle",
    "assignee_handle",
];
/// Objects whose every leaf identifies something.
const IDENT_OBJECTS: [&str; 9] = [
    "gitRemoteIdentity",
    "linkedPR",
    "linkedIssue",
    "linkedLinearIssue",
    "linkedGitLabMR",
    "linkedGitLabIssue",
    "upstream",
    "repoIcon",
    "providerIdentity",
];
/// Enum-like leaves inside identifying objects: kept.
const GENERIC_LEAVES: [&str; 6] = ["type", "kind", "source", "provider", "state", "status"];
const WORKTREE_ID_KEYS: [&str; 3] = ["worktreeId", "parentWorktreeId", "childWorktreeIds"];
/// Generic words never denylisted (they would only cause false hits).
const STOPLIST: [&str; 30] = [
    "main",
    "master",
    "origin",
    "head",
    "refs",
    "heads",
    "users",
    "user",
    "home",
    "src",
    "sources",
    "orca",
    "workspaces",
    "workspace",
    "worktrees",
    "projects",
    "repos",
    "documents",
    "desktop",
    "github.com",
    "gitlab.com",
    "http",
    "https",
    "git",
    "claude",
    "local",
    "appdata",
    "roaming",
    "library",
    "application support",
];
/// Free text at least this long (single line) is denylisted; shorter text risks false hits.
const MIN_TEXT_DENY: usize = 16;
/// Separators for denylist pieces and the leak check.
const SEPS: &[char] = &['/', '\\', ':', '@', '?', '=', '&', ' ', '\t'];

/// Mapping tables of one recording run, so joins hold across files.
#[derive(Debug)]
pub struct Sanitizer {
    home: String,
    user: String,
    /// category -> real -> fake.
    maps: HashMap<&'static str, HashMap<String, String>>,
    /// Every placeholder produced; pass 2 leaves these alone.
    fakes: HashSet<String>,
    /// Whole-string real -> fake across all categories (pass 2 exact hits).
    reals: HashMap<String, String>,
    /// Long real values replaced as substrings in pass 2 (paths, handles, ids).
    subst: Vec<(String, String)>,
    /// Every real value mapped, for the salted-hash denylist.
    pub seen: BTreeSet<String>,
}

impl Sanitizer {
    /// `home` = the recording user's home dir, `user` = their login name.
    pub fn new(home: &str, user: &str) -> Sanitizer {
        let mut s = Sanitizer {
            home: home.trim_end_matches(['/', '\\']).to_owned(),
            user: user.to_owned(),
            maps: HashMap::new(),
            fakes: HashSet::new(),
            reals: HashMap::new(),
            subst: Vec::new(),
            seen: BTreeSet::new(),
        };
        let (h, u) = (s.home.clone(), s.user.clone());
        s.deny_parts(&h);
        s.deny(&u);
        s
    }

    /// Replaces identifying values in `value` in place. Sanitize one combined value per run
    /// so pass 2 sees every mapping.
    pub fn sanitize(&mut self, value: &mut Value) {
        self.walk(value, "", "");
        self.subst.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
        self.scrub_deep(value);
    }

    /// Hex `sha256(salt + value)` of every mapped value, sorted.
    pub fn denylist(&self, salt: &str) -> Vec<String> {
        let mut v: Vec<_> = self.seen.iter().map(|s| hash(salt, s)).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    fn map(&mut self, cat: &'static str, real: &str, make: impl FnOnce(usize) -> String) -> String {
        let m = self.maps.entry(cat).or_default();
        if let Some(f) = m.get(real) {
            return f.clone();
        }
        let fake = make(m.len() + 1);
        m.insert(real.to_owned(), fake.clone());
        self.fakes.insert(fake.clone());
        if !stop(real) {
            self.reals.insert(real.to_owned(), fake.clone());
        }
        fake
    }

    fn deny(&mut self, v: &str) {
        let v = v.trim();
        if v.len() >= 3 && !stop(v) {
            self.seen.insert(v.to_owned());
        }
    }

    fn deny_parts(&mut self, v: &str) {
        self.deny(v);
        for p in v.split(SEPS) {
            self.deny(p);
        }
    }

    fn register(&mut self, real: &str, fake: &str) {
        if real.len() >= 3 && real != fake && !stop(real) {
            self.subst.push((real.to_owned(), fake.to_owned()));
        }
    }

    fn placeholder(&mut self, s: String) -> Value {
        self.fakes.insert(s.clone());
        Value::String(s)
    }

    // --- pass 1: structural walk. `key` holds `v`; `ctx` = key of the nearest enclosing array.

    fn walk(&mut self, v: &mut Value, key: &str, ctx: &str) {
        // design "Not relied on": `capabilities[]`; public names whose pieces collide with real words
        if key == "capabilities"
            && let Value::Array(a) = v
        {
            a.clear();
            return;
        }
        let named = key == "displayName" && matches!(ctx, "repos" | "projects");
        if FREE_TEXT.contains(&key) && !named {
            if let Value::String(s) = v {
                if s.is_empty() {
                    return;
                }
                if s.len() >= MIN_TEXT_DENY && !s.contains(['\n', '\r']) {
                    let s = s.clone();
                    self.deny(&s);
                }
            }
            if !v.is_null() {
                *v = self.placeholder(format!("<redacted:{key}>"));
            }
            return;
        }
        if IDENT_OBJECTS.contains(&key) {
            self.leaves(v, key, key);
            return;
        }
        match v {
            Value::Object(m) => {
                for (k, mut child) in std::mem::take(m) {
                    self.walk(&mut child, &k, ctx);
                    let k = if k.is_empty() { k } else { self.generic(&k) };
                    m.insert(k, child);
                }
            }
            Value::Array(a) => {
                for x in a {
                    self.walk(x, key, key);
                }
            }
            Value::String(s) if !s.is_empty() => *s = self.string(s, key, ctx),
            _ => {}
        }
    }

    fn string(&mut self, s: &str, key: &str, ctx: &str) -> String {
        if HANDLE_KEYS.contains(&key) || s.starts_with("term_") {
            return self.handle(s);
        }
        match (key, ctx) {
            _ if WORKTREE_ID_KEYS.contains(&key) => self.worktree_id(s),
            ("id", "worktrees") => self.worktree_id(s),
            ("repoId" | "sourceRepoIds", _) | ("id", "repos") => self.repo_id(s),
            ("id", "projects") => {
                self.deny(s);
                self.map("project_id", s, |n| format!("project-id-{n}"))
            }
            ("ptyId", _) => self.pty_id(s),
            ("branch", _) => self.branch(s),
            ("displayName", "repos") | ("repo", "worktrees") => {
                self.deny_parts(s);
                self.map("repo", s, |n| format!("repo-{n}"))
            }
            ("displayName", _) => {
                self.deny(s);
                self.map("project", s, |n| format!("project-{n}"))
            }
            ("gitUsername", _) => {
                self.deny(s);
                self.map("user", s, |n| format!("user-{n}"))
            }
            ("machineName", _) => {
                self.deny(s);
                self.map("host", s, |n| format!("host-{n}"))
            }
            ("url", _) => {
                self.deny_parts(s);
                self.map("url", s, |n| format!("url-{n}"))
            }
            ("cursor" | "nextCursor", _) => {
                self.deny(s);
                self.map("cursor", s, |n| format!("cursor-{n}"))
            }
            _ => self.generic(s),
        }
    }

    /// Keyless rules: composite ids, absolute paths, handles, token-like strings.
    fn generic(&mut self, s: &str) -> String {
        if s.starts_with("term_") {
            self.handle(s)
        } else if s.contains("::") {
            self.composite(s)
        } else if is_abs(s) {
            self.path(s)
        } else if token_like(s) {
            self.deny(s);
            self.map("token", s, |n| format!("token-{n}"))
        } else {
            s.to_owned()
        }
    }

    fn handle(&mut self, real: &str) -> String {
        let fake = self.map("handle", real, |n| {
            format!("term_00000000-0000-4000-8000-{n:012x}")
        });
        self.deny(real);
        self.register(real, &fake);
        fake
    }

    fn repo_id(&mut self, real: &str) -> String {
        if real.contains("::") {
            return self.composite(real);
        }
        let fake = self.map("repo_id", real, |n| format!("repo-id-{n}"));
        self.deny(real);
        self.register(real, &fake);
        fake
    }

    /// Orca's ptyId is `<repoId>::<path>@@<hash>`; older/other shapes are opaque.
    fn pty_id(&mut self, real: &str) -> String {
        if real.contains("::") {
            self.composite(real)
        } else {
            self.pty(real)
        }
    }

    fn pty(&mut self, real: &str) -> String {
        let fake = self.map("pty", real, |n| format!("pty-{n}"));
        self.deny(real);
        self.register(real, &fake);
        fake
    }

    fn worktree_id(&mut self, real: &str) -> String {
        if real.contains("::") {
            return self.composite(real);
        }
        self.deny(real);
        self.map("worktree_id", real, |n| format!("wt-id-{n}"))
    }

    fn branch(&mut self, real: &str) -> String {
        let (prefix, bare) = ["refs/heads/", "refs/remotes/"]
            .into_iter()
            .find_map(|p| real.strip_prefix(p).map(|b| (p, b)))
            .unwrap_or(("", real));
        self.deny_parts(bare);
        let fake = self.map("branch", bare, |n| format!("branch-{n}"));
        format!("{prefix}{fake}")
    }

    /// `<repoId>::<path>`, `pty:<id>::<path>@@<hash>`, `endpointIncarnation`: part by part,
    /// the opaque hash (and anything after it) kept.
    fn composite(&mut self, real: &str) -> String {
        // `pty:<ptyId>` placeholder tab: same mapping as the terminal's ptyId.
        if let Some(id) = real.strip_prefix("pty:") {
            let out = format!("pty:{}", self.pty_id(id));
            self.fakes.insert(out.clone());
            return out;
        }
        let Some((head, tail)) = real.split_once("::") else {
            return self.generic(real);
        };
        let head = if head.is_empty() {
            String::new()
        } else {
            self.repo_id(head)
        };
        let (p, hash) = match tail.split_once("@@") {
            Some((p, h)) => (p, Some(h)),
            None => (tail, None),
        };
        let p = if p.is_empty() {
            String::new()
        } else if is_abs(p) {
            self.path(p)
        } else {
            self.seg(p)
        };
        let mut out = format!("{head}::{p}");
        if let Some(h) = hash {
            out.push_str("@@");
            out.push_str(h);
        }
        self.fakes.insert(out.clone());
        out
    }

    /// Home prefix -> `/h/u` (Windows `X:\h\u`), every segment below it (or below the root) -> `seg-N`.
    fn path(&mut self, real: &str) -> String {
        let win = is_win_abs(real);
        let sep = if win { '\\' } else { '/' };
        let home = self.home.replace(['/', '\\'], &sep.to_string());
        let under_home = real.len() >= home.len()
            && !home.is_empty()
            && real.is_char_boundary(home.len())
            && real[..home.len()].eq_ignore_ascii_case(&home)
            && real[home.len()..].chars().next().is_none_or(|c| c == sep);
        let (mut out, rest) = if under_home {
            let root = if win { r"X:\h\u" } else { "/h/u" };
            (root.to_owned(), &real[home.len()..])
        } else if win {
            (real[..2].to_owned(), &real[2..])
        } else {
            (String::new(), real)
        };
        for seg in rest.split(sep).filter(|s| !s.is_empty()) {
            out.push(sep);
            out.push_str(&self.seg(seg));
        }
        if out.is_empty() {
            out.push(sep);
        }
        self.deny(real);
        self.register(real, &out);
        self.fakes.insert(out.clone());
        out
    }

    fn seg(&mut self, real: &str) -> String {
        self.deny(real);
        self.map("seg", real, |n| format!("seg-{n}"))
    }

    /// Identifying object: every string leaf mapped (enum-like leaves kept), numbers renumbered.
    fn leaves(&mut self, v: &mut Value, field: &str, leaf: &str) {
        match v {
            Value::Object(m) => {
                for (k, child) in m.iter_mut() {
                    self.leaves(child, field, k);
                }
            }
            Value::Array(a) => {
                for x in a {
                    self.leaves(x, field, leaf);
                }
            }
            Value::String(s) if !s.is_empty() && !GENERIC_LEAVES.contains(&leaf) => {
                self.deny_parts(s.trim_end_matches(".git"));
                // lowercase so the placeholder passes the strict token rule of the fixture check
                let fake = self.map("ident", s, |n| {
                    format!("{field}-{leaf}-{n}").to_ascii_lowercase()
                });
                *s = fake;
            }
            Value::Number(n) => {
                let real = n.to_string();
                let fake = self.map("ident_num", &real, |i| i.to_string());
                *v = Value::from(fake.parse::<u64>().unwrap_or(0));
            }
            _ => {}
        }
    }

    // --- pass 2: every string not produced by pass 1: exact real hits, long real substrings,
    // home dir, user name.

    fn scrub_deep(&self, v: &mut Value) {
        match v {
            Value::String(s) => *s = self.scrub(s),
            Value::Array(a) => a.iter_mut().for_each(|x| self.scrub_deep(x)),
            Value::Object(m) => {
                let old = std::mem::take(m);
                *m = old
                    .into_iter()
                    .map(|(k, mut x)| {
                        self.scrub_deep(&mut x);
                        (self.scrub(&k), x)
                    })
                    .collect::<Map<_, _>>();
            }
            _ => {}
        }
    }

    fn scrub(&self, s: &str) -> String {
        if s.is_empty() || self.fakes.contains(s) {
            return s.to_owned();
        }
        if let Some(f) = self.reals.get(s) {
            return f.clone();
        }
        let mut out = s.to_owned();
        for (real, fake) in &self.subst {
            if out.contains(real.as_str()) {
                out = out.replace(real.as_str(), fake);
            }
        }
        if !self.home.is_empty() {
            out = out.replace(&self.home, "/h/u");
            out = out.replace(&self.home.replace('\\', "/"), "/h/u");
        }
        if self.user.len() >= 3 {
            for i in user_hits(&out, &self.user).into_iter().rev() {
                out.replace_range(i..i + self.user.len(), "u");
            }
        }
        out
    }
}

/// Hex `sha256(salt + value)`.
pub fn hash(salt: &str, value: &str) -> String {
    let d = Sha256::new()
        .chain_update(salt.as_bytes())
        .chain_update(value.as_bytes())
        .finalize();
    d.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// JSON paths (never values) where a string, a key, or one of their pieces hashes into `hashes`.
pub fn leaks(value: &Value, salt: &str, hashes: &BTreeSet<String>) -> Vec<String> {
    fn hit(s: &str, salt: &str, hashes: &BTreeSet<String>) -> bool {
        std::iter::once(s)
            .chain(s.split(SEPS))
            // alnum runs: catches `sample` in `sample-MacBook-Pro.local` (same boundary as `user_hits`)
            .chain(s.split(|c: char| !c.is_ascii_alphanumeric()))
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .any(|p| hashes.contains(&hash(salt, p)))
    }
    fn visit(v: &Value, at: &str, salt: &str, hashes: &BTreeSet<String>, out: &mut Vec<String>) {
        match v {
            Value::String(s) if hit(s, salt, hashes) => out.push(at.to_owned()),
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    visit(x, &format!("{at}[{i}]"), salt, hashes, out);
                }
            }
            Value::Object(m) => {
                for (k, x) in m {
                    if hit(k, salt, hashes) {
                        out.push(format!("{at}.<key>"));
                    }
                    visit(x, &format!("{at}.{k}"), salt, hashes, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    visit(value, "", salt, hashes, &mut out);
    out
}

fn stop(v: &str) -> bool {
    STOPLIST.iter().any(|w| w.eq_ignore_ascii_case(v))
}

fn is_win_abs(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

fn is_abs(s: &str) -> bool {
    s.starts_with('/') || is_win_abs(s)
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 8-4-4-4-12 hex.
pub fn is_uuid(s: &str) -> bool {
    let parts: Vec<_> = s.split('-').collect();
    parts.len() == 5
        && parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
        && parts.iter().all(|p| is_hex(p))
}

/// Allowed id shapes: UUID, `term_` + UUID, `run_`/`ctx_`/`task_`/`msg_`/`wtr_` + hex.
fn allowed_id(s: &str) -> bool {
    is_uuid(s)
        || s.strip_prefix("term_").is_some_and(is_uuid)
        || ["run_", "ctx_", "task_", "msg_", "wtr_"]
            .iter()
            .any(|p| s.strip_prefix(p).is_some_and(is_hex))
}

/// Lowercase identifier (enum, capability name): at least one `_ . -` separator, and every
/// piece is lowercase letters only or a short version piece (`v` + digits, or <= 3 digits).
/// `xoxb-1234-abcdef...` and bare hex shas stay token-like.
fn lower_ident(s: &str) -> bool {
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    s.contains(['_', '.', '-'])
        && s.split(['_', '.', '-']).all(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase()))
                || p.strip_prefix('v').is_some_and(digits)
                || (digits(p) && p.len() <= 3)
        })
}

/// Sanitizer output: `/`-separated pieces each `h`, `u`, `<word>-<n>` (`seg-3`, `repo-id-2`,
/// `token-1`, `cursor-4`) or an allowed id (placeholder handles).
fn placeholder(s: &str) -> bool {
    s.split('/').filter(|p| !p.is_empty()).all(|p| {
        matches!(p, "h" | "u")
            || allowed_id(p)
            || p.rsplit_once('-').is_some_and(|(w, n)| {
                !w.is_empty()
                    && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
                    && !n.is_empty()
                    && n.bytes().all(|b| b.is_ascii_digit())
            })
    })
}

/// Token-like (design Sanitizer, amended by the coordinator; the fixture check uses this
/// exact rule): >= 24 chars of `[A-Za-z0-9_+/=-]`, not an allowed id shape, not a lowercase
/// identifier, not a sanitizer placeholder.
pub fn token_like(s: &str) -> bool {
    s.len() >= 24
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+/=-".contains(&b))
        && !allowed_id(s)
        && !lower_ident(s)
        && !placeholder(s)
}

/// Byte offsets where `user` occurs not adjacent to `[A-Za-z0-9]`: hits `sample` in
/// `sample-MacBook-Pro.local`, spares `resampled` and `samples`. Task 11's fixture check uses this.
pub fn user_hits(s: &str, user: &str) -> Vec<usize> {
    let alnum = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    s.match_indices(user)
        .filter(|&(i, _)| {
            !alnum(s[..i].chars().next_back()) && !alnum(s[i + user.len()..].chars().next())
        })
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HOME: &str = "/Users/alice";
    // synthetic, split so secret scanners do not flag the repo
    const TOKEN: &str = concat!("ghp", "_9fK2mQ7xLp4Rz8Vt1Nw3Yb6Hc0Jd5Ae");
    const CURSOR: &str = "eyJvZmZzZXQiOjIwfQ==";

    fn planted() -> Value {
        let wt = "11111111-2222-4333-8444-555555555555::/Users/alice/code/secret-repo/wt/feature-x";
        // real Orca shape: ptyId = <repoId>::<path>@@<hash>, placeholder tabId = pty:<ptyId>
        let pty = "11111111-2222-4333-8444-555555555555::/Users/alice/code/secret-repo/wt/feature-x@@a1b2c3d4";
        let tab = format!("pty:{pty}");
        let leaf = "0f0e0d0c-0b0a-4908-8706-050403020100";
        let h = "term_aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
        json!({
            "socket": {
                "repo.list": {"repos": [{
                    "id": "11111111-2222-4333-8444-555555555555",
                    "displayName": "secret-repo",
                    "path": "/Users/alice/code/secret-repo",
                    "kind": "git",
                    "gitRemoteIdentity": {"canonicalKey": "github.com/acme-corp/secret-repo", "type": "github"}
                }]},
                "project.list": {"projects": [{
                    "id": "proj-abc", "displayName": "Moonshot Plan",
                    "sourceRepoIds": ["11111111-2222-4333-8444-555555555555"]
                }]},
                "terminal.list": {"terminals": [{
                    "handle": h, "tabId": tab, "leafId": leaf, "worktreeId": wt, "ptyId": pty,
                    "title": "alice: fix the billing outage", "connected": true, "writable": true,
                    "orphaned": false, "recordedPaneKey": format!("{tab}:{leaf}"), "lastOutputAt": 1_700_000_000_000_i64
                }]},
                "worktree.ps": {"worktrees": [{
                    "worktreeId": wt, "repoId": "11111111-2222-4333-8444-555555555555",
                    "repo": "secret-repo", "path": "/Users/alice/code/secret-repo/wt/feature-x",
                    "branch": "refs/heads/alice/feature-x", "isMainWorktree": false,
                    "gitUsername": "alice-gh", "head": "0123456789abcdef0123456789abcdef01234567",
                    "agents": [{"paneKey": format!("{tab}:{leaf}"), "state": "working",
                                "lastAssistantMessage": "I edited /Users/alice/code/secret-repo/src/lib.rs",
                                "displayName": "Refactor the ledger"}]
                }]},
                "orchestration.inbox": {"messages": [{
                    "id": "msg_0a1b2c3d", "type": "worker_done", "sequence": 7, "run_id": "run_deadbeef",
                    "from_handle": h, "to_handle": null, "subject": "done", "body": "secret body text"
                }]},
                "orchestration.workerList": {"workers": [{
                    "dispatchId": "ctx_ff2ec9669215", "agentTerminalHandle": h,
                    "resource": {"worktreeId": wt}, "terminalState": "active",
                    "projection": {"liveness": {"verdict": "orchestration_migration_required"}}
                }], "page": {"hasMore": false, "nextCursor": CURSOR}},
                "status.get": {"runtimeId": "rt-1", "appVersion": "1.4.259", "machineName": "alices-macbook",
                               "authHint": TOKEN},
                "terminal.show": {h: {"terminal": {"handle": h, "agentWait": null,
                    "cwd": "/Users/alice/code/secret-repo"}}}
            },
            "cli": {"status": {"ok": true, "result": {"runtime": {"reachable": true}},
                     "note": "socket at /Users/alice/Library/x.sock for alice"}}
        })
    }

    fn sanitized() -> (Sanitizer, Value) {
        let mut s = Sanitizer::new(HOME, "alice");
        let mut v = planted();
        s.sanitize(&mut v);
        (s, v)
    }

    fn at<'a>(v: &'a Value, path: &str) -> &'a Value {
        v.pointer(path).unwrap_or_else(|| panic!("missing {path}"))
    }

    #[test]
    fn planted_values_are_all_replaced() {
        let (_, v) = sanitized();
        let text = v.to_string();
        for bad in [
            "alice",
            "Users",
            "secret-repo",
            "acme-corp",
            "feature-x",
            "billing outage",
            "Moonshot",
            "Refactor the ledger",
            "secret body",
            TOKEN,
            CURSOR,
            "aaaaaaaa-bbbb",
            "11111111-2222",
            "0123456789abcdef0123",
            "proj-abc",
        ] {
            assert!(!text.contains(bad), "{bad} survived: {text}");
        }
        assert!(text.contains("/h/u/seg-"), "{text}");
        assert_eq!(at(&v, "/socket/repo.list/repos/0/displayName"), "repo-1");
        assert_eq!(at(&v, "/socket/worktree.ps/worktrees/0/repo"), "repo-1");
        assert_eq!(
            at(&v, "/socket/worktree.ps/worktrees/0/branch"),
            "refs/heads/branch-1"
        );
        assert_eq!(
            at(&v, "/socket/orchestration.workerList/page/nextCursor"),
            "cursor-1"
        );
        assert_eq!(at(&v, "/socket/status.get/authHint"), "token-1");
        assert_eq!(at(&v, "/socket/status.get/machineName"), "host-1");
        assert_eq!(
            at(&v, "/socket/worktree.ps/worktrees/0/gitUsername"),
            "user-1"
        );
        assert_eq!(
            at(&v, "/socket/terminal.list/terminals/0/title"),
            "<redacted:title>"
        );
        assert_eq!(
            at(&v, "/socket/orchestration.inbox/messages/0/subject"),
            "<redacted:subject>"
        );
    }

    #[test]
    fn kept_values_stay() {
        let (_, v) = sanitized();
        assert_eq!(
            at(&v, "/socket/orchestration.inbox/messages/0/id"),
            "msg_0a1b2c3d"
        );
        assert_eq!(
            at(&v, "/socket/orchestration.inbox/messages/0/run_id"),
            "run_deadbeef"
        );
        assert_eq!(
            at(&v, "/socket/orchestration.workerList/workers/0/dispatchId"),
            "ctx_ff2ec9669215"
        );
        assert_eq!(
            at(
                &v,
                "/socket/orchestration.workerList/workers/0/projection/liveness/verdict"
            ),
            "orchestration_migration_required"
        );
        assert_eq!(
            at(&v, "/socket/terminal.list/terminals/0/leafId"),
            "0f0e0d0c-0b0a-4908-8706-050403020100"
        );
        assert_eq!(at(&v, "/socket/status.get/appVersion"), "1.4.259");
        assert_eq!(at(&v, "/socket/repo.list/repos/0/kind"), "git");
        assert_eq!(
            at(&v, "/socket/repo.list/repos/0/gitRemoteIdentity/type"),
            "github"
        );
        assert_eq!(at(&v, "/socket/orchestration.inbox/messages/0/sequence"), 7);
    }

    #[test]
    fn joins_hold() {
        let (_, v) = sanitized();
        let t = at(&v, "/socket/terminal.list/terminals/0");
        let w = at(&v, "/socket/worktree.ps/worktrees/0");
        let repo_id = at(&v, "/socket/repo.list/repos/0/id");
        // worktree id
        assert_eq!(t["worktreeId"], w["worktreeId"]);
        assert_eq!(
            &t["worktreeId"],
            at(
                &v,
                "/socket/orchestration.workerList/workers/0/resource/worktreeId"
            )
        );
        // repo id, alone and inside the composite worktree id
        assert_eq!(w["repoId"], *repo_id);
        assert_eq!(
            at(&v, "/socket/project.list/projects/0/sourceRepoIds/0"),
            repo_id
        );
        let wt = t["worktreeId"].as_str().unwrap_or_default();
        assert!(
            wt.starts_with(&format!("{}::/h/u/", repo_id.as_str().unwrap_or_default())),
            "{wt}"
        );
        // worktree path == path inside the worktree id; repo path is its prefix
        assert!(wt.ends_with(w["path"].as_str().unwrap_or_default()));
        let repo_path = at(&v, "/socket/repo.list/repos/0/path")
            .as_str()
            .unwrap_or_default();
        assert!(
            w["path"]
                .as_str()
                .unwrap_or_default()
                .starts_with(repo_path)
        );
        // pane key = tabId:leafId, pty id inside tabId, opaque hash kept
        let pane = format!(
            "{}:{}",
            t["tabId"].as_str().unwrap_or_default(),
            t["leafId"].as_str().unwrap_or_default()
        );
        assert_eq!(
            at(&v, "/socket/worktree.ps/worktrees/0/agents/0/paneKey"),
            &json!(pane)
        );
        assert_eq!(t["recordedPaneKey"], json!(pane));
        let tab = t["tabId"].as_str().unwrap_or_default();
        // pty id == tabId minus `pty:`; its repo id and path match the worktree id
        assert!(tab.ends_with("@@a1b2c3d4"), "{tab}");
        let pty = t["ptyId"].as_str().unwrap_or_default();
        assert_eq!(tab, format!("pty:{pty}"));
        assert_eq!(pty, format!("{wt}@@a1b2c3d4"));
        // handle everywhere, including the terminal.show map key
        let h = &t["handle"];
        assert_eq!(
            at(&v, "/socket/orchestration.inbox/messages/0/from_handle"),
            h
        );
        assert_eq!(
            at(
                &v,
                "/socket/orchestration.workerList/workers/0/agentTerminalHandle"
            ),
            h
        );
        let show = at(&v, "/socket/terminal.show")
            .as_object()
            .map(|m| m.keys().cloned().collect::<Vec<_>>());
        assert_eq!(show, Some(vec![h.as_str().unwrap_or_default().to_owned()]));
        assert_eq!(
            at(&v, "/socket/orchestration.inbox/messages/0/to_handle"),
            &Value::Null
        );
    }

    #[test]
    fn user_name_replaced_only_as_whole_piece() {
        let mut s = Sanitizer::new("/Users/sample", "sample");
        let mut v = json!({
            "methods": ["orchestration.resampled-fleet-samples.v1"],
            "note": "owner sample at host:sample/x",
            "hostId": "sample-MacBook-Pro.local",
            "other": ["sample.local", "x_sample,y", "resampled-sample"]
        });
        s.sanitize(&mut v);
        assert_eq!(v["methods"][0], "orchestration.resampled-fleet-samples.v1");
        assert_eq!(v["note"], "owner u at host:u/x");
        assert_eq!(v["hostId"], "u-MacBook-Pro.local");
        assert_eq!(v["other"], json!(["u.local", "x_u,y", "resampled-u"]));
        assert_eq!(user_hits("sample-MacBook-Pro.local", "sample"), [0]);
        assert_eq!(
            user_hits("resampled samples sample1 xsample", "sample"),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn user_name_beside_punctuation_is_a_leak() {
        let s = Sanitizer::new("/Users/sample", "sample");
        let hashes: BTreeSet<_> = s.denylist("salt").into_iter().collect();
        let v = json!({"a": "sample-MacBook-Pro.local", "b": "resampled"});
        assert_eq!(leaks(&v, "salt", &hashes), [".a"]);
    }

    #[test]
    fn opaque_pty_id_joins_tab_id() {
        let mut s = Sanitizer::new(HOME, "alice");
        let mut v =
            json!({"terminals": [{"ptyId": "opaque-pty-7f3a", "tabId": "pty:opaque-pty-7f3a"}]});
        s.sanitize(&mut v);
        assert_eq!(v["terminals"][0]["ptyId"], "pty-1");
        assert_eq!(v["terminals"][0]["tabId"], "pty:pty-1");
        assert!(
            s.denylist("salt")
                .contains(&hash("salt", "opaque-pty-7f3a"))
        );
    }

    #[test]
    fn handles_pass_the_term_uuid_check() {
        let mut s = Sanitizer::new(HOME, "alice");
        for i in 0..300 {
            let h = s.handle(&format!("term_real-{i}"));
            let uuid = h.strip_prefix("term_").unwrap_or_default();
            assert!(is_uuid(uuid), "{h}");
            assert_eq!(uuid.len(), 36);
        }
        assert_eq!(
            s.handle("term_real-0"),
            "term_00000000-0000-4000-8000-000000000001"
        );
    }

    #[test]
    fn free_text_paths_are_scrubbed() {
        let (_, v) = sanitized();
        assert!(
            at(&v, "/socket/terminal.show")
                .to_string()
                .contains("/h/u/seg-")
        );
        let note = at(&v, "/cli/status/note").as_str().unwrap_or_default();
        assert!(!note.contains("alice") && note.contains("/h/u/"), "{note}");
    }

    #[test]
    fn windows_home() {
        let mut s = Sanitizer::new(r"C:\Users\Alice", "Alice");
        let mut v = json!({"path": r"C:\Users\Alice\src\Secret", "other": r"D:\code\Secret"});
        s.sanitize(&mut v);
        // keys walk in sorted order: "other" first
        assert_eq!(v["other"], r"D:\seg-1\seg-2");
        assert_eq!(v["path"], r"X:\h\u\seg-3\seg-2");
    }

    #[test]
    fn token_rule() {
        assert!(token_like(TOKEN));
        assert!(token_like("abcdefABCDEF0123456789+/=="));
        assert!(!token_like("11111111-2222-4333-8444-555555555555"));
        assert!(!token_like("term_00000000-0000-4000-8000-000000000001"));
        assert!(!token_like("run_0123456789abcdef0123456789"));
        assert!(!token_like("orchestration_migration_required"));
        assert!(!token_like("orchestration.federation-fleet-snapshot.v1"));
        assert!(!token_like("terminal_handle_stale_reattach_required"));
        assert!(token_like("xoxb-1234-abcdefghijklmnopqrstuv"));
        assert!(token_like("ab12-cdefghijklmnopqrstuvwxyz"));
        assert!(!token_like("orchestration.federation-fleet-snapshot.v12"));
        assert!(!token_like("some_enum_value_with_v2_and_100"));
        // long all-letter strings are token-like (no digit needed)
        assert!(token_like("AbcdefGhijklMnopqrStuvwxYz"));
        assert!(token_like("abcdefghijklmnopqrstuvwxyz"));
        assert!(token_like("0123456789abcdef0123456789abcdef01234567"));
        // sanitizer placeholders are not
        assert!(!token_like("/h/u/seg-1/seg-2/seg-3/seg-4"));
        assert!(!token_like("/seg-10/seg-11/seg-12/seg-13"));
        assert!(!token_like("repo-id-1/cursor-12/token-3"));
        assert!(token_like("/h/u/seg-1/RealSecretName01/seg-2"));
        assert!(!token_like("short1"));
        assert!(!token_like("2026-11-17T16:19:58.000Z-with-more-chars"));
    }

    #[test]
    fn denylist_is_salted_sha256() {
        // sha256("abc")
        assert_eq!(
            hash("a", "bc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let (s, _) = sanitized();
        let list = s.denylist("salt");
        assert!(list.contains(&hash("salt", "secret-repo")));
        assert!(list.contains(&hash("salt", "alice")));
        assert!(list.contains(&hash("salt", HOME)));
        assert!(!list.contains(&hash("salt", "main")));
    }

    #[test]
    fn surviving_real_value_is_a_leak() {
        let (s, mut v) = sanitized();
        let hashes: BTreeSet<_> = s.denylist("salt").into_iter().collect();
        assert_eq!(leaks(&v, "salt", &hashes), Vec::<String>::new());
        v["socket"]["status.get"]["extra"] = json!("see /tmp/secret-repo/x");
        v["cli"]["alice"] = json!(1);
        assert_eq!(
            leaks(&v, "salt", &hashes),
            [".cli.<key>", ".socket.status.get.extra"]
        );
    }

    /// Deny `secret-repo` first, as a real run does, then sanitize `v` and check for leaks.
    fn leak_free(mut v: Value) -> Value {
        let mut s = Sanitizer::new(HOME, "alice");
        let mut all = json!({ "socket": { "repo.list": {"repos": [{"displayName": "secret-repo"}]}, "x": v.take() } });
        s.sanitize(&mut all);
        let hashes: BTreeSet<_> = s.denylist("salt").into_iter().collect();
        assert_eq!(leaks(&all, "salt", &hashes), Vec::<String>::new(), "{all}");
        all["socket"]["x"].take()
    }

    #[test]
    fn capabilities_are_emptied() {
        let v = leak_free(json!({
            "status.get": {"capabilities": ["terminal.list", "secret-repo.open"]},
            "status": {"result": {"runtime": {"capabilities": ["x"]}}}
        }));
        assert_eq!(v["status.get"]["capabilities"], json!([]));
        assert_eq!(v["status"]["result"]["runtime"]["capabilities"], json!([]));
    }

    #[test]
    fn conversation_name_is_free_text() {
        let v =
            leak_free(json!({"agents": [{"conversationName": "alice fixes secret-repo billing"}]}));
        assert_eq!(
            v["agents"][0]["conversationName"],
            "<redacted:conversationName>"
        );
    }

    #[test]
    fn linked_items_pane_key_joins_and_url_is_mapped() {
        let tab =
            "pty:11111111-2222-4333-8444-555555555555::/Users/alice/code/secret-repo@@a1b2c3d4";
        let leaf = "0f0e0d0c-0b0a-4908-8706-050403020100";
        let pane = format!("{tab}:{leaf}");
        let v = leak_free(json!({
            "terminals": [{"tabId": tab, "leafId": leaf, "recordedPaneKey": pane}],
            "linkedItems": [{"paneKey": pane, "url": "https://github.com/acme-corp/secret-repo/pull/7", "type": "pr"}],
            "elsewhere": {"url": "https://example.com/acme-corp/secret-repo"}
        }));
        let li = &v["linkedItems"][0];
        assert_eq!(li["paneKey"], v["terminals"][0]["recordedPaneKey"]);
        assert_eq!(v["terminals"][0]["leafId"], leaf);
        assert_eq!(li["url"], "url-2"); // keys walk in sorted order
        assert_eq!(li["type"], "pr");
        assert_eq!(v["elsewhere"]["url"], "url-1");
        assert!(!v.to_string().contains("acme-corp"));
    }

    /// The fixture check runs `token_like` over sanitized output: placeholders must pass it.
    #[test]
    fn placeholders_are_not_token_like() {
        fn strs(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::String(s) => out.push(s.clone()),
                Value::Array(a) => a.iter().for_each(|x| strs(x, out)),
                Value::Object(m) => m.iter().for_each(|(k, x)| {
                    out.push(k.clone());
                    strs(x, out);
                }),
                _ => {}
            }
        }
        let (_, v) = sanitized();
        let mut all = Vec::new();
        strs(&v, &mut all);
        let bad: Vec<_> = all.iter().filter(|s| token_like(s)).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }
}
