//! Place mark of an expert line (expert-projects D1): JSON in the line's `origin`, a key every
//! older pernixd reads and carries on.

use serde::{Deserialize, Serialize};

use crate::Actor;
use crate::id::ProjectEventId;
use crate::line_text::{ActorText, TimeText, parse_actor, parse_time};
use crate::project::{ProjectEvent, ProjectOp};
use crate::text::{MachineName, parse_machine_name};
use crate::time::Millis;

/// A person's place choice for one project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpertMark {
    /// Here from now on. The fields name the edit whose text the line repeats.
    On {
        rev: ProjectEventId,
        at: Millis,
        by: Actor,
    },
    /// No longer in git: `machine` keeps its own copy.
    Off { machine: MachineName },
}

/// Field order is the byte order. Unknown keys are ignored.
#[derive(Serialize, Deserialize)]
#[serde(tag = "place", rename_all = "lowercase")]
enum Json {
    On { rev: String, at: String, by: String },
    Off { machine: String },
}

impl ExpertMark {
    /// None for anything but a mark with all its fields valid: the line then counts as plain.
    pub fn parse(s: &str) -> Option<Self> {
        // A JSON array also deserializes into the tagged enum; only an object is a mark.
        if !s.trim_start().starts_with('{') {
            return None;
        }
        Some(match serde_json::from_str(s).ok()? {
            Json::On { rev, at, by } => Self::On {
                rev: ProjectEventId::parse(&rev).ok()?,
                at: parse_time(&at)?,
                by: parse_actor(&by).ok()?,
            },
            Json::Off { machine } => Self::Off {
                machine: parse_machine_name(&machine).ok()?,
            },
        })
    }
}

impl std::fmt::Display for ExpertMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let json = match self {
            Self::On { rev, at, by } => Json::On {
                rev: rev.to_string(),
                at: TimeText(*at).to_string(),
                by: ActorText(by).to_string(),
            },
            Self::Off { machine } => Json::Off {
                machine: machine.as_str().into(),
            },
        };
        f.write_str(&serde_json::to_string(&json).map_err(|_| std::fmt::Error)?)
    }
}

/// The mark of an expert line. It counts only when it fits the line: `on` needs text, `off` a
/// removal.
pub fn mark_of(e: &ProjectEvent) -> Option<ExpertMark> {
    let ProjectOp::Expert { expert, def, .. } = &e.op else {
        return None;
    };
    let mark = ExpertMark::parse(e.origin.as_deref()?)?;
    let fits = match mark {
        ExpertMark::On { .. } => def.is_some(),
        ExpertMark::Off { .. } => def.is_none() && expert.is_some(),
    };
    fits.then_some(mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_and_bad_json() {
        for s in [
            r#"{"place":"on","rev":"pe_0000000001","at":"2026-11-17T08:40:02.113Z","by":"human"}"#,
            r#"{"place":"off","machine":"m-7f3a"}"#,
        ] {
            assert_eq!(ExpertMark::parse(s).unwrap().to_string(), s);
        }
        let extra = r#"{"new":1,"place":"off","machine":"m-7f3a"}"#;
        assert!(ExpertMark::parse(extra).is_some());
        for bad in [
            "",
            "plan.md:7-41",
            "{}",
            r#"["off","m-7f3a"]"#,
            r#"{"place":"off"}"#,
            r#"{"place":"off","machine":"no spaces"}"#,
            r#"{"place":"gone","machine":"m-7f3a"}"#,
            r#"{"place":"on","rev":"pe_1","at":"2026-11-17T08:40:02.113Z","by":"human"}"#,
            r#"{"place":"on","rev":"pe_0000000001","at":"yesterday","by":"human"}"#,
            r#"{"place":"on","rev":"pe_0000000001","at":"2026-11-17T08:40:02.113Z","by":"x"}"#,
            r#"{"place":"on","rev":"pe_0000000001","at":"2026-11-17T08:40:02.113Z"}"#,
        ] {
            assert_eq!(ExpertMark::parse(bad), None, "{bad}");
        }
    }
}
