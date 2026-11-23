use std::io::Write;

use crate::Env;
use crate::build::{Plan, Route, Step, agent, claim};
use crate::cli::{Daemon, Global};
use crate::exit::Local;
use crate::forms;
use crate::out::Shape;

pub fn run(d: &Daemon, global: &Global, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let verb = match d {
        Daemon::Status => return status(global, env, out, err),
        Daemon::Install { .. } => "install",
        Daemon::Uninstall { .. } => "uninstall",
        Daemon::Start => "start",
        Daemon::Stop => "stop",
        Daemon::Restart => "restart",
    };
    let _ = writeln!(err, "pernix daemon {verb}: not built yet");
    Local::Local.code()
}

fn status(global: &Global, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let (method, path) = forms::HEALTH;
    let plan = Plan {
        steps: vec![Step::Read(Route {
            method,
            path,
            id: None,
            query: None,
        })],
        terminal: claim(env),
        agent: agent(env),
        file: None,
        html: false,
        output: None,
        browser: false,
        shape: Shape::Health,
    };
    crate::run::execute(&plan, global, env, out, err)
}
