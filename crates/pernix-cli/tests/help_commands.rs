//! The Antigravity help rules (`ANTIGRAVITY_HELP`) name every CLI command whose `--help` no
//! shorter rule of `HELP_COMMANDS` already allows. Each failure names the commands.

use std::collections::BTreeSet;

use clap::CommandFactory;
use pernix_cli::cli::Cli;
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
