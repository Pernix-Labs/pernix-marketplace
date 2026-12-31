//! Experts (experts D4, D12): agents other agents consult. A project expert is a chain of
//! `ProjectOp::Expert` events in `<login>/project/experts.jsonl`, or for a local copy in
//! `localExperts` of `settings.json` (expert-projects D3).

use crate::role_agent::RoleAgent;
use crate::text::{TextError, TextField};

/// Agents with an expert start command (experts D2, expert-agents D1).
pub const EXPERT_AGENTS: [&str; 4] = ["claude", "codex", "opencode", "antigravity"];
/// Characters of a name.
pub const NAME_MAX: usize = 60;
/// Characters of the "Ask it about" line (D14).
pub const DESCRIPTION_MAX: usize = 200;
/// Bytes of the instructions: they ride in the start command (D6, D17 Q7).
pub const PERSONA_MAX: usize = 100 * 1024;

/// expert-agents D2: opencode takes an effort only as `<model>#<effort>`, so an effort without a
/// model can't start.
pub fn effort_without_model(agent: &str, model: bool, effort: bool) -> bool {
    agent == "opencode" && effort && !model
}

/// 1-60 chars: letters, digits, space, `.`, `-`, `_`, no space at either end. Compared
/// case-insensitively (`same`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExpertName(Box<str>);

impl ExpertName {
    pub fn parse(s: &str) -> Result<Self, TextError> {
        let field = TextField::Title;
        match s.chars().count() {
            0 => return Err(TextError::TooShort { field, min: 1 }),
            n if n > NAME_MAX => {
                return Err(TextError::TooLong {
                    field,
                    max: NAME_MAX,
                });
            }
            _ => {}
        }
        let ok = s
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_'));
        if !ok || s.trim() != s {
            return Err(TextError::Shape { field });
        }
        Ok(Self(s.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Case-insensitive name compare (unique per scope).
    pub fn same(&self, other: &str) -> bool {
        same_name(&self.0, other)
    }
}

/// The one expert name compare, Unicode case folded: the CLI and pernixd match alike.
pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl std::fmt::Display for ExpertName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// "Ask it about": one line, 1-200 chars, not blank.
pub fn check_description(s: &str) -> Result<&str, TextError> {
    let field = TextField::Body;
    match s.chars().count() {
        0 => Err(TextError::TooShort { field, min: 1 }),
        n if n > DESCRIPTION_MAX => Err(TextError::TooLong {
            field,
            max: DESCRIPTION_MAX,
        }),
        _ if s.trim().is_empty() || s.chars().any(char::is_control) => {
            Err(TextError::Shape { field })
        }
        _ => Ok(s),
    }
}

/// Instructions: 1 B to 100 KB, not blank.
pub fn check_persona(s: &str) -> Result<&str, TextError> {
    let field = TextField::Body;
    if s.trim().is_empty() {
        Err(TextError::TooShort { field, min: 1 })
    } else if s.len() > PERSONA_MAX {
        Err(TextError::TooLong {
            field,
            max: PERSONA_MAX,
        })
    } else {
        Ok(s)
    }
}

/// One expert as defined by its last add or edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpertDef {
    pub name: ExpertName,
    pub description: Box<str>,
    pub persona: Box<str>,
    pub agent: RoleAgent,
    /// Why it was added or changed (the foreman's words, R3.1).
    pub reason: Option<Box<str>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for ok in [
            "PostgreSQL DBA",
            "a",
            "GCP solutions architect",
            "x.y-z_1",
            "Ärzte 2",
        ] {
            assert_eq!(ExpertName::parse(ok).unwrap().as_str(), ok);
        }
        let max = "n".repeat(NAME_MAX);
        assert!(ExpertName::parse(&max).is_ok());
        for bad in [
            "",
            " lead",
            "trail ",
            "a/b",
            "a\nb",
            "a\tb",
            "quote\"",
            "semi;colon",
            &"n".repeat(NAME_MAX + 1),
        ] {
            assert!(ExpertName::parse(bad).is_err(), "{bad:?}");
        }
        let n = ExpertName::parse("PostgreSQL DBA").unwrap();
        assert!(n.same("postgresql dba"));
        assert!(!n.same("PostgreSQL DBA2"));
        // Review DRY-1: case folds beyond ASCII.
        assert!(ExpertName::parse("Ärzte").unwrap().same("ärzte"));
    }
}
