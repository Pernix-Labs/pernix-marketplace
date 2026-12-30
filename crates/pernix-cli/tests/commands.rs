//! Every `FORMS` row through the binary against an in-process daemon (R17.3): happy path, one
//! rejection with its exit code, `--json` decoded and re-encoded (R14.2), `--key` replay (R3),
//! composite rerun (R3.2, R5.2), and stalled bodies under `--timeout` (DC4, DC6).

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::support::world::{handle, human, ok, one_repo, seed_session};
use common::support::{Daemon, T0};
use common::{claim_env, env_ref, expect, pernix, world, world_with};
use pernix_model::wire::{
    Applied, Board, ItemPath, ItemView, LoginBound, Notes, OwnLogins, PushPolicy, ReadMark,
    Rendered, RepoSynced, Revoked, SessionToken, Staged, SystemStatus,
};
use serde_json::{Value, json};

const A: &str = "a1"; // implementer
const B: &str = "b2"; // reviewer
const C: &str = "c3"; // spare agent
const D: &str = "d4"; // QA runner

fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(20)
}

/// One accepted mutating invocation: claim env and args.
type Done = (Vec<(&'static str, String)>, Vec<String>);

/// Runs mutating forms twice: `--json --key kN` (decoded as `Applied`), then the same key in
/// human mode, which must print `(replay)` (R3.4).
struct Walk<'a> {
    d: &'a Daemon,
    fakes: &'a Path,
    files: PathBuf,
    n: u32,
    /// Every accepted mutating invocation: (env, args).
    done: Vec<Done>,
}

impl Walk<'_> {
    fn file(&self, name: &str, body: &[u8]) -> String {
        let p = self.files.join(name);
        std::fs::write(&p, body).expect("write file");
        p.to_str().expect("utf-8 path").to_owned()
    }

    fn ok(&mut self, who: Option<&str>, args: &[&str]) -> Value {
        self.n += 1;
        let env = who.map(claim_env).unwrap_or_default();
        let key = format!("k{}", self.n);
        let mut a = vec!["--json", "--key", &key];
        a.extend_from_slice(args);
        let out = expect(self.d, self.fakes, &env_ref(&env), &a, 0);
        let v = roundtrip!(Applied<'_>, out);
        assert_eq!(v["replayed"], false, "{args:?}");
        let human = expect(self.d, self.fakes, &env_ref(&env), &a[1..], 0);
        assert!(human.contains("(replay)"), "{args:?}: {human}");
        self.done
            .push((env, args.iter().map(|s| (*s).to_owned()).collect()));
        v
    }

    fn create(&mut self, ty: &str, title: &str) -> String {
        let mut a = vec![
            "item",
            "create",
            "--type",
            ty,
            "--title",
            title,
            "--project",
            "proj",
            "--repo",
            "r1",
        ];
        if ty == "task" {
            a.extend(["--qa", "yes"]);
        }
        let v = self.ok(None, &a);
        let x = v["item"].as_str().expect("item id").to_owned();
        if ty == "task" {
            self.cases(&x);
        }
        x
    }

    /// QA declared yes: T7 and T9 need the test-cases doc approved.
    fn cases(&mut self, x: &str) {
        let f = self.file("test-cases.md", common::TEST_CASES.as_bytes());
        self.ok(None, &["doc", "upload", x, "test-cases", &f]);
        self.ok(None, &["doc", "submit", x, "test-cases"]);
        self.ok(None, &["doc", "approve", x, "test-cases"]);
    }
}

fn id_of(v: &Value, list: &str) -> String {
    v["itemView"][list]
        .as_array()
        .and_then(|a| a.last())
        .and_then(|x| x["id"].as_str())
        .unwrap_or_else(|| panic!("no {list} in {v}"))
        .to_owned()
}

#[test]
fn every_form_happy_path_and_rejection() {
    let (d, fakes) = world("cli-cmds", &[A, B, C, D]);
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let mut w = Walk {
        d: &d,
        fakes: &fakes,
        files,
        n: 0,
        done: Vec::new(),
    };
    let h = None;
    let (a, b, q) = (Some(A), Some(B), Some(D));

    let x = w.create("task", "Walk");
    let y = w.create("task", "Follow-up");

    // Deps, skips and reason set in the create request (R13.7).
    let x_merge = format!("{x}:merge");
    let v = w.ok(
        h,
        &[
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "Gated",
            "--project",
            "proj",
            "--repo",
            "r1",
            "--dep",
            &y,
            "--dep",
            &x_merge,
            "--qa",
            "no",
            "--skip",
            "pr",
            "--skip-reason",
            "small",
        ],
    );
    let view = &v["itemView"];
    let deps: Vec<_> = view["deps"]
        .as_array()
        .expect("deps")
        .iter()
        .map(|d| (d["target"].as_str(), d["until"].as_str()))
        .collect();
    assert_eq!(
        deps,
        [
            (Some(y.as_str()), Some("start")),
            (Some(x.as_str()), Some("merge"))
        ],
        "{v}"
    );
    assert_eq!(view["skips"], serde_json::json!(["qa", "pr"]), "{v}");
    let last = view["history"].as_array().and_then(|h| h.last());
    assert_eq!(
        last.map(|e| &e["op"]["skips"]["reason"]),
        Some(&"small".into()),
        "{v}"
    );

    // Draft fields.
    w.ok(h, &["item", "edit", &x, "--title", "Walk 2"]);
    let desc = w.file("desc.md", b"**d**");
    w.ok(h, &["item", "edit", &x, "--description-file", &desc]);
    w.ok(h, &["item", "edit", &x, "--effort", "high"]);
    w.ok(
        h,
        &["item", "edit", &x, "--type", "spec", "--size", "small"],
    );
    w.ok(h, &["item", "edit", &x, "--type", "task"]);
    w.ok(h, &["item", "edit", &x, "--priority", "high"]);
    w.ok(h, &["item", "edit", &x, "--size", "tiny"]);
    w.ok(h, &["item", "edit", &x, "--category", "bug"]);
    // A retype clears the QA declaration and the Task's docs (R1.7).
    w.ok(h, &["item", "qa", &x, "yes"]);
    w.cases(&x);
    w.ok(
        h,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(h, &["item", "dep", "add", &x, &y, "--until", "merge"]);
    w.ok(h, &["item", "dep", "rm", &x, &y]);
    w.ok(
        h,
        &["item", "skips", &y, "--skip", "pr", "--reason", "no PR"],
    );
    w.ok(h, &["item", "qa", &y, "no"]);
    w.ok(h, &["item", "ruling", &x, "--quote", "ship it"]);
    w.ok(h, &["item", "role-agent", &x, "qa", "--agent", "claude"]);

    // Threads.
    let t = w.ok(
        a,
        &["thread", "open", &x, "--body", "question", "--no-reply"],
    );
    let th = id_of(&t, "threads");
    w.ok(
        h,
        &["thread", "reply", &x, &th, "--body", "answer", "--no-reply"],
    );
    w.ok(h, &["thread", "resolve", &x, &th, "--note", "ok"]);
    w.ok(a, &["thread", "reopen", &x, &th]);

    // Attachments and notes.
    let plan = w.file("plan.md", b"one\ntwo\n");
    let v = w.ok(h, &["item", "attach", &x, &plan]);
    let names = v["itemView"]["attachments"].as_array().unwrap();
    assert_eq!(names.last().unwrap()["name"], "plan.md");
    let body = w.file("n.md", b"n");
    let note_args = [
        "item",
        "note",
        &x,
        "plan.md",
        "--lines",
        "1-2",
        "--body-file",
        &body,
    ];
    let v = w.ok(h, &note_args);
    let note = id_of(&v, "notes");
    let body2 = w.file("n2.md", b"n2");
    w.ok(
        h,
        &["item", "note", &x, "--edit", &note, "--body-file", &body2],
    );
    w.ok(h, &["item", "note", &x, "--delete", &note]);
    w.ok(h, &note_args);
    w.ok(h, &["item", "request-changes", &x, "plan.md"]);

    // Spec-only commands.
    let s = w.create("spec", "Spec");
    w.ok(h, &["item", "auto-approve", &s, "tasks"]);
    w.ok(h, &["item", "auto-merge", &s, "on"]);
    let req = w.file("requirements.md", b"r\n");
    w.ok(h, &["doc", "upload", &s, "requirements", &req]);
    w.ok(h, &["doc", "submit", &s, "requirements"]);
    let v = w.ok(h, &["doc", "approve", &s, "requirements"]);
    assert_eq!(v["itemView"]["docs"][0]["gate"], "approved", "{v}");

    // Planned, start requested and cancelled, started, paused, resumed.
    w.ok(h, &["item", "move", &x, "--to", "planned"]);
    w.ok(h, &["item", "request-start", &x]);
    w.ok(h, &["item", "cancel-start", &x, "--reason", "not yet"]);
    let ha = handle(A);
    w.ok(
        h,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000a",
            "--task",
            "task_00000000000a",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    w.ok(h, &["item", "pause", &x, "--note", "lunch"]);
    w.ok(h, &["item", "resume", &x]);
    // A later dispatch to the same worker (E5): no model named, none recorded.
    let v = w.ok(
        h,
        &[
            "item",
            "dispatched",
            &x,
            "--dispatch",
            "ctx_00000000000b",
            "--task",
            "task_00000000000b",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
        ],
    );
    assert_eq!(
        v["itemView"]["assignments"][0]["end"]["reason"], "superseded",
        "{v}"
    );
    w.ok(a, &["item", "branch", &x, "feat/walk"]);

    // Three rejected rounds hold the cap; Override lifts it.
    for round in 1..=3u8 {
        w.ok(a, &["item", "pushed", &x, &sha(round)]);
        w.ok(a, &["item", "move", &x, "--to", "code-review"]);
        let rep = w.file(&format!("review-{round}.md"), b"report\n");
        w.ok(
            b,
            &[
                "review",
                "record",
                &x,
                &rep,
                "--verdict",
                "changes-requested",
                "--head",
                &sha(round),
            ],
        );
        if round < 3 {
            w.ok(b, &["item", "move", &x, "--to", "in-progress"]);
        }
    }
    let v = w.ok(h, &["item", "override", &x, "--reason", "one more"]);
    assert_eq!(v["itemView"]["status"], "in-progress");
    w.ok(a, &["item", "pushed", &x, &sha(4)]);
    w.ok(a, &["item", "move", &x, "--to", "code-review"]);
    let rep = w.file("review-4.md", b"report\n");
    w.ok(
        b,
        &[
            "review",
            "record",
            &x,
            &rep,
            "--verdict",
            "pass",
            "--head",
            &sha(4),
        ],
    );
    w.ok(a, &["item", "move", &x, "--to", "qa"]);

    // QA runs the approved cases (R5.3).
    let (ca, cb) = ("TC1", "TC2");
    let head = sha(4);
    let run = w.file("run.md", b"ran\n");
    let (pa, fb) = (format!("{ca}=pass"), format!("{cb}=fail:env"));
    let v = w.ok(
        q,
        &[
            "qa", "run", &x, &run, "--head", &head, "--case", &pa, "--case", &fb,
        ],
    );
    // PF24: `--run` takes the run's report attachment id as well as its 0-based index.
    let at = v["itemView"]["qa"]["runs"][0]["attachment"]
        .as_str()
        .unwrap();
    let v = w.ok(
        h,
        &[
            "qa",
            "waive",
            &x,
            "--run",
            at,
            "--case",
            cb,
            "--follow-up",
            &y,
            "--reason",
            "env only",
        ],
    );
    assert_eq!(
        v["itemView"]["qa"]["runs"][0]["cases"][1]["waiver"]["reason"], "env only",
        "{v}"
    );
    // The assignee links the open PR with its push (E8); the move then needs no `--pr`.
    w.ok(a, &["item", "pushed", &x, &head, "--pr", "7"]);
    let v = w.ok(h, &["item", "move", &x, "--to", "pr"]);
    assert_eq!(v["itemView"]["pr"]["number"], 7, "{v}");

    // PR sub-states; `System`-only records are refused with the rule code.
    // R2-12: approval and merge permission wait for CI green on the head; no CI is recorded here.
    for args in [
        &["pr", "verdict", &x, "approved"][..],
        &["pr", "grant-merge", &x],
    ] {
        let o = pernix(&d, &fakes, args, &[]);
        assert_eq!(o.status.code(), Some(10), "{args:?}");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains("CiNotGreen"), "{err}");
    }
    w.ok(h, &["pr", "verdict", &x, "changes"]);
    w.ok(h, &["pr", "revoke-merge", &x]);
    // The assignee asks the daemon to merge (R8.2); another agent may not.
    let v = w.ok(a, &["pr", "merge", &x]);
    assert!(v["itemView"]["pr"]["mergeRequest"].is_object(), "{v}");
    // Human form: the response carries no merge pres (the assignee's Done move is
    // actor-not-allowed), so only the fixed line prints.
    let mut o = Vec::new();
    let body = serde_json::to_vec(&v).expect("json");
    let shape = pernix_cli::out::Shape::MergeRequested;
    pernix_cli::out::human(&mut o, shape, &body, Default::default()).expect("human");
    assert_eq!(
        String::from_utf8(o).expect("utf-8"),
        "merge requested; the daemon merges when ready\n",
        "{v}"
    );
    let out = expect(
        &d,
        &fakes,
        &env_ref(&claim_env(B)),
        &["pr", "merge", &x],
        10,
    );
    assert!(out.is_empty(), "{out}");
    let sys: [Vec<String>; 4] = [
        vec![
            "pr".into(),
            "ci".into(),
            x.clone(),
            "--head".into(),
            sha(4),
            "--ci".into(),
            "green".into(),
        ],
        vec!["pr".into(), "conflict".into(), x.clone(), "off".into()],
        vec!["pr".into(), "merged".into(), x.clone(), sha(4)],
        vec![
            "pr".into(),
            "merge-refused".into(),
            x.clone(),
            "--head".into(),
            sha(4),
            "--message".into(),
            "refused".into(),
        ],
    ];
    for args in &sys {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = pernix(&d, &fakes, &a, &[]);
        assert_eq!(o.status.code(), Some(10), "{a:?}");
        assert!(o.stdout.is_empty());
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.starts_with("rule: "), "{err}");
        let o = pernix(&d, &fakes, &[&["--json"][..], &a].concat(), &[]);
        assert_eq!(o.status.code(), Some(10));
        let v = roundtrip!(
            pernix_model::wire::Error<'_>,
            String::from_utf8(o.stdout).unwrap()
        );
        assert_eq!(v["kind"], "rule");
    }
    w.ok(h, &["item", "end", &x, "--reason", "done"]);
    w.ok(
        h,
        &[
            "item", "cleanup", &x, "--fate", "removed", "--fate", "removed",
        ],
    );

    // Spike: started, report recorded by the assignee, accepted by the human.
    let sp = w.create("spike", "Research");
    w.ok(
        h,
        &[
            "item", "edit", &sp, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(h, &["item", "edit", &sp, "--description-file", &desc]);
    w.ok(h, &["item", "move", &sp, "--to", "planned"]);
    w.ok(
        h,
        &[
            "item",
            "start",
            &sp,
            "--dispatch",
            "ctx_00000000000c",
            "--task",
            "task_00000000000c",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    let found = w.file("spike.md", b"found\n");
    let v = w.ok(a, &["spike", "report", &sp, &found]);
    assert!(v["itemView"]["spike"]["report"].is_string(), "{v}");
    let v = w.ok(
        h,
        &["spike", "accept", &sp, "--no-follow-up", "nothing left"],
    );
    assert_eq!(
        v["itemView"]["spike"]["accepted"]["noFollowUp"], "nothing left",
        "{v}"
    );

    // Every CmdTag form ran (tags from the FORMS table, `item edit` once per group).
    let mut seen: Vec<String> = w
        .done
        .iter()
        .map(|(_, a)| a[..2].join(" "))
        .chain(sys.iter().map(|a| a[..2].join(" ")))
        .collect();
    seen.sort();
    seen.dedup();
    for f in pernix_cli::forms::FORMS.iter().filter(|f| f.tag.is_some()) {
        // `spec event override` needs an escalated coord: its happy path is
        // spec_event.rs::third_reject_exits_escalated (rejection below still runs).
        // `pr grant-merge` needs CI green, which only `System` records (R2-12): its happy path
        // is system.rs::grant_merge_and_approve_after_recorded_green (CI green through fake-gh).
        // `doc decide` needs an open decision, which this walk never makes: its happy path is
        // doc_decide_exit_codes (its rejection is below).
        // `item wait` needs a coordinator on an active item: its happy path is
        // item_wait_exit_codes (its refusals are there too).
        if f.tag == Some(pernix_model::wire::CmdTag::Dag)
            || f.tag == Some(pernix_model::wire::CmdTag::GrantMerge)
            || f.tag == Some(pernix_model::wire::CmdTag::DecideDoc)
            || f.tag == Some(pernix_model::wire::CmdTag::Wait)
        {
            continue;
        }
        let words = f.words[..2].join(" ");
        assert!(seen.contains(&words), "no happy path for {:?}", f.words);
    }

    // One rejection per mutating form: an Abandoned item refuses everything.
    let z = w.create("task", "Gone");
    w.ok(
        h,
        &[
            "item",
            "move",
            &z,
            "--to",
            "abandoned",
            "--reason",
            "dropped",
        ],
    );
    let ids = [x.as_str(), y.as_str(), s.as_str(), sp.as_str()];
    for (env, args) in w.done.iter().filter(|(_, a)| a[1] != "create") {
        let a: Vec<&str> = args
            .iter()
            .map(|s| {
                if ids.contains(&s.as_str()) {
                    z.as_str()
                } else {
                    s.as_str()
                }
            })
            .collect();
        if a[..2] == ["item", "move"] && a.contains(&"abandoned") {
            continue;
        }
        let o = pernix(&d, &fakes, &a, &env_ref(env));
        let code = o.status.code();
        // Resolved from the item read: `z` has no such doc version or QA run (16).
        let by_name =
            a.contains(&"plan.md") || a[..2] == ["doc", "approve"] || a[..2] == ["qa", "waive"];
        let want = if by_name { [10, 16] } else { [10, 10] };
        assert!(
            code.is_some_and(|c| want.contains(&c)),
            "{a:?}: {code:?} {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.stdout.is_empty(), "{a:?}");
    }
    // The skipped `spec event override` form's rejection.
    let a = [
        "spec",
        "event",
        z.as_str(),
        "override",
        "--coord",
        "1",
        "--reason",
        "r",
    ];
    let o = pernix(&d, &fakes, &a, &[]);
    assert_eq!(
        o.status.code(),
        Some(10),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.stdout.is_empty());
    // The skipped `doc decide` form's rejection: an Abandoned item has no open decision.
    let a = [
        "doc",
        "decide",
        z.as_str(),
        "design",
        "--fits",
        "--reason",
        "r",
    ];
    let o = pernix(&d, &fakes, &a, &[]);
    assert_eq!(
        o.status.code(),
        Some(10),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.stdout.is_empty());

    route_forms(&d, &fakes, &w, &x);
}

/// Forms on the non-command routes: happy path, `--json` round trip, one rejection each.
fn route_forms(d: &Daemon, fakes: &Path, w: &Walk<'_>, x: &str) {
    let ok = |args: &[&str]| expect(d, fakes, &[], args, 0);
    let json = |args: &[&str]| ok(&[&["--json"][..], args].concat());
    let fail = |args: &[&str], code: i32| {
        let o = pernix(d, fakes, args, &[]);
        assert_eq!(
            o.status.code(),
            Some(code),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.stdout.is_empty(), "{args:?}");
    };
    let bogus = "it_0000000000";

    assert!(ok(&["help"]).contains("Usage"));
    let status: Value = serde_json::from_str(&json(&["daemon", "status"])).unwrap();
    assert_eq!(status["health"]["app"], "pernix");
    assert_eq!(status["service"], Value::Null);
    let text = ok(&["daemon", "status"]);
    assert!(text.starts_with("pernixd   "), "{text}");
    assert!(text.contains("\nservice   not installed\n"), "{text}");

    let board = roundtrip!(Board<'_>, json(&["item", "list", "--project", "proj"]));
    assert!(board["entries"].as_array().unwrap().len() >= 4);
    assert!(ok(&["item", "list", "--repo", "r1"]).contains(x));
    fail(&["item", "list", "--project", "Bad Project"], 2);
    // `--text`: search, then board filtered to the hits, in both output modes (R2.7).
    let hits = roundtrip!(Board<'_>, json(&["item", "list", "--text", "WALK 2"]));
    let ids: Vec<_> = hits["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [x]);
    let text = ok(&["item", "list", "--project", "proj", "--text", "walk 2"]);
    assert!(text.contains(x), "{text}");
    assert!(!text.contains("Follow-up"), "{text}");
    fail(&["item", "list", "--text", ""], 10);

    let item = roundtrip!(ItemView<'_>, json(&["item", "show", x]));
    assert_eq!(item["id"], x);
    let text = ok(&["item", "show", x]);
    for want in ["History", "Attachments", "plan.md", "Threads", "Moves"] {
        assert!(text.contains(want), "{want}: {text}");
    }
    fail(&["item", "show", bogus], 16);

    // R4.10-11: item path; show changes and restore of an unsealed item refuse with the store code.
    let p = roundtrip!(ItemPath<'_>, json(&["item", "path", x]));
    let dir = p["path"].as_str().unwrap();
    assert!(dir.ends_with(x), "{dir}");
    assert_eq!(ok(&["item", "path", x]), format!("{dir}\n"));
    fail(&["item", "path", bogus], 16);
    fail(&["item", "seal", x], 11);
    fail(&["item", "seal", bogus], 16);
    fail(&["item", "restore", x], 11);
    fail(&["item", "restore", bogus], 16);
    // Q-D1: an agent's restore gets the CLI's own restore text.
    let env = claim_env(A);
    let o = pernix(d, fakes, &["item", "restore", x], &env_ref(&env));
    assert_eq!(o.status.code(), Some(10));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        "rule: only the human may restore a sealed item\n"
    );

    let f = w.file("up.bin", b"\x00\x01bytes");
    let staged = roundtrip!(Staged, json(&["item", "upload", x, &f]));
    assert_eq!(staged["size"], 7);
    assert!(ok(&["item", "upload", x, &f]).contains("sha256:"));
    fail(&["item", "upload", bogus, &f], 16);

    let dl = PathBuf::from(&w.files).join("dl.md");
    let dls = dl.to_str().unwrap();
    ok(&["item", "download", x, "plan.md", "-o", dls]);
    assert_eq!(std::fs::read(&dl).unwrap(), b"one\ntwo\n");
    assert_eq!(ok(&["item", "download", x, "plan.md"]), "one\ntwo\n");
    fail(&["item", "download", x, "nope.md"], 16);
    fail(&["--json", "item", "download", x, "plan.md"], 2);

    roundtrip!(Rendered<'_>, json(&["item", "render", x, "plan.md"]));
    assert!(ok(&["item", "render", x, "plan.md"]).contains("<p>"));
    fail(&["item", "render", bogus, "at_0000000000"], 16);

    roundtrip!(Notes<'_>, json(&["item", "notes", x, "plan.md"]));
    assert!(ok(&["item", "notes", x, "plan.md"]).contains("plan.md:1-2"));
    fail(&["item", "notes", x, "missing.md"], 16);

    let md = w.file("r.md", b"# Hi\n");
    roundtrip!(Rendered<'_>, json(&["render", &md]));
    assert!(ok(&["render", &md]).contains("<h1"));
    fail(&["render", &w.files.join("absent.md").to_string_lossy()], 5);

    let sys = roundtrip!(SystemStatus<'_>, json(&["system"]));
    assert_eq!(sys["repos"][0]["repo"], "r1");
    assert!(ok(&["system"]).contains("repo r1"));

    roundtrip!(PushPolicy<'_>, json(&["repo", "push", "r1", "off"]));
    assert_eq!(ok(&["repo", "push", "r1", "on"]), "r1: push on\n");
    fail(&["repo", "push", "nope", "on"], 16);
    // PF26: sync says what it did, the fetch and the PR/CI reads it made due.
    roundtrip!(RepoSynced<'_>, json(&["repo", "sync", "r1"]));
    assert_eq!(
        ok(&["repo", "sync", "r1"]),
        "r1: fetch queued; no open PR to read\n"
    );
    fail(&["repo", "sync", "nope"], 16);
    assert_eq!(ok(&["orca", "read-now"]), "queued\n");

    roundtrip!(
        LoginBound<'_>,
        json(&["repo", "login", "r1", "--login", "alice"])
    );
    fail(&["repo", "login", "nope", "--login", "alice"], 16);
    roundtrip!(OwnLogins<'_>, json(&["logins", "set", "alice"]));
    assert_eq!(ok(&["logins", "set", "alice"]), "own logins: alice\n");
    fail(&["logins", "set", "-bad-"], 2);

    let tok = roundtrip!(SessionToken<'_>, json(&["open", "--no-browser"]));
    assert!(
        tok["url"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert!(ok(&["open", "--no-browser"]).starts_with("http://127.0.0.1:"));
    roundtrip!(Revoked, json(&["session", "revoke"]));
    assert!(ok(&["session", "revoke"]).starts_with("revoked "));
    assert!(common::calls(fakes).is_empty(), "nothing spawned");

    // Bad CLI token: every route answers `auth` (12) on the same socket.
    let other = d.scratch.root.join("other");
    std::fs::create_dir_all(other.join("run")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        d.data.join("run").join("pernixd.sock"),
        other.join("run").join("pernixd.sock"),
    )
    .unwrap();
    #[cfg(windows)]
    std::fs::copy(
        d.data.join("run").join("pipe"),
        other.join("run").join("pipe"),
    )
    .unwrap();
    std::fs::write(other.join("cli.token"), "0".repeat(64)).unwrap();
    let home = d.scratch.root.join("home");
    for args in [
        &["system"][..],
        &["orca", "read-now"],
        &["session", "revoke"],
        &["open", "--no-browser"],
    ] {
        let o = common::run_pernix(&other, &home, fakes, args, &[], b"");
        assert_eq!(
            o.status.code(),
            Some(12),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.stdout.is_empty());
    }
    // `/healthz` needs no token; no daemon at all is `daemon status`'s rejection.
    let none = d.scratch.root.join("none");
    std::fs::create_dir_all(&none).unwrap();
    let o = common::run_pernix(&none, &home, fakes, &["daemon", "status"], &[], b"");
    assert_eq!(o.status.code(), Some(3));
}

#[test]
fn same_key_replays_without_a_new_event() {
    let (d, fakes) = world("cli-replay", &[]);
    let out = expect(
        &d,
        &fakes,
        &[],
        &[
            "--json",
            "item",
            "create",
            "--type",
            "task",
            "--title",
            "T",
            "--project",
            "proj",
            "--repo",
            "r1",
        ],
        0,
    );
    let id = roundtrip!(Applied<'_>, out)["item"]
        .as_str()
        .unwrap()
        .to_owned();
    let edit = ["--key", "same", "item", "edit", &id, "--title", "T2"];
    let first = expect(&d, &fakes, &[], &edit, 0);
    assert!(!first.contains("(replay)"), "{first}");
    let history = |d: &Daemon| {
        let v: Value =
            serde_json::from_str(&expect(d, &fakes, &[], &["--json", "item", "show", &id], 0))
                .unwrap();
        v["history"].as_array().unwrap().len()
    };
    let n = history(&d);
    let again = expect(&d, &fakes, &[], &edit, 0);
    assert!(again.contains("(replay)"), "{again}");
    assert_eq!(history(&d), n);
}

#[test]
fn composite_rerun_replays_the_done_prefix() {
    let (d, fakes) = world("cli-composite", &[]);
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let (fa, fb) = (files.join("a.md"), files.join("b.md"));
    std::fs::write(&fa, "a\n").unwrap();
    let args = [
        "--key",
        "comp",
        "item",
        "create",
        "--type",
        "task",
        "--title",
        "Composite",
        "--project",
        "proj",
        "--repo",
        "r1",
        "--attach",
        fa.to_str().unwrap(),
        "--attach",
        fb.to_str().unwrap(),
    ];
    let count = |title: &str| {
        let board: Value =
            serde_json::from_str(&expect(&d, &fakes, &[], &["--json", "item", "list"], 0)).unwrap();
        board["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["title"] == title)
            .count()
    };
    // Second file missing: refused before any request, nothing created (R8.2).
    let o = pernix(&d, &fakes, &args, &[]);
    assert_eq!(o.status.code(), Some(5));
    assert!(o.stdout.is_empty());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("b.md"), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
    assert_eq!(count("Composite"), 0);

    // Same key, first attach only: create and attach a apply (keys comp-1, comp-2).
    expect(&d, &fakes, &[], &args[..args.len() - 2], 0);
    std::fs::write(&fb, "b\n").unwrap();
    let mut json = vec!["--json"];
    json.extend_from_slice(&args);
    let v = roundtrip!(Applied<'_>, expect(&d, &fakes, &[], &json, 0));
    assert_eq!(v["replayed"], false, "the second attach applies");
    let names: Vec<&str> = v["itemView"]["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["a.md", "b.md"]);
    // One item only: the create replayed.
    assert_eq!(count("Composite"), 1);
    // Third run: everything replays.
    let human = expect(&d, &fakes, &[], &args, 0);
    assert!(human.contains("(replay)"), "{human}");
}

#[test]
fn inline_body_over_the_limit_is_too_large_before_sending() {
    let (d, fakes) = world("cli-big", &[]);
    // 3-byte chars: 65 538 bytes, over the body limit, in 21 846 UTF-16 units, under the Windows argv limit
    let big = "€".repeat(21_846);
    let o = pernix(
        &d,
        &fakes,
        &[
            "thread",
            "open",
            "it_0000000000",
            "--body",
            &big,
            "--no-reply",
        ],
        &[],
    );
    assert_eq!(
        o.status.code(),
        Some(17),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.stdout.is_empty());
}

/// Head + half the body, then silence (DC4, DC6): exit 3, nothing on stdout, no `-o` file.
#[cfg(unix)]
#[test]
fn stalled_body_through_the_binary() {
    use std::io::{Read as _, Write as _};
    let s = common::support::Scratch::new("cli-stall");
    let data = s.root.join("data");
    std::fs::create_dir_all(data.join("run")).unwrap();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::fs::write(data.join("cli.token"), format!("{nanos:064x}")).unwrap();
    let l = std::os::unix::net::UnixListener::bind(data.join("run").join("pernixd.sock")).unwrap();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let Ok(mut c) = c else { return };
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut n = 0;
                loop {
                    let mut chunk = [0u8; 1024];
                    let Ok(k) = c.read(&mut chunk) else { return };
                    if k == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..k]);
                    while let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        buf.drain(..i + 4);
                        n += 1;
                        let reply = if n == 1 {
                            let b = br#"{"app":"pernix","version":"0","protocol":15,"pid":1,"boot":"7","ui":"ok"}"#;
                            [format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n", b.len()).into_bytes(), b.to_vec()].concat()
                        } else {
                            [b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 4096\r\n\r\n".to_vec(), vec![b'x'; 2048]].concat()
                        };
                        let _ = c.write_all(&reply);
                    }
                }
            });
        }
    });
    let fakes = s.root.join("fakes");
    std::fs::create_dir_all(&fakes).unwrap();
    let home = s.root.join("home");
    let o = common::run_pernix(
        &data,
        &home,
        &fakes,
        &["--timeout", "1", "--json", "item", "show", "it_0123456789"],
        &[],
        b"",
    );
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.stdout.is_empty());
    assert_eq!(String::from_utf8_lossy(&o.stderr), "no answer within 1s\n");
    let p = s.root.join("out.bin");
    let o = common::run_pernix(
        &data,
        &home,
        &fakes,
        &[
            "--timeout",
            "1",
            "item",
            "download",
            "it_0123456789",
            "at_0123456789",
            "-o",
            p.to_str().unwrap(),
        ],
        &[],
        b"",
    );
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.stdout.is_empty());
    assert!(!p.exists());
}

/// R1.7: `--title` reaches the request (trimmed); `item show` prints it on the thread line.
#[test]
fn thread_open_title_flag_and_show_line() {
    let (d, fakes) = world("cli-title", &[]);
    let create = [
        "--json",
        "item",
        "create",
        "--type",
        "task",
        "--title",
        "T",
        "--project",
        "proj",
        "--repo",
        "r1",
    ];
    let x = roundtrip!(Applied<'_>, expect(&d, &fakes, &[], &create, 0))["item"]
        .as_str()
        .unwrap()
        .to_owned();
    let open = |extra: &[&str]| {
        let mut a = vec!["--json", "thread", "open", &x, "--body", "q", "--no-reply"];
        a.extend_from_slice(extra);
        let v = roundtrip!(Applied<'_>, expect(&d, &fakes, &[], &a, 0));
        let t = v["itemView"]["threads"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        (t["id"].as_str().unwrap().to_owned(), t["title"].clone())
    };
    let (titled, title) = open(&["--title", "  Retry budget for flaky CI "]);
    assert_eq!(title, "Retry budget for flaky CI");
    let (plain, title) = open(&[]);
    assert_eq!(title, Value::Null);
    for bad in ["", "   ", &"x".repeat(121), "a\u{7}b"] {
        let o = pernix(
            &d,
            &fakes,
            &[
                "thread",
                "open",
                &x,
                "--body",
                "q",
                "--title",
                bad,
                "--no-reply",
            ],
            &[],
        );
        assert_eq!(o.status.code(), Some(2), "{bad:?}");
        assert!(o.stdout.is_empty());
    }
    let text = expect(&d, &fakes, &[], &["item", "show", &x], 0);
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.contains(&format!("{titled}  open  Retry budget for flaky CI").as_str()),
        "{text}"
    );
    assert!(lines.contains(&format!("{plain}  open").as_str()), "{text}");
}

/// DS11: `thread read` marks the thread read (text and `--json`), `item show` drops `  unread`;
/// an agent gets the human-only text; an unknown `--up-to` post is refused.
#[test]
fn thread_read_command_and_unread_show_line() {
    let (d, fakes) = world("cli-read", &[A]);
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let mut w = Walk {
        d: &d,
        fakes: &fakes,
        files,
        n: 0,
        done: Vec::new(),
    };
    let x = w.create("task", "Reads");
    // Past the read baseline (daemon start on a frozen clock).
    d.clock.advance(1_000);
    let t = w.ok(
        Some(A),
        &["thread", "open", &x, "--body", "question", "--no-reply"],
    );
    let th = id_of(&t, "threads");
    let po = t["itemView"]["threads"][0]["posts"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let show = || expect(&d, &fakes, &[], &["item", "show", &x], 0);
    let text = show();
    assert!(
        text.lines().any(|l| l == format!("{th}  open  unread")),
        "{text}"
    );
    let env = claim_env(A);
    let o = pernix(&d, &fakes, &["thread", "read", &x, &th], &env_ref(&env));
    assert_eq!(o.status.code(), Some(15));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        "bad-request: read marks are kept for the human only\n"
    );
    let o = pernix(
        &d,
        &fakes,
        &["thread", "read", &x, &th, "--up-to", "po_0000000000"],
        &[],
    );
    assert_eq!(o.status.code(), Some(15));
    assert_eq!(
        expect(&d, &fakes, &[], &["thread", "read", &x, &th], 0),
        format!("{th} read up to {po}\n")
    );
    let v = roundtrip!(
        ReadMark,
        expect(
            &d,
            &fakes,
            &[],
            &["--json", "thread", "read", &x, &th, "--up-to", &po],
            0
        )
    );
    assert_eq!(v["upTo"], po.as_str());
    let text = show();
    assert!(text.lines().any(|l| l == format!("{th}  open")), "{text}");
}

/// R3.4: `--findings` reaches the request and the round; out-of-range values are usage errors.
#[test]
fn review_record_findings_flag() {
    let (d, fakes) = world("cli-findings", &[A, B]);
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let mut w = Walk {
        d: &d,
        fakes: &fakes,
        files,
        n: 0,
        done: Vec::new(),
    };
    let (a, b) = (Some(A), Some(B));
    let x = w.create("task", "Findings");
    let desc = w.file("desc.md", b"d");
    w.ok(None, &["item", "edit", &x, "--description-file", &desc]);
    w.ok(
        None,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(None, &["item", "move", &x, "--to", "planned"]);
    let ha = handle(A);
    w.ok(
        None,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000a",
            "--task",
            "task_00000000000a",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    w.ok(a, &["item", "branch", &x, "feat/findings"]);
    w.ok(a, &["item", "pushed", &x, &sha(1)]);
    w.ok(a, &["item", "move", &x, "--to", "code-review"]);
    let rep = w.file("review-1.md", b"report\n");
    let env = claim_env(B);
    for bad in ["-1", "65536", "x"] {
        let args = [
            "review",
            "record",
            &x,
            &rep,
            "--verdict",
            "pass",
            "--head",
            &sha(1),
            "--findings",
            bad,
        ];
        let o = pernix(&d, &fakes, &args, &env_ref(&env));
        assert_eq!(o.status.code(), Some(2), "{bad}");
        assert!(o.stdout.is_empty());
    }
    let args = [
        "review",
        "record",
        &x,
        &rep,
        "--verdict",
        "changes-requested",
        "--head",
        &sha(1),
        "--findings",
        "3",
    ];
    let v = w.ok(b, &args);
    assert_eq!(v["itemView"]["review"]["rounds"][0]["findings"], 3, "{v}");
}

/// R4.2: `item show` ends the Review and QA lines with `cap <n>`.
#[test]
fn item_show_prints_cap() {
    let (d, fakes) = world("cli-cap", &[]);
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let mut w = Walk {
        d: &d,
        fakes: &fakes,
        files,
        n: 0,
        done: Vec::new(),
    };
    let x = w.create("task", "Cap");
    let text = expect(&d, &fakes, &[], &["item", "show", &x], 0);
    // `pernix_rules::ROUND_CAP`; pernix-rules is not a dependency of this crate.
    for head in ["Review  ", "QA  "] {
        let line = text.lines().find(|l| l.starts_with(head)).unwrap();
        assert!(line.ends_with("  cap 3"), "{text}");
    }
}

/// Each Docs row pairs a doc name with that doc's own gate and current attachment. Four docs in
/// four distinct states, so a name shifted onto a neighbour's row fails.
#[test]
fn item_show_docs_pair_each_name_with_its_own_state() {
    let (d, fakes) = world("cli-docs", &[]);
    let mut w = walk(&d, &fakes);
    let x = w.create("spec", "Spec with four docs");
    let upload = |w: &mut Walk<'_>, doc: &str, text: &str| {
        let f = w.file(&format!("{doc}.md"), text.as_bytes());
        w.ok(None, &["doc", "upload", &x, doc, &f]);
    };
    upload(&mut w, "requirements", "# R\n");
    w.ok(None, &["doc", "submit", &x, "requirements"]);
    w.ok(None, &["doc", "approve", &x, "requirements"]);
    upload(&mut w, "design", "# D\n");
    w.ok(None, &["doc", "submit", &x, "design"]);
    upload(&mut w, "test-cases", common::TEST_CASES);
    // tasks: no upload, so it stays missing.

    let json: Value =
        serde_json::from_str(&expect(&d, &fakes, &[], &["--json", "item", "show", &x], 0))
            .expect("json");
    let docs = json["docs"].as_array().expect("docs");
    let gates: Vec<&str> = docs.iter().map(|g| g["gate"].as_str().unwrap()).collect();
    assert_eq!(gates, ["approved", "pending-review", "draft", "missing"]);

    let text = expect(&d, &fakes, &[], &["item", "show", &x], 0);
    let lines: Vec<&str> = text.lines().collect();
    let head = lines.iter().position(|l| *l == "Docs").expect(&text);
    let rows = &lines[head + 1..head + 1 + docs.len()];
    let names = ["requirements", "design", "test-cases", "tasks"];
    let want: Vec<String> = names
        .iter()
        .zip(docs)
        .map(|(n, g)| {
            format!(
                "{n}  {}  {}",
                g["gate"].as_str().unwrap(),
                g["current"].as_str().unwrap_or("-")
            )
        })
        .collect();
    assert_eq!(rows, want.as_slice(), "{text}");
}

/// R5.8: repeatable `--case PATH=VERDICT[:NOTE]` reaches the request in order (note split at
/// the first `:` after the verdict); a bad flag is a usage error.
/// R5.7: `qa cases` and `qa case-review` are gone (unknown verb, exit 2); `qa run` names the
/// approved case ids and refuses others (R5.3).
#[test]
fn qa_runs_approved_case_ids() {
    let (d, fakes) = world("cli-case", &[A, B, D]);
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let mut w = Walk {
        d: &d,
        fakes: &fakes,
        files,
        n: 0,
        done: Vec::new(),
    };
    let (a, b, q) = (Some(A), Some(B), Some(D));
    let x = w.create("task", "Cases");
    let desc = w.file("desc.md", b"d");
    w.ok(None, &["item", "edit", &x, "--description-file", &desc]);
    w.ok(
        None,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(None, &["item", "move", &x, "--to", "planned"]);
    let ha = handle(A);
    w.ok(
        None,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000a",
            "--task",
            "task_00000000000a",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    w.ok(a, &["item", "branch", &x, "feat/cases"]);
    w.ok(a, &["item", "pushed", &x, &sha(1)]);
    w.ok(a, &["item", "move", &x, "--to", "code-review"]);
    let rep = w.file("review-1.md", b"report\n");
    w.ok(
        b,
        &[
            "review",
            "record",
            &x,
            &rep,
            "--verdict",
            "pass",
            "--head",
            &sha(1),
        ],
    );
    w.ok(a, &["item", "move", &x, "--to", "qa"]);
    let env = claim_env(D);
    let f = w.file("cases.md", b"a\n");
    for verb in ["cases", "case-review"] {
        let o = pernix(&d, &fakes, &["qa", verb, &x, &f], &env_ref(&env));
        assert_eq!(o.status.code(), Some(2), "qa {verb}");
        assert!(o.stdout.is_empty());
    }
    let run = w.file("run.md", b"ran\n");
    let s1 = sha(1);
    let o = pernix(
        &d,
        &fakes,
        &["qa", "run", &x, &run, "--head", &s1, "--case", "TC1=pass"],
        &env_ref(&env),
    );
    assert_eq!(o.status.code(), Some(10), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("TC2"), "{err}");
    let args = [
        "qa", "run", &x, &run, "--head", &s1, "--case", "TC1=pass", "--case", "TC2=pass",
    ];
    let v = w.ok(q, &args);
    let names: Vec<_> = v["itemView"]["qa"]["runs"][0]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["case"].clone())
        .collect();
    assert_eq!(names, ["TC1", "TC2"], "{v}");
}

/// R7.6: `item show --json` prints the UI listener's `GET /api/items/{id}` body, for an item
/// carrying a titled thread with an unread post, a round with findings, the caps and a QA
/// run's case results, byte for byte as the CLI listener serves it; the UI body alone adds
/// `autoMergeSetting` (R9.7) and `autoApproveSetting` (p119 R3.6).
#[test]
fn item_show_json_equals_http() {
    let mut d = Daemon::new("cli-show-json");
    d.procs = Some(common::support::outside_peer());
    one_repo(&d, "alice", &[A, B, C, D]);
    let session = seed_session(&d);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&fakes).unwrap();
    std::fs::create_dir_all(&files).unwrap();
    let mut w = Walk {
        d: &d,
        fakes: &fakes,
        files,
        n: 0,
        done: Vec::new(),
    };
    let (a, b, q) = (Some(A), Some(B), Some(D));
    let x = w.create("task", "Parity");
    let desc = w.file("desc.md", b"d");
    w.ok(None, &["item", "edit", &x, "--description-file", &desc]);
    w.ok(
        None,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(None, &["item", "move", &x, "--to", "planned"]);
    let ha = handle(A);
    w.ok(
        None,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000a",
            "--task",
            "task_00000000000a",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    // Past the read baseline (daemon start on a frozen clock): the agent's post is unread.
    d.clock.advance(1_000);
    let title = "Retry budget for flaky CI";
    w.ok(
        a,
        &[
            "thread",
            "open",
            &x,
            "--body",
            "question",
            "--title",
            title,
            "--no-reply",
        ],
    );
    w.ok(a, &["item", "branch", &x, "feat/parity"]);
    w.ok(a, &["item", "pushed", &x, &sha(1)]);
    w.ok(a, &["item", "move", &x, "--to", "code-review"]);
    let rep = w.file("review-1.md", b"report\n");
    let args = [
        "review",
        "record",
        &x,
        &rep,
        "--verdict",
        "pass",
        "--head",
        &sha(1),
        "--findings",
        "2",
    ];
    w.ok(b, &args);
    w.ok(a, &["item", "move", &x, "--to", "qa"]);
    let run = w.file("run.md", b"ran\n");
    let s1 = sha(1);
    let args = [
        "qa",
        "run",
        &x,
        &run,
        "--head",
        &s1,
        "--case",
        "TC1=pass",
        "--case",
        "TC2=fail:env",
    ];
    w.ok(q, &args);

    let cli = expect(&d, &fakes, &[], &["--json", "item", "show", &x], 0);
    let v = roundtrip!(ItemView<'_>, cli);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let r = rt.block_on(human(&d, &session).get(&format!("/api/items/{x}")));
    let mut ui = ok(&r);
    let setting = ui.as_object_mut().unwrap().remove("autoMergeSetting");
    assert_eq!(
        setting,
        Some(serde_json::json!({"own": null, "default": false}))
    );
    // p119 R3.6: a Task carries Auto Approve, so the UI body adds its setting too.
    let setting = ui.as_object_mut().unwrap().remove("autoApproveSetting");
    assert_eq!(
        setting,
        Some(serde_json::json!({"own": null, "default": true}))
    );
    assert_eq!(ui, v);
    let r = rt.block_on(d.cli().get(&format!("/api/items/{x}")));
    assert_eq!(r.status, 200);
    assert_eq!(cli.strip_suffix('\n').unwrap().as_bytes(), &r.body[..]);
    let t = &v["threads"][0];
    assert_eq!(
        (&t["title"], &t["unread"]),
        (&title.into(), &true.into()),
        "{v}"
    );
    assert_eq!(v["review"]["rounds"][0]["findings"], 2, "{v}");
    assert_eq!(v["review"]["cap"], 3, "{v}");
    assert_eq!(v["qa"]["cap"], 3, "{v}");
    let cases = &v["qa"]["runs"][0]["cases"];
    assert_eq!(
        (&cases[0]["case"], &cases[1]["outcome"]),
        (&"TC1".into(), &serde_json::json!({"fail": "env"})),
        "{v}"
    );
    d.stop();
}

/// The `auto-merge` ops of an `Applied` body, as compact JSON (`{"from":..,"to":..}`).
fn auto_merge_ops(v: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let Some(op) = m.get("auto-merge") {
                    out.push(op.to_string());
                }
                m.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&v["events"], &mut out);
    out
}

fn walk<'a>(d: &'a Daemon, fakes: &'a Path) -> Walk<'a> {
    let files = d.scratch.root.join("files");
    std::fs::create_dir_all(&files).unwrap();
    Walk {
        d,
        fakes,
        files,
        n: 0,
        done: Vec::new(),
    }
}

/// R7.3, R9.9: `--auto-merge` bare = on (also before another flag), `on|off` explicit, absent =
/// unset, Spec and Task.
#[test]
fn create_auto_merge_bare_on_off_absent() {
    let (d, fakes) = world("cli-am-create", &[]);
    let mut w = walk(&d, &fakes);
    for ty in ["spec", "task"] {
        let base = [
            "item",
            "create",
            "--type",
            ty,
            "--project",
            "proj",
            "--repo",
            "r1",
        ];
        create_auto_merge_cases(&d, &fakes, &mut w, &base);
    }
}

fn create_auto_merge_cases(d: &Daemon, fakes: &Path, w: &mut Walk<'_>, base: &[&str]) {
    for (flag, want, ops) in [
        (
            &["--auto-merge", "--title", "Bare"][..],
            true,
            &[r#"{"from":null,"to":true}"#][..],
        ),
        (
            &["--title", "Bare last", "--auto-merge"],
            true,
            &[r#"{"from":null,"to":true}"#],
        ),
        (
            &["--auto-merge", "on", "--title", "On"],
            true,
            &[r#"{"from":null,"to":true}"#],
        ),
        (
            &["--auto-merge", "off", "--title", "Off"],
            false,
            &[r#"{"from":null,"to":false}"#],
        ),
        (&["--title", "Absent"], false, &[]),
    ] {
        let mut args = base.to_vec();
        args.extend_from_slice(flag);
        let v = w.ok(None, &args);
        assert_eq!(v["itemView"]["autoMerge"], want, "{base:?} {flag:?}");
        assert!(
            v["itemView"].get("autoMergeSetting").is_none(),
            "{base:?} {flag:?}"
        );
        assert_eq!(auto_merge_ops(&v), ops, "{base:?} {flag:?}");
    }
    let mut bad = base.to_vec();
    bad.extend_from_slice(&["--title", "Bad", "--auto-merge", "maybe"]);
    expect(d, fakes, &[], &bad, 2);
}

/// R7.2, R9.9: `item auto-merge <id> on|off|default` stores on, off and unset, Spec and Task.
#[test]
fn item_auto_merge_tri_state() {
    let (d, fakes) = world("cli-am-item", &[]);
    let mut w = walk(&d, &fakes);
    for ty in ["spec", "task"] {
        let s = w.create(ty, "Tri");
        for (arg, want, op) in [
            ("on", true, r#"{"from":null,"to":true}"#),
            ("off", false, r#"{"from":true,"to":false}"#),
            ("default", false, r#"{"from":false,"to":null}"#),
            ("on", true, r#"{"from":null,"to":true}"#),
        ] {
            let v = w.ok(None, &["item", "auto-merge", &s, arg]);
            assert_eq!(v["itemView"]["autoMerge"], want, "{ty} {arg}");
            assert_eq!(auto_merge_ops(&v), [op], "{ty} {arg}");
        }
        expect(&d, &fakes, &[], &["item", "auto-merge", &s, "maybe"], 2);
    }
}

/// The `name` ops (`auto-approve`, `auto-merge`) of an `Applied` body, as compact JSON.
fn ops_named(v: &Value, name: &str) -> Vec<String> {
    fn walk(v: &Value, name: &str, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                if let Some(op) = m.get(name) {
                    out.push(op.to_string());
                }
                m.values().for_each(|x| walk(x, name, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, name, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&v["events"], name, &mut out);
    out
}

/// auto-approve-default R8.3, R1.1: `--auto-approve <a,b,c>` and `none` store that set or `[]`
/// with an event; absent stores unset (resolves to all three, no event).
#[test]
fn create_auto_approve_value_none_absent() {
    let (d, fakes) = world("cli-aa-create", &[]);
    let mut w = walk(&d, &fakes);
    let base = [
        "item",
        "create",
        "--type",
        "spec",
        "--project",
        "proj",
        "--repo",
        "r1",
    ];
    let all = serde_json::json!(["requirements", "design", "test-cases", "tasks"]);
    for (flag, want, ops) in [
        (
            &["--auto-approve", "design,tasks", "--title", "Two"][..],
            serde_json::json!(["design", "tasks"]),
            &[r#"{"from":null,"to":["design","tasks"]}"#][..],
        ),
        (
            &["--auto-approve", "none", "--title", "None"],
            serde_json::json!([]),
            &[r#"{"from":null,"to":[]}"#],
        ),
        (&["--title", "Absent"], all, &[]),
    ] {
        let mut args = base.to_vec();
        args.extend_from_slice(flag);
        let v = w.ok(None, &args);
        assert_eq!(v["itemView"]["autoApprove"], want, "{flag:?}");
        assert!(
            v["itemView"].get("autoApproveSetting").is_none(),
            "{flag:?}"
        );
        assert_eq!(ops_named(&v, "auto-approve"), ops, "{flag:?}");
    }
    let mut bad = base.to_vec();
    bad.extend_from_slice(&["--title", "Bad", "--auto-approve", "default"]);
    expect(&d, &fakes, &[], &bad, 2);
}

/// R4.1, R13.3, R9.5: `item edit --type spec` stores Auto Approve unset and carries the unset
/// Auto Merge value with no event.
#[test]
fn edit_type_to_spec_stores_unset() {
    let (d, fakes) = world("cli-aa-retype", &[]);
    let mut w = walk(&d, &fakes);
    let x = w.create("task", "Retype");
    let v = w.ok(
        None,
        &["item", "edit", &x, "--type", "spec", "--size", "small"],
    );
    assert_eq!(
        v["itemView"]["autoApprove"],
        serde_json::json!(["requirements", "design", "test-cases", "tasks"])
    );
    assert_eq!(v["itemView"]["autoMerge"], false);
    // p119 R3.6: a Task's own Auto Approve is unset too, so the retype records no change.
    assert!(ops_named(&v, "auto-approve").is_empty());
    assert!(ops_named(&v, "auto-merge").is_empty());
}

/// auto-approve-default R8.2: `item auto-approve <id> <a,b,c>|none|default` stores that set,
/// `[]` or unset.
#[test]
fn item_auto_approve_set_none_default() {
    let (d, fakes) = world("cli-aa-item", &[]);
    let mut w = walk(&d, &fakes);
    let s = w.create("spec", "Tri");
    let all = serde_json::json!(["requirements", "design", "test-cases", "tasks"]);
    for (arg, want, op) in [
        (
            "design",
            serde_json::json!(["design"]),
            r#"{"from":null,"to":["design"]}"#,
        ),
        (
            "none",
            serde_json::json!([]),
            r#"{"from":["design"],"to":[]}"#,
        ),
        ("default", all.clone(), r#"{"from":[],"to":null}"#),
        (
            "requirements,design,test-cases,tasks",
            all,
            r#"{"from":null,"to":["requirements","design","test-cases","tasks"]}"#,
        ),
    ] {
        let v = w.ok(None, &["item", "auto-approve", &s, arg]);
        assert_eq!(v["itemView"]["autoApprove"], want, "{arg}");
        assert_eq!(ops_named(&v, "auto-approve"), [op], "{arg}");
    }
    expect(&d, &fakes, &[], &["item", "auto-approve", &s, "maybe"], 2);
}

/// project-store R11.4, D12: `item show --json` carries the push time of `lastPushed`.
#[test]
fn item_show_json_pushed_at() {
    let (d, fakes) = world("cli-pushed-at", &[A]);
    let mut w = walk(&d, &fakes);
    let x = w.create("task", "Pushed");
    let desc = w.file("desc.md", b"Push it.\n");
    w.ok(None, &["item", "edit", &x, "--description-file", &desc]);
    w.ok(
        None,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(None, &["item", "move", &x, "--to", "planned"]);
    let ha = handle(A);
    w.ok(
        None,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000a",
            "--task",
            "task_00000000000a",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    let shown = || {
        let out = expect(&d, &fakes, &[], &["--json", "item", "show", &x], 0);
        roundtrip!(ItemView<'_>, out)["assignments"][0].clone()
    };
    assert!(shown().get("pushedAt").is_none(), "{}", shown());
    w.ok(Some(A), &["item", "pushed", &x, &sha(1)]);
    let v = shown();
    assert_eq!(v["lastPushed"], sha(1), "{v}");
    assert!(v["pushedAt"].as_i64().is_some_and(|t| t > 0), "{v}");
}

/// R7.4, R7.5, C5: `doc decide` answers an open decision through the command route. Exit 2 for
/// a wrong answer flag, exit 10 for the human, a blank reason and a second answer.
#[test]
fn doc_decide_exit_codes() {
    let (d, fakes) = world("cli-decide", &[A]);
    let mut w = walk(&d, &fakes);
    let (a, e) = (Some(A), claim_env(A));
    let e = env_ref(&e);
    let x = w.create("spec", "Decide docs");
    let desc = w.file("desc.md", b"d");
    w.ok(None, &["item", "edit", &x, "--description-file", &desc]);
    w.ok(
        None,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(None, &["item", "move", &x, "--to", "planned"]);
    let ha = handle(A);
    w.ok(
        None,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000b",
            "--task",
            "task_00000000000b",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    let upload = |w: &mut Walk<'_>, doc: &str, text: &str| {
        let f = w.file(&format!("{doc}-{}.md", text.len()), text.as_bytes());
        w.ok(a, &["doc", "upload", &x, doc, &f]);
        w.ok(a, &["doc", "submit", &x, doc]);
    };
    upload(&mut w, "requirements", "# R\n");
    w.ok(None, &["doc", "approve", &x, "requirements"]);
    upload(&mut w, "design", "# D\n");
    w.ok(None, &["doc", "approve", &x, "design"]);
    // New requirements: the approved design asks for one decision.
    upload(&mut w, "requirements", "# R2\n");
    let (show, list) = printed(&d, &fakes, &x);
    let label = "Design may be outdated";
    let line = format!(
        "{label}: decide with `pernix doc decide {x} design --fits|--matters --reason <text>`"
    );
    assert!(show.lines().any(|l| l == line), "{show}");
    assert!(list.contains(label), "{list}");
    for standing in standings(&d, &fakes, &x) {
        assert_eq!(standing["decisions"], json!(["design"]));
    }

    expect(
        &d,
        &fakes,
        &e,
        &[
            "doc",
            "decide",
            &x,
            "design",
            "--fits",
            "--matters",
            "--reason",
            "r",
        ],
        2,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["doc", "decide", &x, "design", "--reason", "r"],
        2,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["doc", "decide", &x, "design", "--fits", "--reason", " "],
        10,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["doc", "decide", &x, "design", "--fits"],
        10,
    );
    expect(
        &d,
        &fakes,
        &[],
        &["doc", "decide", &x, "design", "--fits", "--reason", "r"],
        10,
    );
    w.ok(
        a,
        &[
            "doc",
            "decide",
            &x,
            "design",
            "--fits",
            "--reason",
            "still fits",
        ],
    );
    expect(
        &d,
        &fakes,
        &e,
        &["doc", "decide", &x, "design", "--fits", "--reason", "r"],
        10,
    );
}

/// quiet-items R5.1, R5.2: the coordinator records a wait while the item is active. Refusals
/// name the rule and exit 10; a time that is not `YYYY-MM-DDTHH:MM:SSZ` is a usage error (2).
/// The daemon's clock is `T0`, 2026-01-01T00:00:00Z (`TestClock`).
#[test]
fn item_wait_exit_codes() {
    let (d, fakes) = world_with("cli-wait", &[A], |d| {
        // The recorded output time is long after `T0`: the agent would work for ever.
        let p = d.fixtures.join("terminal.list.json");
        let text = std::fs::read_to_string(&p).expect("terminals");
        let mut v: Value = serde_json::from_str(&text).expect("json");
        for t in v["terminals"].as_array_mut().expect("rows") {
            t["lastOutputAt"] = json!(T0);
        }
        std::fs::write(&p, v.to_string()).expect("terminals");
    });
    let mut w = walk(&d, &fakes);
    let e = claim_env(A);
    let e = env_ref(&e);
    let x = w.create("spec", "Wait for a test");
    let desc = w.file("desc.md", b"d");
    w.ok(None, &["item", "edit", &x, "--description-file", &desc]);
    w.ok(
        None,
        &[
            "item", "edit", &x, "--agent", "claude", "--model", "opus-5.5",
        ],
    );
    w.ok(None, &["item", "move", &x, "--to", "planned"]);
    let ha = handle(A);
    w.ok(
        None,
        &[
            "item",
            "start",
            &x,
            "--dispatch",
            "ctx_00000000000c",
            "--task",
            "task_00000000000c",
            "--worktree",
            "/wt/a1",
            "--handle",
            &ha,
            "--agent",
            "claude",
            "--model",
            "opus-5.5",
        ],
    );
    let (soon, far, past) = (
        "2026-01-01T01:00:00Z",
        "2026-01-01T05:00:00Z",
        "2025-12-31T23:00:00Z",
    );
    expect(
        &d,
        &fakes,
        &e,
        &["item", "wait", &x, "--for", "", "--until", soon],
        10,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["item", "wait", &x, "--for", "a\nb", "--until", soon],
        10,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["item", "wait", &x, "--for", "foreman", "--until", past],
        10,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["item", "wait", &x, "--for", "foreman", "--until", far],
        10,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["item", "wait", &x, "--for", "foreman", "--until", "15:00"],
        2,
    );
    expect(
        &d,
        &fakes,
        &[],
        &["item", "wait", &x, "--for", "foreman", "--until", soon],
        10,
    );
    expect(
        &d,
        &fakes,
        &e,
        &["item", "wait", &x, "--for", "load test", "--until", soon],
        0,
    );
    let json: Value =
        serde_json::from_str(&expect(&d, &fakes, &[], &["--json", "item", "show", &x], 0))
            .expect("json");
    let history = json["history"].to_string();
    assert!(history.contains("\"waits\""), "{json}");
    assert!(history.contains("load test"), "{json}");
    let board: Value =
        serde_json::from_str(&expect(&d, &fakes, &[], &["--json", "item", "list"], 0))
            .expect("json");
    assert!(board["entries"].to_string().contains(&x), "{board}");
    // The label of a wait needs a coordinator that stands still: 60 s without a sign of life.
    d.clock.advance(120_000);
    let t0 = Instant::now();
    while standings(&d, &fakes, &x)[1]["wait"].is_null() {
        assert!(t0.elapsed() < Duration::from_secs(20), "no wait shown");
        std::thread::sleep(Duration::from_millis(20));
    }
    for standing in standings(&d, &fakes, &x) {
        let wait = json!({"until": T0 + 3_600_000, "what": "load test"});
        assert_eq!(standing["wait"], wait);
    }
    let (show, list) = printed(&d, &fakes, &x);
    // Windows reads no `TZ`: there only the form is checked, not the hour.
    let label = if cfg!(windows) {
        ": load test"
    } else {
        "Waits until 06:30: load test"
    };
    for text in [show, list] {
        assert!(text.contains("Waits until "), "{text}");
        assert!(text.contains(label), "{text}");
        assert!(!text.contains(" UTC"), "{text}");
    }
}

/// `item show <x>` and the line of `x` in `item list`, as text, 5.5 hours east of UTC.
fn printed(d: &Daemon, fakes: &Path, x: &str) -> (String, String) {
    let tz = [("TZ", "XXX-05:30")];
    let list = expect(d, fakes, &tz, &["item", "list"], 0);
    let line = list.lines().find(|l| l.starts_with(x)).expect("list line");
    (
        expect(d, fakes, &tz, &["item", "show", x], 0),
        line.to_owned(),
    )
}

/// The `standing` field of `x` in `--json item show` and `--json item list`.
fn standings(d: &Daemon, fakes: &Path, x: &str) -> [Value; 2] {
    let json = |args: &[&str]| -> Value {
        serde_json::from_str(&expect(d, fakes, &[], args, 0)).expect("json")
    };
    let show = json(&["--json", "item", "show", x]);
    let list = json(&["--json", "item", "list"]);
    let entry = list["entries"]
        .as_array()
        .and_then(|es| es.iter().find(|e| e["id"] == x))
        .expect("board entry");
    [show["standing"].clone(), entry["standing"].clone()]
}
