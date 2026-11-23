//! R3 manager seam: one trait, real executors (live builds only) and the recording fake.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Launchd,
    TaskScheduler,
    RunKey,
    Systemd,
}

impl Kind {
    pub const ALL: [Kind; 4] = [
        Kind::Launchd,
        Kind::TaskScheduler,
        Kind::RunKey,
        Kind::Systemd,
    ];

    /// The `--service` value and the record `manager` value.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Launchd => "launchd",
            Kind::TaskScheduler => "task-scheduler",
            Kind::RunKey => "run-key",
            Kind::Systemd => "systemd",
        }
    }
}

/// What a manager registers, from [`crate::paths::definition`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Def {
    pub kind: Kind,
    /// Label, task name, `Run` value name or unit name.
    pub name: &'static str,
    /// plist, unit, or the task XML copy; `None` for the `Run` key.
    pub file: Option<PathBuf>,
    /// `<bin>/pernixd[.exe]`.
    pub exe: PathBuf,
    /// Non-default `--data-dir` only.
    pub data_dir: Option<PathBuf>,
}

impl Def {
    /// `run --service <kind>` [+ `--data-dir <d>`]: the only daemon args (R2.2).
    pub fn args(&self) -> Vec<OsString> {
        let mut a: Vec<OsString> =
            vec!["run".into(), "--service".into(), self.kind.as_str().into()];
        if let Some(d) = &self.data_dir {
            a.push("--data-dir".into());
            a.push(d.clone().into_os_string());
        }
        a
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Register,
    Unregister,
    Enable,
    Disable,
    Start,
    Stop,
    Query,
}

impl Op {
    pub const ALL: [Op; 7] = [
        Op::Register,
        Op::Unregister,
        Op::Enable,
        Op::Disable,
        Op::Start,
        Op::Stop,
        Op::Query,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Op::Register => "register",
            Op::Unregister => "unregister",
            Op::Enable => "enable",
            Op::Disable => "disable",
            Op::Start => "start",
            Op::Stop => "stop",
            Op::Query => "query",
        }
    }

    pub fn parse(s: &str) -> Option<Op> {
        Op::ALL.into_iter().find(|o| o.as_str() == s)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub loaded: bool,
    /// Pid when the manager reports one.
    pub running: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SvcError {
    /// Build without `PERNIX_LIVE_SVC=1` and no fake selected.
    NotLive,
    /// Live build asked for the fake: refuse (fail closed, DS2).
    FakeInLiveBuild,
    /// Linux without a `systemd --user` instance (NG6).
    NoUserManager,
    /// An operation failed; `op` names it (a manager op or `version`).
    Op { op: &'static str, detail: String },
}

impl fmt::Display for SvcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SvcError::NotLive => {
                f.write_str("built without live service managers; build with PERNIX_LIVE_SVC=1")
            }
            SvcError::FakeInLiveBuild => f.write_str(
                "PERNIX_SVC_FAKE is set in a build with live service managers; refusing",
            ),
            SvcError::NoUserManager => {
                f.write_str("no systemd user manager is running; start it by hand: pernixd run")
            }
            SvcError::Op { op, detail } => write!(f, "{op} failed: {detail}"),
        }
    }
}

impl std::error::Error for SvcError {}

pub trait Manager {
    fn register(&mut self, def: &Def, bytes: &[u8]) -> Result<(), SvcError>;
    fn unregister(&mut self, def: &Def) -> Result<(), SvcError>;
    fn enable(&mut self, def: &Def) -> Result<(), SvcError>;
    fn disable(&mut self, def: &Def) -> Result<(), SvcError>;
    fn start(&mut self, def: &Def) -> Result<(), SvcError>;
    fn stop(&mut self, def: &Def) -> Result<(), SvcError>;
    fn query(&mut self, def: &Def) -> Result<State, SvcError>;
}

/// DS2. Non-live build: `fake` (from `PERNIX_SVC_FAKE`) selects the recording fake, else
/// `NotLive`. Live build: `fake` set refuses with `FakeInLiveBuild`, else the real executor.
pub fn select(kind: Kind, fake: Option<&Path>) -> Result<Box<dyn Manager>, SvcError> {
    #[cfg(pernix_live_svc)]
    {
        if fake.is_some() {
            return Err(SvcError::FakeInLiveBuild);
        }
        Ok(Box::new(crate::exec::Real::new(kind)))
    }
    #[cfg(not(pernix_live_svc))]
    match fake {
        Some(dir) => Ok(Box::new(crate::fake::Fake::new(dir, kind))),
        None => Err(SvcError::NotLive),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_serde_matches_as_str() {
        for k in Kind::ALL {
            let j = serde_json::to_string(&k).unwrap();
            assert_eq!(j, format!("\"{}\"", k.as_str()));
            assert_eq!(serde_json::from_str::<Kind>(&j).unwrap(), k);
        }
    }

    #[test]
    fn op_parse_round_trip() {
        for o in Op::ALL {
            assert_eq!(Op::parse(o.as_str()), Some(o));
        }
        assert_eq!(Op::parse("nope"), None);
    }
}
