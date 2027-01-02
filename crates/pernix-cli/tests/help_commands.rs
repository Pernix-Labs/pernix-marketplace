//! The Antigravity help rules (`ANTIGRAVITY_HELP`) name every CLI command whose `--help` no
//! shorter rule of `HELP_COMMANDS` already allows. Each failure names the commands.

use std::collections::BTreeSet;

use clap::{CommandFactory, Parser};
use pernix_cli::cli::Cli;
use pernix_model::chat::ReplySource;
use pernix_rules::help::{ANTIGRAVITY_HELP, HELP_COMMANDS};

/// The path of every visible command and group, without `help` (which clap adds itself) and
/// without `orca`, which no Help rule allows.
fn command_paths(cmd: &clap::Command, prefix: &mut Vec<String>, out: &mut BTreeSet<Vec<String>>) {
    for sub in cmd.get_subcommands() {
        let name = sub.get_name();
        if sub.is_hide_set() || name == "help" || (prefix.is_empty() && name == "orca") {
            continue;
        }
        prefix.push(name.to_owned());
        out.insert(prefix.clone());
        command_paths(sub, prefix, out);
        prefix.pop();
    }
}

/// True when a `HELP_COMMANDS` rule without `--help` allows the command by its first words.
fn covered(path: &[String]) -> bool {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    HELP_COMMANDS
        .iter()
        .filter(|r| **r != "--help" && **r != "* --help")
        .map(|r| r.strip_suffix(" *").unwrap_or(r))
        .any(|r| path.starts_with(&r.split(' ').collect::<Vec<_>>()))
}

#[test]
fn antigravity_help_rules_match_the_cli_commands() {
    let mut paths = BTreeSet::new();
    command_paths(&Cli::command(), &mut Vec::new(), &mut paths);
    let want: BTreeSet<String> = paths
        .iter()
        .filter(|p| !covered(p))
        .map(|p| format!("{} --help", p.join(" ")))
        .collect();
    let have: BTreeSet<String> = ANTIGRAVITY_HELP.iter().map(|r| (*r).to_owned()).collect();
    let missing: Vec<_> = want.difference(&have).collect();
    let extra: Vec<_> = have.difference(&want).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing from ANTIGRAVITY_HELP: {missing:?}; listed but not a CLI command \
         without a shorter rule: {extra:?}"
    );
}

/// The `pernix` commands of the instructions, with values for the placeholders. An option alone
/// belongs to `chat reply` under "How you answer", elsewhere to the command before it on its line.
fn text_commands() -> Vec<String> {
    let mut text = include_str!("../../../src/pernix/help/AGENTS.md").to_owned();
    for (name, value) in [
        ("'<words>'", "words"),
        ("<item id>", "it_0a1b2c3d4e"),
        ("<chat>", "ch_0a1b2c3d4e"),
        ("<n>", "1"),
        ("<project>", "weather"),
        ("<path in Pernix>", "/board"),
        ("<full path>", "/p/a.md"),
    ] {
        text = text.replace(name, value);
    }
    let block = |l: &str| Some(l.trim().strip_suffix(" <<'HELP_END'")?.to_owned());
    let reply = text.lines().find_map(block).expect("the reply command");
    let (mut out, mut answering) = (vec![reply.clone()], false);
    for line in text.lines() {
        if line.starts_with("### ") {
            answering = line == "### How you answer";
        }
        let mut of = answering.then(|| reply.clone());
        for span in line.split('`').skip(1).step_by(2) {
            if span.starts_with("pernix ") {
                of = Some(span.to_owned());
                out.push(span.to_owned());
            } else if let Some(c) = of.as_ref().filter(|_| span.starts_with("--")) {
                out.push(format!("{c} {span}"));
            }
        }
    }
    out
}

#[test]
fn commands_of_the_text_parse_and_are_allowed() {
    let all = text_commands();
    for cmd in &all {
        // Named without its arguments: the same command, shown in full elsewhere, is checked there.
        let full = format!("{cmd} ");
        if all.iter().any(|c| c.starts_with(&full))
            && HELP_COMMANDS.contains(&&*format!("{} *", &cmd["pernix ".len()..]))
        {
            continue;
        }
        if let Err(e) = Cli::try_parse_from(cmd.split(' ')) {
            assert_eq!(e.kind(), clap::error::ErrorKind::DisplayHelp, "{cmd}: {e}");
        }
        // clap takes any text after `--source`; the kinds are those of the reply.
        if let Some((kind, v)) = cmd
            .split_once("--source ")
            .and_then(|(_, s)| s.split_once(':'))
        {
            let field = if kind == "item" { "id" } else { "path" };
            let source = serde_json::json!({"kind": kind, field: v});
            if let Err(e) = serde_json::from_value::<ReplySource>(source) {
                panic!("{cmd}: {e}");
            }
        }
        let args = cmd.strip_prefix("pernix ").expect("a pernix command");
        let allowed = HELP_COMMANDS.iter().any(|r| match r.split_once('*') {
            Some((head, tail)) => args.starts_with(head) && args.ends_with(tail),
            None => args == *r,
        });
        assert!(allowed, "no rule of HELP_COMMANDS allows: {cmd}");
    }
}
