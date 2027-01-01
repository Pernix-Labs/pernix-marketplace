//! `pernix settings auto-merge [on|off]` (auto-merge-default C6, R7.1): reads the default,
//! the human sets it, an agent is refused. The same for `pernix settings auto-approve
//! [on|off]` (auto-approve-default C6, R8.1). `pernix settings listen` and `pernix open --addr`
//! against a daemon whose binds go through `FakeNet` (listen-addresses C11, R5).

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::support::{Daemon, outside_peer, world::one_repo};
use common::{WORKER, WORKTREE, calls, claim_env, env_ref, expect, fm_env, pernix, start_world};
#[cfg(unix)]
use pernix_api::assist::Hook;
use pernix_api::netif::{FakeNet, Iface};
use pernix_model::wire::{AutoApproveDefault, AutoMergeDefault, CardsPerColumn, ListenView};
#[cfg(unix)]
use pernix_store::assist::{Agent, CLAUDE, CODEX};

#[test]
fn settings_auto_merge_read_and_set() {
    let (d, fakes, _orca, _) = start_world("cli-amd");
    let read = ["settings", "auto-merge"];
    assert_eq!(
        expect(&d, &fakes, &[], &read, 0),
        "Auto Merge default: off\n"
    );
    let out = expect(&d, &fakes, &[], &["--json", "settings", "auto-merge"], 0);
    let v = roundtrip!(AutoMergeDefault, out);
    assert_eq!(v, serde_json::json!({"on": false}));

    // Human (no claim) sets it; the text names the CLI as where it changed.
    let on = expect(&d, &fakes, &[], &["settings", "auto-merge", "on"], 0);
    assert!(on.starts_with("Auto Merge default: on (changed "), "{on}");
    assert!(on.ends_with(" from the CLI)\n"), "{on}");
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--json", "settings", "auto-merge", "off"],
        0,
    );
    let v = roundtrip!(AutoMergeDefault, out);
    assert_eq!(
        (&v["on"], &v["changedBy"]),
        (&false.into(), &"cli-human".into())
    );

    // Another agent: human-only refusal, exit 10; not on|off: usage, exit 2. Neither changes it.
    let mut ag = claim_env(WORKER);
    // `start_world` moved the worker terminal into Orca worktree `r1::/wt/one`.
    ag[2].1 = format!("r1::{WORKTREE}");
    expect(
        &d,
        &fakes,
        &env_ref(&ag),
        &["settings", "auto-merge", "on"],
        10,
    );
    expect(&d, &fakes, &[], &["settings", "auto-merge", "yes"], 2);
    let off = expect(&d, &fakes, &env_ref(&ag), &read, 0);
    assert!(
        off.starts_with("Auto Merge default: off (changed "),
        "{off}"
    );
}

#[test]
fn settings_auto_approve_read_and_set() {
    let (d, fakes, _orca, _) = start_world("cli-aad");
    let read = ["settings", "auto-approve"];
    assert_eq!(
        expect(&d, &fakes, &[], &read, 0),
        "Auto Approve default: on\n"
    );
    let out = expect(&d, &fakes, &[], &["--json", "settings", "auto-approve"], 0);
    let v = roundtrip!(AutoApproveDefault, out);
    assert_eq!(v, serde_json::json!({"on": true}));

    let off = expect(&d, &fakes, &[], &["settings", "auto-approve", "off"], 0);
    assert!(
        off.starts_with("Auto Approve default: off (changed "),
        "{off}"
    );
    assert!(off.ends_with(" from the CLI)\n"), "{off}");
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--json", "settings", "auto-approve", "on"],
        0,
    );
    let v = roundtrip!(AutoApproveDefault, out);
    assert_eq!(
        (&v["on"], &v["changedBy"]),
        (&true.into(), &"cli-human".into())
    );

    let mut ag = claim_env(WORKER);
    ag[2].1 = format!("r1::{WORKTREE}");
    expect(
        &d,
        &fakes,
        &env_ref(&ag),
        &["settings", "auto-approve", "off"],
        10,
    );
    expect(&d, &fakes, &[], &["settings", "auto-approve", "yes"], 2);
    let on = expect(&d, &fakes, &env_ref(&ag), &read, 0);
    assert!(on.starts_with("Auto Approve default: on (changed "), "{on}");
    let merge = expect(&d, &fakes, &[], &["settings", "auto-merge"], 0);
    assert_eq!(merge, "Auto Merge default: off\n", "Auto Merge untouched");
}

const TS: &str = "100.101.102.103";
const LAN: &str = "192.168.1.20";

/// Daemon whose interfaces are `en0` LAN and `utun4` Tailscale, every bind on loopback
/// (`FakeNet`), plus a fakes dir holding the browser openers.
fn listen_world(tag: &str) -> (Daemon, PathBuf) {
    let mut d = Daemon::new(tag);
    d.procs = Some(outside_peer());
    one_repo(&d, "alice", &["a1"]);
    let net = Arc::new(FakeNet::default());
    net.set_ifaces(
        [("en0", LAN), ("utun4", TS)]
            .map(|(n, ip)| Iface {
                name: n.into(),
                ip: ip.parse().expect("ip"),
            })
            .to_vec(),
    );
    d.net = Some(net);
    d.start();
    let fakes = d.scratch.root.join("fakes");
    common::fakes(&fakes, &["open", "xdg-open", "rundll32"]);
    (d, fakes)
}

/// Runs `pernix`, asserts exit `code`, returns stderr.
fn stderr(d: &Daemon, fakes: &Path, args: &[&str], code: i32) -> String {
    let o = pernix(d, fakes, args, &[]);
    assert_eq!(o.status.code(), Some(code), "pernix {args:?}");
    String::from_utf8(o.stderr).expect("utf-8 stderr")
}

#[test]
fn settings_listen_show_add_remove() {
    let (d, fakes) = listen_world("cli-listen");
    let port = d.running.as_ref().expect("running").ui_addr.port();
    let lo = format!("127.0.0.1:{port}");
    let none = expect(&d, &fakes, &[], &["settings", "listen"], 0);
    assert_eq!(
        none,
        format!(
            "{lo}  loopback  always on\ncandidates:\n  en0              {LAN}\n  utun4 Tailscale  {TS}\n"
        )
    );

    // Refusals print the daemon's message verbatim, exit 10, and change nothing.
    let err = stderr(&d, &fakes, &["settings", "listen", "add", LAN], 10);
    assert_eq!(
        err,
        "rule: Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read \
         it and take over your session.\n"
    );
    let err = stderr(&d, &fakes, &["settings", "listen", "remove", LAN], 10);
    assert_eq!(err, "rule: This address isn't added.\n");

    expect(&d, &fakes, &[], &["settings", "listen", "add", TS], 0);
    let lan = ["settings", "listen", "add", LAN, "--allow-unencrypted"];
    let added = expect(&d, &fakes, &[], &lan, 0);
    let ts_host = format!("{TS}:{port}");
    let lan_host = format!("{LAN}:{port}");
    let w = ts_host.len().max(lan_host.len()) + 2;
    assert_eq!(
        added,
        format!(
            "{lo:w$}loopback         always on\n\
             {ts_host:w$}utun4 Tailscale  serving\n\
             {lan_host:w$}en0              serving  unencrypted allowed\n"
        )
    );
    assert_eq!(expect(&d, &fakes, &[], &["settings", "listen"], 0), added);

    let out = expect(&d, &fakes, &[], &["--json", "settings", "listen"], 0);
    let v = roundtrip!(ListenView, out);
    assert_eq!(v["loopback"], lo.as_str());
    assert_eq!(v["addrs"][1]["addr"], LAN);
    assert_eq!(v["addrs"][1]["allowUnencrypted"], true);
    assert_eq!(v["candidates"], serde_json::json!([]));

    let left = expect(&d, &fakes, &[], &["settings", "listen", "remove", LAN], 0);
    assert!(!left.contains(&lan_host), "{left}");
    assert!(
        left.ends_with(&format!("candidates:\n  en0  {LAN}\n")),
        "{left}"
    );
}

#[test]
fn open_addr_prints_the_pairing_link_without_a_browser() {
    let (d, fakes) = listen_world("cli-pair");
    let port = d.running.as_ref().expect("running").ui_addr.port();
    let err = stderr(&d, &fakes, &["open", "--addr", TS], 10);
    assert_eq!(
        err,
        "rule: This address isn't serving now, so a phone can't reach it.\n"
    );
    expect(&d, &fakes, &[], &["settings", "listen", "add", TS], 0);
    let out = expect(&d, &fakes, &[], &["open", "--addr", TS], 0);
    let url = out.strip_suffix('\n').expect("one line");
    let link = format!("http://{TS}:{port}/open#t=");
    assert!(url.starts_with(&link) && url.len() > link.len(), "{out}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(calls(&fakes).is_empty(), "open --addr ran a browser opener");
}

/// Foreman #139 F3: an agent can neither add an address nor mint a pairing link: human-only,
/// exit 10, nothing changes.
#[test]
fn listen_add_and_open_addr_refuse_an_agent() {
    let (d, fakes) = listen_world("cli-listen-agent");
    let ag = claim_env("a1");
    let ag = env_ref(&ag);
    let refused = |args: &[&str]| {
        let o = pernix(&d, &fakes, args, &ag);
        assert_eq!(o.status.code(), Some(10), "agent pernix {args:?}");
        let err = String::from_utf8(o.stderr).expect("utf-8 stderr");
        assert!(err.contains("only the human may perform"), "{err}");
        assert!(o.stdout.is_empty(), "{args:?}");
    };
    refused(&["settings", "listen", "add", TS]);
    let none = expect(&d, &fakes, &[], &["settings", "listen"], 0);
    assert!(none.contains(&format!("utun4 Tailscale  {TS}\n")), "{none}");
    // Serving, so only the actor stops the link.
    expect(&d, &fakes, &[], &["settings", "listen", "add", TS], 0);
    refused(&["open", "--addr", TS]);
    assert!(calls(&fakes).is_empty(), "open --addr ran a browser opener");
}

/// `pernix settings cards-per-column [n]` (cards-per-column C6): reads the count, the human sets
/// it, an agent is refused (exit 10), a value outside 1..=99 is a bad request (exit 15). The
/// foreman sets it with the human's words only, and they are read back (foreman-messages C10).
#[test]
fn settings_cards_per_column_read_and_set() {
    let (d, fakes, _orca, _) = start_world("cli-cpc");
    let read = ["settings", "cards-per-column"];
    assert_eq!(expect(&d, &fakes, &[], &read, 0), "Cards per column: 7\n");
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--json", "settings", "cards-per-column"],
        0,
    );
    let v = roundtrip!(CardsPerColumn, out);
    assert_eq!(v, serde_json::json!({"cardsPerColumn": 7}));

    assert_eq!(
        expect(&d, &fakes, &[], &["settings", "cards-per-column", "30"], 0),
        "Cards per column: 30\n"
    );
    let out = expect(
        &d,
        &fakes,
        &[],
        &["--json", "settings", "cards-per-column", "6"],
        0,
    );
    assert_eq!(roundtrip!(CardsPerColumn, out)["cardsPerColumn"], 6);

    let mut ag = claim_env(WORKER);
    ag[2].1 = format!("r1::{WORKTREE}");
    expect(
        &d,
        &fakes,
        &env_ref(&ag),
        &["settings", "cards-per-column", "9"],
        10,
    );
    expect(
        &d,
        &fakes,
        &[],
        &["settings", "cards-per-column", "100"],
        15,
    );
    expect(&d, &fakes, &[], &["settings", "cards-per-column", "0"], 15);
    expect(&d, &fakes, &[], &["settings", "cards-per-column", "x"], 2);
    assert_eq!(
        expect(&d, &fakes, &env_ref(&ag), &read, 0),
        "Cards per column: 6\n",
        "refusals changed nothing"
    );

    let fm = fm_env(&d, None);
    let set = ["settings", "cards-per-column", "9"];
    expect(&d, &fakes, &env_ref(&fm), &set, 10);
    assert_eq!(
        expect(&d, &fakes, &env_ref(&fm), &read, 0),
        "Cards per column: 6\n"
    );
    let quoted = [&set[..], &["--quote", "Nine cards."]].concat();
    expect(&d, &fakes, &env_ref(&fm), &quoted, 0);
    let out = expect(&d, &fakes, &[], &read, 0);
    assert!(
        out.starts_with("Cards per column: 9\nchanged on the human's word:\n9  set "),
        "{out}"
    );
    assert!(out.ends_with("  quote \"Nine cards.\"\n"), "{out}");
}

/// Fake claude signed in and fake codex signed out, as the daemon's test hook (assist-agent D8).
#[cfg(unix)]
fn fake_agents(d: &Daemon) {
    use std::os::unix::fs::PermissionsExt;
    let mut agents = Vec::new();
    for (spec, script) in [
        (
            &CLAUDE,
            "#!/bin/sh\nprintf '%s\\n' '{\"loggedIn\": true}'\n",
        ),
        (&CODEX, "#!/bin/sh\necho 'Not logged in'\nexit 1\n"),
    ] {
        let dir = d.scratch.root.join(spec.name);
        std::fs::create_dir_all(&dir).expect("agent dir");
        let exe = dir.join(spec.name);
        std::fs::write(&exe, script).expect("fake agent");
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).expect("mode");
        agents.push(Agent {
            spec,
            exe,
            env: Vec::new(),
        });
    }
    let (done, _) = std::sync::mpsc::channel();
    d.running.as_ref().expect("running").assist_hook(Hook {
        agents,
        limit: None,
        done,
    });
}

/// Form help (assist-agent C9-C10, R3.4, R4.1-R4.4): no flag reads both routes, a human sets or
/// unsets the agent, the foreman needs its quote, and a signed-out agent gets its second line. The
/// hidden `ai-help` name is the same command.
#[cfg(unix)]
#[test]
fn settings_ai_help_read_set_and_unset() {
    let (d, fakes, _orca, _) = start_world("cli-ai-help");
    fake_agents(&d);
    let read = ["settings", "form-help"];
    let default = "Form help: claude, haiku, effort low (built-in default)\n";
    assert_eq!(expect(&d, &fakes, &[], &read, 0), default);
    assert_eq!(
        expect(&d, &fakes, &[], &["settings", "ai-help"], 0),
        default
    );
    let out = expect(&d, &fakes, &[], &["--json", "settings", "form-help"], 0);
    let v: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(v["state"], "ok", "{v}");
    assert_eq!(v["builtIn"]["agent"], "claude", "{v}");

    let set = expect(
        &d,
        &fakes,
        &[],
        &["settings", "form-help", "--agent", "codex"],
        0,
    );
    assert_eq!(set, "Form help: codex (set for all of Pernix)\n");
    assert_eq!(
        expect(&d, &fakes, &[], &read, 0),
        "Form help: codex (set for all of Pernix)\n\
         Can't run: codex is signed out on this computer\n"
    );

    let fm = fm_env(&d, None);
    expect(
        &d,
        &fakes,
        &env_ref(&fm),
        &["settings", "form-help", "--unset"],
        10,
    );
    let quoted = [
        "settings",
        "form-help",
        "--unset",
        "--quote",
        "Back to the default.",
    ];
    expect(&d, &fakes, &env_ref(&fm), &quoted, 0);
    assert_eq!(expect(&d, &fakes, &[], &read, 0), default);

    // Usage: `--quote` without a change, `--model` without `--agent`, `--agent` with `--unset`.
    expect(
        &d,
        &fakes,
        &[],
        &["settings", "form-help", "--quote", "x"],
        2,
    );
    expect(
        &d,
        &fakes,
        &[],
        &["settings", "form-help", "--model", "haiku"],
        2,
    );
    expect(
        &d,
        &fakes,
        &[],
        &["settings", "form-help", "--agent", "claude", "--unset"],
        2,
    );
}

/// Help chats (Help chats 1, R12.2, R12.10): the own setting reads, sets and unsets with its
/// default `claude, opus, effort medium`; the foreman without its quote is refused.
#[cfg(unix)]
#[test]
fn settings_help_chats_read_set_and_unset() {
    let (d, fakes, _orca, _) = start_world("cli-help-chats");
    fake_agents(&d);
    let read = ["settings", "help-chats"];
    let default = "Help chats: claude, opus, effort medium (built-in default)\n";
    assert_eq!(expect(&d, &fakes, &[], &read, 0), default);
    let set = expect(
        &d,
        &fakes,
        &[],
        &["settings", "help-chats", "--agent", "opencode"],
        0,
    );
    assert_eq!(set, "Help chats: opencode (set for all of Pernix)\n");
    assert_eq!(
        expect(&d, &fakes, &[], &read, 0),
        "Help chats: opencode (set for all of Pernix)\n"
    );
    assert_eq!(
        expect(&d, &fakes, &[], &["settings", "form-help"], 0),
        "Form help: claude, haiku, effort low (built-in default)\n"
    );

    let fm = fm_env(&d, None);
    expect(
        &d,
        &fakes,
        &env_ref(&fm),
        &["settings", "help-chats", "--unset"],
        10,
    );
    let quoted = [
        "settings",
        "help-chats",
        "--unset",
        "--quote",
        "Back to the default.",
    ];
    expect(&d, &fakes, &env_ref(&fm), &quoted, 0);
    assert_eq!(expect(&d, &fakes, &[], &read, 0), default);
}
