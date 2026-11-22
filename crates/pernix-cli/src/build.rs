//! Parsed args -> `Plan` (DC9). Pure.

use std::path::PathBuf;

use crate::Env;
use crate::cli::{Cmd, Global};
use crate::http::Method;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub method: Method,
    pub path: Box<str>,
}

/// Item an upload targets: a literal id, or the id created by an earlier step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ref {
    Id(Box<str>),
    Created,
}

/// Request body; `run.rs` fills ids and hashes from earlier steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyT(pub Vec<u8>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Read(Route),
    Upload { item: Ref, path: PathBuf },
    Mutate { route: Route, body: BodyT },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
}

/// Usage error: message line, exit 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage(pub Box<str>);

pub fn plan(cmd: &Cmd, global: &Global, env: &Env) -> Result<Plan, Usage> {
    let _ = (cmd, global, env);
    todo!("task 6")
}
