//! The fixed start command of each Help agent (R2.9, R4.1, R4.2, R5.1, R6.9). Only this module
//! builds one; a chat's text, the person's words and the instructions never reach it. Its inputs
//! are the model, the effort and the folders the service already holds.

use pernix_model::shell::{ShellRefused, shell_word};

use crate::start_values::{ValueError, check_values, opencode_model};

/// What a Help agent may run in its terminal. Each entry is the rule `pernix <entry>`. No entry
/// allows every pernix command; `* --help` allows only help texts. Entries without ` *` take no
/// arguments.
pub const HELP_COMMANDS: &[&str] = &[
    "chat reply *",
    "chat list *",
    "chat read *",
    "chat search *",
    "item list *",
    "item show *",
    "item notes *",
    "item path *",
    "project show *",
    "project charter --project *",
    "project context --project *",
    "project rulings *",
    "project history *",
    "expert list *",
    "expert show *",
    "expert log *",
    "message list *",
    "message show *",
    "agents",
    "system",
    "daemon status",
    "--help",
    "* --help",
];

/// An entry only saves a question; a longer call with `--help` does not matter, the service refuses every change by Help.
pub const ANTIGRAVITY_HELP: &[&str] = &[
    "chat --help",
    "chat activate --help",
    "chat again --help",
    "chat agent --help",
    "chat archive --help",
    "chat delete --help",
    "chat new --help",
    "chat send --help",
    "chat setup --help",
    "chat stop --help",
    "daemon --help",
    "daemon install --help",
    "daemon restart --help",
    "daemon start --help",
    "daemon stop --help",
    "daemon uninstall --help",
    "doc --help",
    "doc approve --help",
    "doc decide --help",
    "doc submit --help",
    "doc upload --help",
    "expert --help",
    "expert add --help",
    "expert ask --help",
    "expert assign --help",
    "expert change --help",
    "expert draft --help",
    "expert edit --help",
    "expert rm --help",
    "expert stop --help",
    "expert unassign --help",
    "expert verify --help",
    "expert wait --help",
    "item --help",
    "item attach --help",
    "item auto-approve --help",
    "item auto-merge --help",
    "item branch --help",
    "item cancel-start --help",
    "item cleanup --help",
    "item create --help",
    "item dep --help",
    "item dep add --help",
    "item dep rm --help",
    "item dispatched --help",
    "item download --help",
    "item edit --help",
    "item end --help",
    "item move --help",
    "item note --help",
    "item override --help",
    "item pause --help",
    "item pushed --help",
    "item qa --help",
    "item render --help",
    "item request-changes --help",
    "item request-start --help",
    "item restore --help",
    "item resume --help",
    "item role-agent --help",
    "item ruling --help",
    "item seal --help",
    "item skips --help",
    "item start --help",
    "item upload --help",
    "item wait --help",
    "limit --help",
    "limit set --help",
    "logins --help",
    "logins set --help",
    "message --help",
    "message ask --help",
    "message finish --help",
    "migrate --help",
    "open --help",
    "pr --help",
    "pr ci --help",
    "pr conflict --help",
    "pr grant-merge --help",
    "pr merge --help",
    "pr merge-refused --help",
    "pr merged --help",
    "pr revoke-merge --help",
    "pr verdict --help",
    "project --help",
    "project charter --help",
    "project charter edit --help",
    "project context --help",
    "project context add --help",
    "project context note --help",
    "project context rm --help",
    "project context show --help",
    "project pause --help",
    "project resume --help",
    "project role-agent --help",
    "project ruling --help",
    "project ruling add --help",
    "project ruling retire --help",
    "qa --help",
    "qa run --help",
    "qa waive --help",
    "render --help",
    "repo --help",
    "repo login --help",
    "repo push --help",
    "repo sync --help",
    "review --help",
    "review record --help",
    "role --help",
    "role start --help",
    "session --help",
    "session revoke --help",
    "settings --help",
    "settings auto-approve --help",
    "settings auto-merge --help",
    "settings cards-per-column --help",
    "settings form-help --help",
    "settings help-chats --help",
    "settings listen --help",
    "settings models --help",
    "settings role-agent --help",
    "settings role-agents --help",
    "spec --help",
    "spec event --help",
    "spec event impl-done --help",
    "spec event override --help",
    "spec event verify-done --help",
    "spec materialize --help",
    "spec render --help",
    "spec status --help",
    "spec validate --help",
    "spike --help",
    "spike accept --help",
    "spike report --help",
    "thread --help",
    "thread open --help",
    "thread read --help",
    "thread reopen --help",
    "thread reply --help",
    "thread resolve --help",
    "watch --help",
    "worker --help",
    "worker dispose --help",
    "worker rm-worktree --help",
    "worker sweep --help",
];

/// The start command of a help terminal, as one line for the terminal to type. No public
/// constructor: only [`help_command`] builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpCommand(String);

impl HelpCommand {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpStartError {
    /// The Codex gate refused the start; the text is the gate's.
    Refused(&'static str),
    /// No Help agent of this name.
    Agent,
    /// A model or effort the agent would misread.
    Value(ValueError),
    /// A value that needs quoting, on Windows.
    Shell,
}

impl From<ValueError> for HelpStartError {
    fn from(e: ValueError) -> Self {
        HelpStartError::Value(e)
    }
}

impl From<ShellRefused> for HelpStartError {
    fn from(_: ShellRefused) -> Self {
        HelpStartError::Shell
    }
}

/// The one place with the Codex rule (R5.1). Help starts no Codex until the later check says so.
pub fn codex_gate() -> Result<(), &'static str> {
    Err("Can't use Pernix yet")
}

/// The start command of Help agent `agent` (`claude`, `opencode` or `antigravity`) with `model`,
/// `effort` and the read-only `folders`, which only Antigravity needs.
pub fn help_command(
    agent: &str,
    model: Option<&str>,
    effort: Option<&str>,
    folders: &[&str],
) -> Result<HelpCommand, HelpStartError> {
    let windows = cfg!(windows);
    if agent == "codex" {
        codex_gate().map_err(HelpStartError::Refused)?;
    }
    check_values(model, effort)?;
    let text = match agent {
        "claude" => claude(model, effort, windows)?,
        "opencode" => opencode(model, effort, windows)?,
        "antigravity" => antigravity(model, effort, folders, windows)?,
        _ => return Err(HelpStartError::Agent),
    };
    Ok(HelpCommand(text))
}

/// ` --model <m> --effort <e>`, each value as one shell word.
fn flags(
    model: Option<&str>,
    effort: Option<&str>,
    windows: bool,
) -> Result<String, HelpStartError> {
    let mut out = String::new();
    for (flag, value) in [(" --model ", model), (" --effort ", effort)] {
        if let Some(v) = value {
            out.push_str(flag);
            out.push_str(&shell_word(v, windows)?);
        }
    }
    Ok(out)
}

/// A JSON string. Only `\` and `"` need an escape here: the values are refused before when they
/// hold a control character.
fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', r"\\").replace('"', r#"\""#))
}

fn claude(
    model: Option<&str>,
    effort: Option<&str>,
    windows: bool,
) -> Result<String, HelpStartError> {
    let rules: Vec<String> = HELP_COMMANDS
        .iter()
        .map(|r| format!(" 'Bash(pernix {r})'"))
        .collect();
    let rules = rules.concat();
    let models = flags(model, effort, windows)?;
    Ok(format!(
        "claude --permission-mode dontAsk --allowedTools 'Read' 'Grep' 'Glob'{rules}{models}; exit"
    ))
}

fn opencode(
    model: Option<&str>,
    effort: Option<&str>,
    windows: bool,
) -> Result<String, HelpStartError> {
    let mut rules = vec![
        r#"{"action":"edit","resource":"*","effect":"deny"}"#.to_owned(),
        r#"{"action":"shell","resource":"*","effect":"deny"}"#.to_owned(),
    ];
    rules.extend(HELP_COMMANDS.iter().map(|r| {
        let resource = json_str(&format!("pernix {r}"));
        format!(r#"{{"action":"shell","resource":{resource},"effect":"allow"}}"#)
    }));
    let rules = rules.join(",");
    let model = match opencode_model(model, effort)? {
        Some(m) => format!(r#""model":{},"#, json_str(&m)),
        None => String::new(),
    };
    let config = format!(r#"{{"agents":{{"build":{{{model}"permissions":[{rules}]}}}}}}"#);
    let config = shell_word(&config, windows)?;
    Ok(format!(
        "OPENCODE_CONFIG_CONTENT={config} opencode --standalone; exit"
    ))
}

fn antigravity(
    model: Option<&str>,
    effort: Option<&str>,
    folders: &[&str],
    windows: bool,
) -> Result<String, HelpStartError> {
    let mut allow: Vec<String> = HELP_COMMANDS
        .iter()
        .filter(|&&r| r != "* --help")
        .map(|&r| {
            json_str(&format!(
                "command(pernix {})",
                r.strip_suffix(" *").unwrap_or(r)
            ))
        })
        .collect();
    allow.extend(
        ANTIGRAVITY_HELP
            .iter()
            .map(|r| json_str(&format!("command(pernix {r})"))),
    );
    // A folder with a control character would end the typed line: it is left out.
    allow.extend(
        folders
            .iter()
            .filter(|f| !f.chars().any(char::is_control))
            .map(|f| json_str(&format!("read_file({f})"))),
    );
    // Without the deny list Antigravity asks the person for these commands. With it, it refuses
    // them and goes on with its file tools (tried on the real program).
    let deny = [
        "ls", "rg", "grep", "cat", "find", "head", "tail", "sed", "git",
    ]
    .map(|c| json_str(&format!("command({c})")));
    let settings = format!(
        r#"{{"permissions":{{"deny":[{}],"allow":[{}]}}}}"#,
        deny.join(","),
        allow.join(",")
    );
    let settings = shell_word(&settings, windows)?;
    let models = flags(model, effort, windows)?;
    Ok(format!(
        "agy --mode accept-edits --settings {settings}{models}; exit"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Check C2 by hand: the commands without `; exit`, so the terminal stays open.
    #[test]
    #[ignore = "prints the start commands for check C2"]
    fn print_help_commands() {
        for agent in ["claude", "opencode", "antigravity"] {
            if let Ok(cmd) =
                help_command(agent, Some("opus"), Some("high"), &["/p/repo", "/p/other"])
            {
                println!("{}", cmd.as_str().trim_end_matches("; exit"));
            }
        }
    }

    #[test]
    fn claude_text_is_exact() {
        let cmd = help_command("claude", None, None, &[]).expect("claude");
        assert_eq!(
            cmd.as_str(),
            "claude --permission-mode dontAsk --allowedTools 'Read' 'Grep' 'Glob' \
             'Bash(pernix chat reply *)' 'Bash(pernix chat list *)' 'Bash(pernix chat read *)' \
             'Bash(pernix chat search *)' 'Bash(pernix item list *)' 'Bash(pernix item show *)' \
             'Bash(pernix item notes *)' 'Bash(pernix item path *)' 'Bash(pernix project show *)' \
             'Bash(pernix project charter --project *)' \
             'Bash(pernix project context --project *)' 'Bash(pernix project rulings *)' \
             'Bash(pernix project history *)' 'Bash(pernix expert list *)' \
             'Bash(pernix expert show *)' 'Bash(pernix expert log *)' \
             'Bash(pernix message list *)' 'Bash(pernix message show *)' \
             'Bash(pernix agents)' 'Bash(pernix system)' 'Bash(pernix daemon status)' \
             'Bash(pernix --help)' 'Bash(pernix * --help)'; exit"
        );
    }

    #[test]
    fn opencode_text_is_exact() {
        let cmd = help_command("opencode", None, None, &[]);
        if cfg!(windows) {
            assert_eq!(cmd, Err(HelpStartError::Shell));
            return;
        }
        assert_eq!(
            cmd.expect("opencode").as_str(),
            concat!(
                r#"OPENCODE_CONFIG_CONTENT='{"agents":{"build":{"permissions":["#,
                r#"{"action":"edit","resource":"*","effect":"deny"},"#,
                r#"{"action":"shell","resource":"*","effect":"deny"},"#,
                r#"{"action":"shell","resource":"pernix chat reply *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix chat list *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix chat read *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix chat search *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix item list *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix item show *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix item notes *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix item path *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix project show *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix project charter --project *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix project context --project *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix project rulings *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix project history *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix expert list *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix expert show *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix expert log *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix message list *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix message show *","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix agents","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix system","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix daemon status","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix --help","effect":"allow"},"#,
                r#"{"action":"shell","resource":"pernix * --help","effect":"allow"}"#,
                r#"]}}}' opencode --standalone; exit"#,
            )
        );
    }

    #[test]
    fn antigravity_text_is_exact() {
        let cmd = help_command("antigravity", None, None, &[]);
        if cfg!(windows) {
            assert_eq!(cmd, Err(HelpStartError::Shell));
            return;
        }
        let head = concat!(
            r#"agy --mode accept-edits --settings '{"permissions":{"deny":["#,
            r#""command(ls)","command(rg)","command(grep)","command(cat)","#,
            r#""command(find)","command(head)","command(tail)","command(sed)","#,
            r#""command(git)"],"allow":["#,
            r#""command(pernix chat reply)","command(pernix chat list)","#,
            r#""command(pernix chat read)","command(pernix chat search)","#,
            r#""command(pernix item list)","command(pernix item show)","#,
            r#""command(pernix item notes)","command(pernix item path)","#,
            r#""command(pernix project show)","command(pernix project charter --project)","#,
            r#""command(pernix project context --project)","#,
            r#""command(pernix project rulings)","command(pernix project history)","#,
            r#""command(pernix expert list)","command(pernix expert show)","#,
            r#""command(pernix expert log)","command(pernix message list)","#,
            r#""command(pernix message show)","command(pernix agents)","#,
            r#""command(pernix system)","command(pernix daemon status)","#,
            r#""command(pernix --help)","#,
        );
        let helps: Vec<String> = ANTIGRAVITY_HELP
            .iter()
            .map(|r| format!(r#""command(pernix {r})""#))
            .collect();
        let expected = [head, &helps.join(","), r#"]}}'; exit"#].concat();
        assert_eq!(cmd.expect("antigravity").as_str(), expected);
    }

    #[test]
    fn claude_takes_model_and_effort_as_flags() {
        let cmd = help_command("claude", Some("opus"), Some("high"), &[]).expect("claude");
        assert!(cmd.as_str().ends_with(" --model opus --effort high; exit"));
    }

    #[test]
    fn opencode_text_has_model_and_rules_in_the_config() {
        let cmd = help_command("opencode", Some("m"), Some("e"), &[]);
        if cfg!(windows) {
            assert_eq!(cmd, Err(HelpStartError::Shell));
            return;
        }
        let cmd = cmd.expect("opencode").as_str().to_owned();
        assert!(cmd.starts_with(
            "OPENCODE_CONFIG_CONTENT='{\"agents\":{\"build\":{\"model\":\"m#e\",\"permissions\":\
             [{\"action\":\"edit\",\"resource\":\"*\",\"effect\":\"deny\"},\
             {\"action\":\"shell\",\"resource\":\"*\",\"effect\":\"deny\"},\
             {\"action\":\"shell\",\"resource\":\"pernix chat reply *\",\"effect\":\"allow\"},"
        ));
        assert!(cmd.ends_with(
            "{\"action\":\"shell\",\"resource\":\"pernix * --help\",\"effect\":\"allow\"}]}}}' \
             opencode --standalone; exit"
        ));
    }

    #[test]
    fn antigravity_folder_with_apostrophe_is_shell_quoted() {
        let cmd = help_command("antigravity", None, None, &["/p/it's repo"]);
        if cfg!(windows) {
            assert_eq!(cmd, Err(HelpStartError::Shell));
            return;
        }
        let cmd = cmd.expect("antigravity");
        assert!(
            cmd.as_str()
                .starts_with("agy --mode accept-edits --settings '{\"permissions\":{\"deny\":[")
        );
        assert!(cmd.as_str().ends_with("]}}'; exit"));
        assert!(cmd.as_str().contains(r#""read_file(/p/it'\''s repo)""#));
        assert!(cmd.as_str().contains(r#""command(pernix agents)""#));
    }

    #[test]
    fn antigravity_leaves_out_a_folder_with_control_character() {
        let cmd = help_command("antigravity", None, None, &["/p/a\nb"]);
        if let Ok(cmd) = cmd {
            assert!(!cmd.as_str().contains("read_file"));
        }
    }

    #[test]
    fn codex_is_refused_with_the_gate_text() {
        assert_eq!(codex_gate(), Err("Can't use Pernix yet"));
        assert_eq!(
            help_command("codex", None, None, &[]),
            Err(HelpStartError::Refused("Can't use Pernix yet"))
        );
    }

    #[test]
    fn unknown_agent_and_bad_model_are_refused() {
        assert_eq!(
            help_command("gemini", None, None, &[]),
            Err(HelpStartError::Agent)
        );
        assert!(matches!(
            help_command("claude", Some("-x"), None, &[]),
            Err(HelpStartError::Value(ValueError { field: "model", .. }))
        ));
    }

    #[test]
    fn no_command_has_orca_or_the_pernix_wildcard() {
        for agent in ["claude", "opencode", "antigravity"] {
            let cmd = help_command(agent, Some("m"), Some("e"), &["/p/repo"]);
            // Windows refuses the quoted JSON of opencode and antigravity.
            let Ok(cmd) = cmd else {
                continue;
            };
            let text = cmd.as_str();
            assert!(!text.contains("orca"), "{text}");
            // `pernix *` is allowed only as `pernix * --help`.
            for (at, _) in text.match_indices("pernix *") {
                assert!(text[at..].starts_with("pernix * --help"), "{text}");
            }
        }
        assert!(HELP_COMMANDS.iter().all(|r| *r != "*"));
    }
}
