//! Role check and launch command against the fake agents and the fake Orca.

mod common;

use std::path::Path;

use common::support::Scratch;
use pernix_cli::Env;
use pernix_cli::role::{Role, RoleError, RoleLaunch, check_role, launch_command};
use pernix_orca::fake::FakeRuntime;
use serde_json::json;

const ROLE: Role = Role::Architect;

#[test]
fn check_asks_the_agent_in_the_target_worktree() {
    let s = Scratch::new("role-check");
    let bin = s.root.join("fakes");
    common::fakes(&bin, &["claude", "opencode", "agy"]);
    let wt = s.root.join("wt");
    let plugin = s.root.join("plugin");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::create_dir_all(plugin.join("agents")).unwrap();
    let env = Env {
        path: Some(bin.clone().into_os_string()),
        ..Env::default()
    };
    let check = |agent: &str| check_role(ROLE, agent, &wt, &env);
    let answer = |agent: &str, code: u8, out: &str| {
        let argv = if agent == "opencode" {
            "debug agents --standalone"
        } else {
            "plugin list --json"
        };
        let rule = format!("{argv}\t{code}\t{out}\n");
        std::fs::write(bin.join(format!("{agent}.script")), rule).unwrap();
    };
    let claude = |enabled: bool| {
        json!([
            { "id": "other@x", "enabled": true, "installPath": "/nowhere" },
            { "id": "pernix@pernix-labs", "enabled": enabled, "installPath": plugin },
        ])
        .to_string()
    };
    let agy = json!([{ "name": "pernix", "enabled": true, "path": plugin }]).to_string();
    let opencode = |id: &str, mode: &str| {
        json!([
            { "id": "build", "mode": "primary", "hidden": false },
            { "id": id, "mode": mode, "hidden": false, "system": common::role_text("architect") },
        ])
        .to_string()
    };
    let missing = |agent| Err(RoleError::Missing { role: ROLE, agent });

    // The plugin is there, this role is not: the state until the role definitions ship.
    answer("claude", 0, &claude(true));
    answer("agy", 0, &agy);
    answer("opencode", 0, &opencode("pernix-foreman", "primary"));
    for agent in ["claude", "agy", "opencode"] {
        assert_eq!(check(agent), missing(agent));
    }
    assert_eq!(
        check("claude").unwrap_err().to_string(),
        "role pernix-architect is not installed for claude: \
         run /plugin install pernix@pernix-labs in Claude Code"
    );
    assert_eq!(
        check("opencode").unwrap_err().to_string(),
        "role pernix-architect is not installed for opencode: \
         run sh scripts/install.sh from a clone of Pernix-Labs/pernix-marketplace"
    );

    std::fs::write(plugin.join("agents/pernix-architect.md"), "").unwrap();
    answer("opencode", 0, &opencode("pernix-architect", "primary"));
    for agent in ["claude", "antigravity", "opencode"] {
        assert_eq!(check(agent), Ok(()), "{agent}");
    }
    let wt = wt.canonicalize().unwrap();
    for call in common::calls(&bin) {
        let cwd = Path::new(call["cwd"].as_str().unwrap());
        assert_eq!(cwd.canonicalize().unwrap(), wt, "{call}");
    }

    // Installed but not usable as the session's agent.
    answer("claude", 0, &claude(false));
    answer("opencode", 0, &opencode("pernix-architect", "subagent"));
    for agent in ["claude", "opencode"] {
        assert_eq!(check(agent), missing(agent));
    }

    // The check failed: never reported as a missing role.
    answer(
        "claude",
        0,
        r#"[{"id":"pernix@pernix-labs","enabled":true}]"#,
    );
    answer("agy", 1, "");
    answer("opencode", 0, "[]");
    for agent in ["claude", "agy", "opencode"] {
        let got = check(agent);
        assert!(matches!(got, Err(RoleError::Check { .. })), "{got:?}");
    }
    let got = check_role(ROLE, "opencode", &wt, &Env::default());
    assert_eq!(
        got.unwrap_err().to_string(),
        "could not check the roles of opencode: opencode not on PATH"
    );
}

#[test]
fn command_takes_the_permission_choice_from_orca() {
    let s = Scratch::new("role-launch");
    let settings = json!({ "settings": { "agentPermission": {
        "default": "full-access", "overrides": { "claude": "accept-edits" },
    }}});
    std::fs::write(
        s.root.join("settings.getAgentLaunch.json"),
        settings.to_string(),
    )
    .unwrap();
    let fake = FakeRuntime::start(&s.root);
    let cfg = pernix_orca::Config {
        user_data_dir: Some(fake.user_data_dir().to_owned()),
        ..pernix_orca::Config::default()
    };
    let cmd = |agent| {
        let l = RoleLaunch {
            role: ROLE,
            agent,
            model: Some("m-1"),
            effort: None,
        };
        launch_command(&l, Some(&cfg)).unwrap()
    };
    assert_eq!(
        cmd("claude"),
        "claude --agent pernix:pernix-architect --model m-1 --permission-mode acceptEdits"
    );
    // The override table holds Orca's id, `antigravity`.
    assert_eq!(
        cmd("agy"),
        "agy --agent pernix-architect --model m-1 --dangerously-skip-permissions"
    );
    let calls = fake.calls();
    assert_eq!(calls.len(), 2, "one read per command");
    assert!(calls.iter().all(|(m, _)| &**m == "settings.getAgentLaunch"));
    fake.stop();
    assert_eq!(
        cmd("claude"),
        "claude --agent pernix:pernix-architect --model m-1 --permission-mode auto"
    );
}

/// A project that replaces the role, or a role of another Pernix version: refused, never a pass.
#[test]
fn replaced_role_is_refused() {
    let s = Scratch::new("role-replaced");
    let bin = s.root.join("fakes");
    common::fakes(&bin, &["opencode", "agy"]);
    let wt = s.root.join("wt");
    let plugin = s.root.join("plugin");
    std::fs::create_dir_all(plugin.join("agents")).unwrap();
    std::fs::write(plugin.join("agents/pernix-architect.md"), "").unwrap();
    std::fs::create_dir_all(wt.join(".agents/agents")).unwrap();
    let env = Env {
        path: Some(bin.clone().into_os_string()),
        ..Env::default()
    };
    let check = |agent: &str| check_role(ROLE, agent, &wt, &env);
    let opencode = |row: serde_json::Value| {
        let rule = format!("debug agents --standalone\t0\t{}\n", json!([row]));
        std::fs::write(bin.join("opencode.script"), rule).unwrap();
    };
    let replaced = |agent| Err(RoleError::Replaced { role: ROLE, agent });

    // The same text with CRLF and without its last newline is the role.
    let text = common::role_text("architect");
    let crlf = text.trim_end().replace('\n', "\r\n");
    opencode(json!({ "id": "pernix-architect", "mode": "primary", "system": crlf }));
    assert_eq!(check("opencode"), Ok(()));
    opencode(json!({ "id": "pernix-architect", "mode": "primary", "system": "Mine." }));
    assert_eq!(check("opencode"), replaced("opencode"));
    assert_eq!(
        check("opencode").unwrap_err().to_string(),
        "role pernix-architect of opencode is not the one of this Pernix version: \
         a project file or opencode.json replaces it, or it is installed from another Pernix version; \
         remove that pernix-architect from the project, \
         or run sh scripts/install.sh from a clone of this Pernix version"
    );
    opencode(json!({ "id": "pernix-architect", "mode": "subagent", "system": "Mine." }));
    assert_eq!(check("opencode"), replaced("opencode"));
    opencode(json!({ "id": "pernix-architect", "mode": "primary" }));
    assert!(matches!(check("opencode"), Err(RoleError::Check { .. })));

    let agy = json!([{ "name": "pernix", "enabled": true, "path": plugin }]);
    std::fs::write(
        bin.join("agy.script"),
        format!("plugin list --json\t0\t{agy}\n"),
    )
    .unwrap();
    assert_eq!(check("agy"), Ok(()));
    let file = wt.join(".agents/agents/pernix-architect.md");
    // A link counts as the file, even when it points nowhere.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(s.root.join("nowhere"), &file).unwrap();
        assert_eq!(check("agy"), replaced("agy"));
        std::fs::remove_file(&file).unwrap();
    }
    std::fs::write(&file, "Mine.\n").unwrap();
    assert_eq!(check("agy"), replaced("agy"));
    assert_eq!(
        check("agy").unwrap_err().to_string(),
        "role pernix-architect of agy may be replaced by .agents/agents/pernix-architect.md \
         of this project: remove or rename that file"
    );
}
