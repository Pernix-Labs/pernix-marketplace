//! `pernix` CLI (P6): one short-lived blocking process per call (design "Overview").
//! `main.rs` keeps the `--version` fast path and hands everything else to [`run`].

pub mod build;
pub mod chat;
pub mod cli;
pub mod conn;
pub mod exit;
pub mod expert;
pub mod expert_ask;
pub mod expert_assign;
pub mod forms;
mod help_guard;
pub mod http;
pub mod line;
pub mod login;
pub mod media;
pub mod migrate;
pub mod opencode_check;
pub mod orca_worker;
pub mod orca_write;
pub mod out;
pub mod project;
pub mod role;
pub mod run;
pub mod sig;
pub mod spawn;
pub mod spec;
pub mod start;
mod svc;
#[cfg(test)]
mod testutil;
pub mod watch;
pub mod worker;

use std::ffi::OsString;
use std::io::Write;

/// Process environment the CLI reads, read once; tests pass their own.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub home: Option<OsString>,
    pub userprofile: Option<OsString>,
    pub path: Option<OsString>,
    pub orca_terminal_handle: Option<OsString>,
    pub orca_pane_key: Option<OsString>,
    pub orca_worktree_id: Option<OsString>,
    pub pernix_agent: Option<OsString>,
    pub pernix_model: Option<OsString>,
    pub antigravity_conversation_id: Option<OsString>,
    pub localappdata: Option<OsString>,
    pub xdg_config_home: Option<OsString>,
    pub systemroot: Option<OsString>,
    pub userdomain: Option<OsString>,
    pub username: Option<OsString>,
    /// Recording fake service manager dir (tests; refused by live builds, DS2).
    pub pernix_svc_fake: Option<OsString>,
    /// Fake `orca` for tests; honoured only by fake-feature builds (D7).
    pub pernix_test_orca: Option<OsString>,
    /// `worker-start` kill bound in ms for tests; honoured only by fake-feature builds.
    pub pernix_test_kill_ms: Option<OsString>,
    /// Short svc hang bounds (`Bounds::FAST`) for tests; honoured only by fake-feature builds.
    pub pernix_test_svc_fast: Option<OsString>,
    /// `pernix migrate` stops as if request n failed; honoured only by fake-feature builds.
    pub pernix_test_migrate_fail_at: Option<OsString>,
    /// The first-turn check's send time in ms for tests; honoured only by fake-feature builds.
    pub pernix_test_sent_at: Option<OsString>,
    /// Set in an expert's terminal (experts D9): the CLI refuses board writes.
    pub pernix_expert_run: Option<OsString>,
}

impl Env {
    pub fn from_os() -> Env {
        let var = std::env::var_os;
        Env {
            home: var("HOME"),
            userprofile: var("USERPROFILE"),
            path: var("PATH"),
            orca_terminal_handle: var("ORCA_TERMINAL_HANDLE"),
            orca_pane_key: var("ORCA_PANE_KEY"),
            orca_worktree_id: var("ORCA_WORKTREE_ID"),
            pernix_agent: var("PERNIX_AGENT"),
            pernix_model: var("PERNIX_MODEL"),
            antigravity_conversation_id: var("ANTIGRAVITY_CONVERSATION_ID"),
            localappdata: var("LOCALAPPDATA"),
            xdg_config_home: var("XDG_CONFIG_HOME"),
            systemroot: var("SystemRoot"),
            userdomain: var("USERDOMAIN"),
            username: var("USERNAME"),
            pernix_svc_fake: var("PERNIX_SVC_FAKE"),
            pernix_test_orca: var("PERNIX_TEST_ORCA"),
            pernix_test_kill_ms: var("PERNIX_TEST_KILL_MS"),
            #[cfg(feature = "fake")]
            pernix_test_svc_fast: var("PERNIX_TEST_SVC_FAST"),
            #[cfg(not(feature = "fake"))]
            pernix_test_svc_fast: None,
            pernix_test_migrate_fail_at: var("PERNIX_TEST_MIGRATE_FAIL_AT"),
            pernix_test_sent_at: var("PERNIX_TEST_SENT_AT"),
            pernix_expert_run: var("PERNIX_EXPERT_RUN"),
        }
    }
}

impl Env {
    /// The path table's view of this env (borrowed: no allocation).
    pub fn base(&self) -> pernix_svc::Base<'_> {
        fn b(v: &Option<OsString>) -> Option<std::borrow::Cow<'_, std::ffi::OsStr>> {
            v.as_deref().map(std::borrow::Cow::Borrowed)
        }
        pernix_svc::Base {
            os: pernix_svc::Os::HOST,
            home: b(&self.home),
            userprofile: b(&self.userprofile),
            localappdata: b(&self.localappdata),
            xdg_config_home: b(&self.xdg_config_home),
        }
    }
}

/// Parses `args` (argv incl. program name), runs the call, returns the exit code. A pause
/// line from the daemon goes to stderr last; the code stays the call's (R3.7).
pub fn run<I>(args: I, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = OsString>,
{
    http::set_expert_run(env.pernix_expert_run.is_some());
    let code = dispatch(args, env, out, err);
    run::paused(err);
    code
}

fn dispatch<I>(args: I, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = OsString>,
{
    let cli = match cli::parse(args) {
        Ok(c) => c,
        Err(cli::Stop::Help(h)) => {
            return match out.write_all(h.as_bytes()) {
                Ok(()) => 0,
                Err(_) => exit::Local::Local.code(),
            };
        }
        Err(cli::Stop::Usage(u)) => {
            let _ = writeln!(err, "{}", u.0);
            return exit::Local::Usage.code();
        }
    };
    if let Some(code) = help_guard::refuse(&cli.cmd, &cli.global, env, err) {
        return code;
    }
    if let cli::Cmd::Watch(w) = &cli.cmd {
        return run::watch(w, &cli.global, env, out, err);
    }
    if let cli::Cmd::Chat(c) = &cli.cmd {
        let stdin = std::io::stdin();
        let tty = std::io::IsTerminal::is_terminal(&stdin);
        let mut lock = stdin.lock();
        let mut io = chat::Io {
            input: &mut lock,
            tty,
            out,
            err,
        };
        return chat::run(c, &cli.global, env, &mut io);
    }
    if let cli::Cmd::Item(cli::Item::Start(s)) = &cli.cmd
        && start::spawns(s)
    {
        return start::run(s, &cli.global, env, out, err);
    }
    if let cli::Cmd::Role(cli::RoleCmd::Start(s)) = &cli.cmd {
        return start::run_role(s, &cli.global, env, out, err);
    }
    if let cli::Cmd::Worker(w) = &cli.cmd {
        return worker::run(w, &cli.global, env, out, err);
    }
    if let cli::Cmd::Spec(s) = &cli.cmd {
        return spec::run(s, &cli.cmd, &cli.global, env, out, err);
    }
    if let cli::Cmd::Migrate(m) = &cli.cmd {
        return migrate::run(m, &cli.global, env, out, err);
    }
    if let cli::Cmd::Project(p) = &cli.cmd {
        return project::run(p, &cli.global, env, out, err);
    }
    if let cli::Cmd::Expert(e) = &cli.cmd {
        return expert::run(e, &cli.global, env, out, err);
    }
    if let cli::Cmd::Daemon(d) = &cli.cmd {
        return run::daemon(d, &cli.global, env, out, err);
    }
    match build::plan(&cli.cmd, &cli.global, env) {
        Ok(plan) => run::execute(&plan, &cli.global, env, out, err),
        Err(u) => {
            let _ = writeln!(err, "{}", u.0);
            exit::Local::Usage.code()
        }
    }
}
