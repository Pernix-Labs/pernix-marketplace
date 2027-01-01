//! R4 route parity (K14): the daemon's own `ROUTES` (AM2), every `CmdTag`, the `FORMS` table and
//! the clap tree agree. Each failure names the route, tag or command.

use clap::CommandFactory;
use pernix_api::{On, ROUTES};
use pernix_cli::cli::Cli;
use pernix_cli::forms::FORMS;
use pernix_model::wire::CmdTag;

/// UI-only routes and why (R4.3).
const UI_ONLY: [(&str, &str, &str); 7] = [
    ("POST", "/api/session", "UI-only token exchange (P5 R5.7)"),
    (
        "POST",
        "/api/terminal/focus",
        "UI-only terminal focus (p110 RL4)",
    ),
    (
        "GET",
        "/api/items/{id}/description/rendered",
        "UI-only line marks for notes on the description (it_e40e0d153c)",
    ),
    (
        "POST",
        "/api/messages/uploads",
        "UI-only image upload of a foreman message (foreman-messages R3.6)",
    ),
    (
        "POST",
        "/api/messages",
        "UI-only submit of a foreman message (foreman-messages R3.6)",
    ),
    (
        "POST",
        "/api/messages/{id}/answer",
        "UI-only answer to a foreman question (foreman-messages R3.6)",
    ),
    (
        "GET",
        "/api/messages/{id}/images/{n}",
        "UI-only image of a foreman message, shown by the web app (foreman-messages C5)",
    ),
];

/// Routes whose CLI command comes later, with the reason. None now. A route that has a form must
/// not be in this list: `routes_waiting_for_a_command_have_no_form` checks it.
const WAITING: [(&str, &str, &str); 0] = [];

/// Help chat routes whose `pernix chat` command comes later (Help chats 1, task 11 empties it).
const CHAT_ROUTES_WITHOUT_COMMAND: [(&str, &str); 17] = [
    ("GET", "/api/help/me"),
    ("POST", "/api/chats/{id}/reply"),
    ("GET", "/api/help"),
    ("POST", "/api/help/setup"),
    ("GET", "/api/help/agents"),
    ("GET", "/api/chats"),
    ("POST", "/api/chats"),
    ("GET", "/api/chats/search"),
    ("GET", "/api/chats/{id}"),
    ("DELETE", "/api/chats/{id}"),
    ("POST", "/api/chats/{id}/messages"),
    ("POST", "/api/chats/{id}/stop"),
    ("POST", "/api/chats/{id}/again"),
    ("POST", "/api/chats/{id}/archive"),
    ("POST", "/api/chats/{id}/activate"),
    ("PUT", "/api/chats/{id}/agent"),
    ("POST", "/api/chats/{id}/seen"),
];

/// spec-engine R15.5: CLI-only spec forms (words, group).
const LOCAL_SPEC: [(&[&str], Option<&str>); 2] = [
    (&["spec", "validate"], None),
    (&["spec", "render"], Some("phase")),
];

/// Forms that never reach the daemon (R4.4).
const LOCAL_ONLY: [&str; 2] = ["help", "--version"];

#[test]
fn every_cli_route_has_a_form() {
    let missing: Vec<_> = ROUTES
        .iter()
        .filter(|r| r.on != On::Ui)
        .filter(|r| {
            !WAITING
                .iter()
                .any(|(m, p, _)| (*m, *p) == (r.method, r.path))
        })
        .filter(|r| {
            !CHAT_ROUTES_WITHOUT_COMMAND
                .iter()
                .any(|(m, p)| (*m, *p) == (r.method, r.path))
        })
        .filter(|r| !FORMS.iter().any(|f| f.route == Some((r.method, r.path))))
        .map(|r| format!("{} {}", r.method, r.path))
        .collect();
    assert!(
        missing.is_empty(),
        "routes without a pernix command: {missing:?}"
    );
}

#[test]
fn routes_waiting_for_a_command_have_no_form() {
    for (m, p, why) in WAITING {
        assert!(!why.is_empty(), "waiting route {m} {p} has no reason");
        assert!(
            ROUTES
                .iter()
                .any(|r| r.on != On::Ui && (r.method, r.path) == (m, p)),
            "waiting route {m} {p} is not a CLI route"
        );
        assert!(
            !FORMS.iter().any(|f| f.route == Some((m, p))),
            "{m} {p} has a form: take it out of WAITING"
        );
    }
}

#[test]
fn ui_only_routes_are_exactly_the_exemptions() {
    let mut ui: Vec<_> = ROUTES
        .iter()
        .filter(|r| r.on == On::Ui)
        .map(|r| (r.method, r.path))
        .collect();
    ui.sort_unstable();
    let mut want: Vec<_> = UI_ONLY.iter().map(|(m, p, _)| (*m, *p)).collect();
    want.sort_unstable();
    assert_eq!(ui, want, "UI-only routes differ from the R4.3 exemptions");
    for (m, p, why) in UI_ONLY {
        assert!(!why.is_empty(), "exemption {m} {p} has no reason");
        assert!(
            !FORMS.iter().any(|f| f.route == Some((m, p))),
            "exempt route {m} {p} has a form"
        );
    }
}

#[test]
fn watch_forms_on_both_routes() {
    for (group, route) in [
        ("stream", ("GET", "/api/events")),
        ("ack", ("POST", "/api/watch/acks")),
    ] {
        assert!(
            FORMS
                .iter()
                .any(|f| f.words == ["watch"] && f.group == Some(group) && f.route == Some(route)),
            "watch {group} form missing"
        );
    }
}

#[test]
fn stop_route_covered_by_daemon_stop_svc_row() {
    assert_eq!(ROUTES.len(), 101);
    let rows: Vec<_> = FORMS
        .iter()
        .filter(|f| f.route == Some(("POST", "/api/daemon/stop")))
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].words, ["daemon", "stop"]);
    assert!(rows[0].svc, "daemon stop must run the svc stop sequence");
}

/// `item list --text` reaches the search route, then the board (R2.7).
#[test]
fn search_route_is_item_list_text() {
    let rows: Vec<_> = FORMS
        .iter()
        .filter(|f| f.route == Some(("GET", "/api/board/search")))
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (rows[0].words, rows[0].group),
        (&["item", "list"][..], Some("text"))
    );
    let args = ["pernix", "item", "list", "--text", "x"].map(Into::into);
    let cli = pernix_cli::cli::parse(args).expect("parses");
    let plan =
        pernix_cli::build::plan(&cli.cmd, &cli.global, &pernix_cli::Env::default()).expect("plans");
    let paths: Vec<_> = plan
        .steps
        .iter()
        .map(|s| match s {
            pernix_cli::build::Step::Read(r) => r.path,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(paths, ["/api/board/search", "/api/board"]);
}

#[test]
fn daemon_verbs_are_svc_forms() {
    let daemon: Vec<_> = FORMS.iter().filter(|f| f.words[0] == "daemon").collect();
    let mut verbs: Vec<_> = daemon.iter().map(|f| f.words[1]).collect();
    verbs.sort_unstable();
    assert_eq!(
        verbs,
        ["install", "restart", "start", "status", "stop", "uninstall"]
    );
    for f in &daemon {
        assert!(f.svc, "{:?} is not an svc form", f.words);
    }
    assert!(
        FORMS
            .iter()
            .filter(|f| f.svc)
            .all(|f| f.words[0] == "daemon")
    );
    let env = pernix_cli::Env::default();
    for argv in [
        &["daemon", "status"][..],
        &["daemon", "install"],
        &["daemon", "install", "--from", "/scratch/bin"],
        &["daemon", "uninstall"],
        &["daemon", "uninstall", "--purge"],
        &["daemon", "start"],
        &["daemon", "stop"],
        &["daemon", "restart"],
    ] {
        let args = std::iter::once("pernix")
            .chain(argv.iter().copied())
            .map(Into::into);
        let Ok(cli) = pernix_cli::cli::parse(args) else {
            panic!("{argv:?} does not parse");
        };
        assert!(
            pernix_cli::build::plan(&cli.cmd, &cli.global, &env).is_err(),
            "{argv:?} planned as a route call"
        );
    }
}

/// Tags only the CI loop writes (it_a420aa4cb8): no command names them, so no form.
const NO_FORM: [CmdTag; 3] = [
    CmdTag::RecordClosed,
    CmdTag::RecordNudge,
    CmdTag::RecordWaitEnd,
];

#[test]
fn every_tag_in_exactly_one_form() {
    for tag in CmdTag::ALL {
        let rows: Vec<_> = FORMS.iter().filter(|f| f.tag == Some(tag)).collect();
        let want = usize::from(!NO_FORM.contains(&tag));
        assert_eq!(
            rows.len(),
            want,
            "tag {tag:?} has {} forms: {rows:?}",
            rows.len()
        );
    }
    for f in FORMS {
        if let Some(tag) = f.tag {
            let want = if tag == CmdTag::Create {
                ("POST", "/api/items")
            } else {
                ("POST", "/api/items/{id}/commands")
            };
            assert_eq!(
                f.route,
                Some(want),
                "tag {tag:?} form {:?} on the wrong route",
                f.words
            );
        }
    }
}

#[test]
fn every_form_route_is_in_routes() {
    for f in FORMS {
        match f.route {
            Some((m, p)) => assert!(
                ROUTES
                    .iter()
                    .any(|r| r.on != On::Ui && (r.method, r.path) == (m, p)),
                "command {:?} declares {m} {p}, not a CLI route",
                f.words.join(" ")
            ),
            None => assert!(
                f.svc
                    || (f.words.len() == 1 && LOCAL_ONLY.contains(&f.words[0]) && f.tag.is_none())
                    // R12.7: `worker` commands run on Orca and git only, never the daemon.
                    || (f.words[0] == "worker" && f.tag.is_none())
                    // R10.7: the removed copy command is refused without a request.
                    || f.words == ["expert", "copy"]
                    // R15.5: `spec validate` and `spec render --phase` run locally.
                    || LOCAL_SPEC.iter().any(|(w, g)| f.words == *w && f.group == *g),
                "command {:?} has no route and is not local-only",
                f.words.join(" ")
            ),
        }
    }
    for l in LOCAL_ONLY {
        assert!(
            FORMS.iter().any(|f| f.words == [l] && f.route.is_none()),
            "local-only {l} not listed"
        );
    }
}

/// Leaf word paths of the clap tree (`help` subcommands included).
fn leaves(cmd: &clap::Command, path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    let subs: Vec<_> = cmd.get_subcommands().collect();
    // A command whose subcommand is optional (`limit` / `limit set`) is a form of its own.
    if subs.is_empty() || (!path.is_empty() && !cmd.is_subcommand_required_set()) {
        out.push(path.clone());
    }
    for s in subs {
        path.push(s.get_name().to_owned());
        leaves(s, path, out);
        path.pop();
    }
}

#[test]
fn clap_leaves_match_forms() {
    let mut root = Cli::command();
    root.build();
    let mut all = Vec::new();
    leaves(&root, &mut Vec::new(), &mut all);
    let mut seen = Vec::new();
    for leaf in &all {
        let words: Vec<&str> = leaf.iter().map(String::as_str).collect();
        if words.contains(&"help") {
            continue; // clap help at every level (and its mirror tree) = the local-only `help` row
        }
        assert!(
            FORMS.iter().any(|f| f.words == words.as_slice()),
            "command {:?} has no FORMS row",
            words.join(" ")
        );
        seen.push(words.join(" "));
    }
    for f in FORMS.iter().filter(|f| f.route.is_some() || f.svc) {
        let w = f.words.join(" ");
        assert!(seen.contains(&w), "FORMS row {w:?} is no pernix command");
    }
    assert!(
        root.get_subcommands().any(|s| s.get_name() == "help"),
        "clap help subcommand missing"
    );
    assert!(
        !root
            .get_arguments()
            .any(|a| a.get_long() == Some("version")),
        "--version must stay the main.rs fast path"
    );
}

/// R7.5: the mark-read route is one form, `thread read`, planned as one unkeyed POST that
/// fills `{th}`.
#[test]
fn thread_read_route_has_a_form() {
    let route = ("POST", "/api/items/{id}/threads/{th}/read");
    assert!(
        ROUTES
            .iter()
            .any(|r| r.on == On::Both && (r.method, r.path) == route)
    );
    let rows: Vec<_> = FORMS.iter().filter(|f| f.route == Some(route)).collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].words, ["thread", "read"]);
    let env = pernix_cli::Env::default();
    for (extra, body) in [
        (&[][..], "{}"),
        (
            &["--up-to", "po_3f9a01c203"][..],
            r#"{"upTo":"po_3f9a01c203"}"#,
        ),
    ] {
        let args = ["pernix", "thread", "read", "it_3f9a01c201", "th_3f9a01c201"]
            .into_iter()
            .chain(extra.iter().copied())
            .map(Into::into);
        let cli = pernix_cli::cli::parse(args).expect("parses");
        let plan = pernix_cli::build::plan(&cli.cmd, &cli.global, &env).expect("plans");
        assert_eq!(plan.keyed(), 0);
        match plan.steps.as_slice() {
            [pernix_cli::build::Step::Mutate { route: r, body: b }] => {
                assert_eq!((r.method, r.path), route);
                assert_eq!(
                    r.thread.map(|t| t.to_string()).as_deref(),
                    Some("th_3f9a01c201")
                );
                assert_eq!(String::from_utf8_lossy(&b.json), body);
            }
            other => panic!("{other:?}"),
        }
    }
}

/// R4.11: show changes, restore and item path are one form each on their own route.
#[test]
fn seal_and_path_forms() {
    let env = pernix_cli::Env::default();
    for (words, route) in [
        (["item", "seal"], ("GET", "/api/items/{id}/seal")),
        (
            ["item", "restore"],
            ("POST", "/api/items/{id}/seal/restore"),
        ),
        (["item", "path"], ("GET", "/api/items/{id}/path")),
    ] {
        let rows: Vec<_> = FORMS.iter().filter(|f| f.route == Some(route)).collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].words, words);
        let args = ["pernix", words[0], words[1], "it_0000000000"].map(Into::into);
        let cli = pernix_cli::cli::parse(args).expect("parses");
        let plan = pernix_cli::build::plan(&cli.cmd, &cli.global, &env).expect("plans");
        let steps: Vec<_> = plan
            .steps
            .iter()
            .map(|s| match s {
                pernix_cli::build::Step::Read(r) => (r.method, r.path),
                pernix_cli::build::Step::Mutate { route, .. } => (route.method, route.path),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(steps, [route], "{words:?}");
        assert_eq!(plan.keyed(), 0, "{words:?}");
    }
}

/// R2.3, R3.10: the matrix read, the start route and the request commands each have a form.
#[test]
fn assignee_start_forms() {
    for (words, group, route, tag) in [
        (&["agents"][..], None, ("GET", "/api/agents"), None),
        (
            &["item", "start"],
            Some("flow"),
            ("POST", "/api/items/{id}/start"),
            None,
        ),
        (
            &["item", "request-start"],
            None,
            ("POST", "/api/items/{id}/commands"),
            Some(CmdTag::RequestStart),
        ),
        (
            &["item", "cancel-start"],
            None,
            ("POST", "/api/items/{id}/commands"),
            Some(CmdTag::CancelStartRequest),
        ),
    ] {
        let rows: Vec<_> = FORMS
            .iter()
            .filter(|f| f.route == Some(route) && f.tag == tag)
            .collect();
        assert_eq!(rows.len(), 1, "{words:?}: {rows:?}");
        assert_eq!((rows[0].words, rows[0].group), (words, group));
    }
}

/// R13.11, FD14: `limit` reads and `limit set <n>` writes the limit route, one form each.
#[test]
fn limit_forms() {
    let env = pernix_cli::Env::default();
    for (words, route, body) in [
        (&["limit"][..], ("GET", "/api/limit"), None),
        (
            &["limit", "set"],
            ("PUT", "/api/limit"),
            Some(r#"{"inProgressLimit":3}"#),
        ),
    ] {
        assert!(
            ROUTES
                .iter()
                .any(|r| r.on == On::Both && (r.method, r.path) == route)
        );
        let rows: Vec<_> = FORMS.iter().filter(|f| f.route == Some(route)).collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].words, words);
        let args = std::iter::once("pernix")
            .chain(words.iter().copied())
            .chain(body.map(|_| "3"))
            .map(Into::into);
        let cli = pernix_cli::cli::parse(args).expect("parses");
        let plan = pernix_cli::build::plan(&cli.cmd, &cli.global, &env).expect("plans");
        match (plan.steps.as_slice(), body) {
            ([pernix_cli::build::Step::Read(r)], None) => assert_eq!((r.method, r.path), route),
            ([pernix_cli::build::Step::Mutate { route: r, body: b }], Some(want)) => {
                assert_eq!((r.method, r.path), route);
                assert_eq!(String::from_utf8_lossy(&b.json), want);
            }
            other => panic!("{words:?}: {other:?}"),
        }
    }
}

/// spec-engine R15.5: `/dag` and `/dag/spec` each have spec forms; validate, render --phase and
/// `worker *` are local; override is one keyed `Dag` command.
#[test]
fn spec_forms() {
    for (route, words) in [
        (
            ("POST", "/api/items/{id}/dag"),
            vec![
                &["spec", "materialize"][..],
                &["spec", "event", "impl-done"],
                &["spec", "event", "verify-done"],
            ],
        ),
        (
            ("GET", "/api/items/{id}/dag/spec"),
            vec![&["spec", "render"][..]],
        ),
    ] {
        assert!(
            ROUTES
                .iter()
                .any(|r| r.on == On::Cli && (r.method, r.path) == route),
            "{route:?} is no CLI-only route"
        );
        let mut got: Vec<_> = FORMS
            .iter()
            .filter(|f| f.route == Some(route))
            .map(|f| f.words)
            .collect();
        got.sort_unstable();
        let mut want = words;
        want.sort_unstable();
        assert_eq!(got, want, "{route:?}");
    }
    for w in [
        &["spec", "validate"][..],
        &["worker", "dispose"],
        &["worker", "sweep"],
        &["worker", "rm-worktree"],
    ] {
        assert!(
            FORMS.iter().any(|f| f.words == w && f.route.is_none()),
            "{w:?} not local"
        );
    }
    assert!(
        FORMS.iter().any(|f| f.words == ["spec", "render"]
            && f.group == Some("phase")
            && f.route.is_none())
    );
    let rows: Vec<_> = FORMS
        .iter()
        .filter(|f| f.tag == Some(CmdTag::Dag))
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].words, ["spec", "event", "override"]);
    let env = pernix_cli::Env::default();
    let args = [
        "pernix",
        "spec",
        "event",
        "it_0000000000",
        "override",
        "--coord",
        "2.1",
        "--reason",
        "one more",
    ]
    .map(Into::into);
    let cli = pernix_cli::cli::parse(args).expect("parses");
    let plan = pernix_cli::build::plan(&cli.cmd, &cli.global, &env).expect("plans");
    assert_eq!(plan.keyed(), 1);
    match plan.steps.as_slice() {
        [pernix_cli::build::Step::Mutate { route: r, body: b }] => {
            assert_eq!((r.method, r.path), ("POST", "/api/items/{id}/commands"));
            assert_eq!(
                String::from_utf8_lossy(&b.json),
                r#"{"kind":"dag","override":{"coord":"2.1","reason":"one more"}}"#
            );
        }
        other => panic!("{other:?}"),
    }
    // Every other spec form runs outside the request planner.
    for argv in [
        &["spec", "validate", "tasks.md"][..],
        &["spec", "materialize", "it_0000000000"],
        &["spec", "status", "it_0000000000"],
        &[
            "spec",
            "render",
            "--phase",
            "dag",
            "--spec-dir",
            "docs/specs/x",
        ],
    ] {
        let args = std::iter::once("pernix")
            .chain(argv.iter().copied())
            .map(Into::into);
        let cli = pernix_cli::cli::parse(args).expect("parses");
        assert!(
            pernix_cli::build::plan(&cli.cmd, &cli.global, &env).is_err(),
            "{argv:?}"
        );
    }
}

/// project-store R11.1, D9: every project route and `ProjectCommand` kind has its `pernix project`
/// form, and `migrate` reaches the project migrate route; project verbs run outside the planner.
#[test]
fn project_forms_map_routes() {
    let read = ("GET", "/api/project");
    let history = ("GET", "/api/project/history");
    let commands = ("POST", "/api/project/commands");
    let migrate = ("POST", "/api/project/migrate");
    for (route, on) in [
        (read, On::Both),
        (history, On::Both),
        (commands, On::Both),
        (migrate, On::Cli),
    ] {
        assert!(
            ROUTES
                .iter()
                .any(|r| r.on == on && (r.method, r.path) == route),
            "{route:?} not served on {on:?}"
        );
    }
    let rows = |route| {
        let mut v: Vec<_> = FORMS
            .iter()
            .filter(|f| f.route == Some(route))
            .map(|f| (f.words.join(" "), f.group))
            .collect();
        v.sort_unstable();
        v
    };
    let own = |w: &[&str], g: Option<&'static str>| {
        let mut v: Vec<_> = w.iter().map(|w| ((*w).to_owned(), g)).collect();
        v.sort_unstable();
        v
    };
    assert_eq!(
        rows(read),
        own(
            &[
                "project show",
                "project charter",
                "project rulings",
                "project context",
                "project context show",
            ],
            None
        )
    );
    assert_eq!(rows(history), own(&["project history"], None));
    let mut want: Vec<_> = [
        ("project charter edit", "save-charter"),
        ("project ruling add", "add-ruling"),
        ("project ruling retire", "retire-ruling"),
        ("project context add", "add-context"),
        ("project context rm", "remove-context"),
        ("project context note", "add-note"),
        ("project role-agent", "set-role-agent"),
    ]
    .map(|(w, g)| (w.to_owned(), Some(g)))
    .to_vec();
    want.sort_unstable();
    assert_eq!(rows(commands), want);
    assert_eq!(rows(migrate), own(&["migrate"], Some("project")));
    // Each group names a `ProjectCommand` kind.
    for (_, g) in rows(commands) {
        let kind = g.expect("group");
        let body = match kind {
            "save-charter" => format!(r#"{{"kind":"{kind}","base":null,"text":"x"}}"#),
            "add-ruling" => format!(r#"{{"kind":"{kind}","quote":"x"}}"#),
            "add-context" => format!(r#"{{"kind":"{kind}","path":"a","why":"x"}}"#),
            "add-note" => format!(r#"{{"kind":"{kind}","title":"t","text":"x"}}"#),
            "set-role-agent" => format!(r#"{{"kind":"{kind}","role":"qa","entry":null}}"#),
            "add-expert" => {
                format!(r#"{{"kind":"{kind}","name":"n","description":"d","instructions":"p"}}"#)
            }
            "edit-expert" | "rm-expert" => {
                format!(r#"{{"kind":"{kind}","expert":"pe_0000000000"}}"#)
            }
            _ => format!(r#"{{"kind":"{kind}","id":"pe_0000000000"}}"#),
        };
        assert!(
            serde_json::from_str::<pernix_model::wire::ProjectCommand>(&body).is_ok(),
            "{kind} is no ProjectCommand kind"
        );
    }
    let env = pernix_cli::Env::default();
    for argv in [
        &["project", "show"][..],
        &["project", "charter"],
        &["project", "rulings", "--all"],
        &["project", "context"],
        &["project", "history", "--project", "p"],
        &[
            "project", "charter", "edit", "--file", "c.md", "--base", "none",
        ],
        &["project", "ruling", "add", "--quote", "q"],
        &["project", "ruling", "retire", "pe_0000000000"],
        &[
            "project",
            "context",
            "add",
            "--link",
            "https://x",
            "--why",
            "w",
        ],
        &["project", "context", "rm", "pe_0000000000"],
        &["project", "context", "--full"],
        &["project", "context", "show", "pe_0000000000"],
        &[
            "project",
            "context",
            "note",
            "--title",
            "t",
            "--text",
            "x",
            "--machine",
            "m",
            "--replaces",
            "pe_0000000000",
        ],
    ] {
        let args = std::iter::once("pernix")
            .chain(argv.iter().copied())
            .map(Into::into);
        let Ok(cli) = pernix_cli::cli::parse(args) else {
            panic!("{argv:?} does not parse");
        };
        assert!(
            pernix_cli::build::plan(&cli.cmd, &cli.global, &env).is_err(),
            "{argv:?} planned as a route call"
        );
    }
    // `--base` is required on `charter edit` (D9).
    let args = ["pernix", "project", "charter", "edit", "--file", "c.md"].map(Into::into);
    assert!(pernix_cli::cli::parse(args).is_err());
}

/// cards-per-column C6: `settings cards-per-column` reads the cards-per-column route, and
/// `settings cards-per-column <n>` writes it, one form each.
#[test]
fn cards_per_column_forms() {
    let env = pernix_cli::Env::default();
    for (route, body) in [
        (("GET", "/api/settings/cards-per-column"), None),
        (
            ("PUT", "/api/settings/cards-per-column"),
            Some(r#"{"cardsPerColumn":3}"#),
        ),
    ] {
        assert!(
            ROUTES
                .iter()
                .any(|r| r.on == On::Both && (r.method, r.path) == route)
        );
        let rows: Vec<_> = FORMS.iter().filter(|f| f.route == Some(route)).collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].words, ["settings", "cards-per-column"]);
        let args = std::iter::once("pernix")
            .chain(["settings", "cards-per-column"])
            .chain(body.map(|_| "3"))
            .map(Into::into);
        let cli = pernix_cli::cli::parse(args).expect("parses");
        let plan = pernix_cli::build::plan(&cli.cmd, &cli.global, &env).expect("plans");
        match (plan.steps.as_slice(), body) {
            ([pernix_cli::build::Step::Read(r)], None) => assert_eq!((r.method, r.path), route),
            ([pernix_cli::build::Step::Mutate { route: r, body: b }], Some(want)) => {
                assert_eq!((r.method, r.path), route);
                assert_eq!(String::from_utf8_lossy(&b.json), want);
            }
            other => panic!("{body:?}: {other:?}"),
        }
    }
}
