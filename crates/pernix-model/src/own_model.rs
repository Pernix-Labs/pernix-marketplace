//! Own-model agents: the pattern table of the names typed for them (custom-models D1, D2).
//!
//! One row per agent. An agent without a row keeps the old name shape.

use crate::error::OwnModelRefusal;
use crate::item::Effort;
use crate::models;
use crate::text::{AgentName, ModelName};

/// What one own-model agent accepts as a model name and as an effort.
pub struct OwnModel {
    pub agent: &'static str,
    pub label: &'static str,
    /// Placeholder of the name field.
    pub placeholder: &'static str,
    /// Short form of the pattern, shown in the web.
    pub hint: &'static str,
    /// The pattern, as the CLI shows it.
    pub pattern: &'static str,
    pub max: usize,
    pub check: fn(&str) -> bool,
    /// Efforts the agent takes, empty for none.
    pub efforts: &'static [&'static str],
    /// Suffixes that name an effort inside the model name.
    pub suffixes: &'static [&'static str],
}

pub const OWN_MODELS: [OwnModel; 3] = [
    OwnModel {
        agent: "opencode",
        label: "OpenCode",
        placeholder: "provider/model",
        hint: "provider/model",
        pattern: "<provider>/<model>",
        max: 128,
        check: opencode_name,
        efforts: &[],
        suffixes: &[],
    },
    OwnModel {
        agent: "codex",
        label: "Codex",
        placeholder: "model",
        hint: "A-Z, a-z, 0-9, . _ : / and -",
        pattern: "[A-Za-z0-9][A-Za-z0-9._:/-]*",
        max: 128,
        check: codex_name,
        efforts: &["low", "medium", "high", "xhigh", "max"],
        suffixes: &[],
    },
    OwnModel {
        agent: "antigravity",
        label: "Antigravity",
        placeholder: "model",
        hint: "a-z, 0-9, . and -",
        pattern: "[a-z0-9][a-z0-9.-]*",
        max: 64,
        check: antigravity_name,
        efforts: &["low", "medium", "high", "xhigh"],
        suffixes: &["-low", "-medium", "-high", "-xhigh", "-max"],
    },
];

/// `<provider>/<model>`: provider `[a-z0-9][a-z0-9-]*`, model `[A-Za-z0-9._:@/-]+`.
fn opencode_name(s: &str) -> bool {
    s.split_once('/').is_some_and(|(provider, model)| {
        provider
            .as_bytes()
            .first()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && provider
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            && !model.is_empty()
            && model.bytes().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b':' | b'@' | b'/' | b'-')
            })
    })
}

fn codex_name(s: &str) -> bool {
    s.as_bytes().split_first().is_some_and(|(first, rest)| {
        first.is_ascii_alphanumeric()
            && rest
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b':' | b'/' | b'-'))
    })
}

fn antigravity_name(s: &str) -> bool {
    s.as_bytes().split_first().is_some_and(|(first, rest)| {
        (first.is_ascii_lowercase() || first.is_ascii_digit())
            && rest
                .iter()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-'))
    })
}

pub fn of(agent: &str) -> Option<&'static OwnModel> {
    OWN_MODELS.iter().find(|row| row.agent == agent)
}

/// Checks a model name and an effort set or changed for an own-model agent. An agent without a
/// row passes: its names keep the old shape, checked elsewhere.
pub fn check(
    agent: &str,
    model: Option<&ModelName>,
    effort: Option<Effort>,
) -> Result<(), OwnModelRefusal> {
    let Some(row) = of(agent) else {
        return Ok(());
    };
    // Every row's agent fits `AgentName` (the table test checks it), so the `else` is unreachable.
    let Some(who) = AgentName::new(row.agent) else {
        return Ok(());
    };
    if let Some(model) = model {
        let name = model.as_str();
        if models::is_token(name) || name.len() > row.max || !(row.check)(name) {
            return Err(OwnModelRefusal::Pattern { agent: who });
        }
        if effort.is_some() && row.suffixes.iter().any(|s| name.ends_with(s)) {
            return Err(OwnModelRefusal::Suffix { model: *model });
        }
    }
    match effort {
        Some(effort) if !row.efforts.contains(&effort.as_str()) => {
            Err(OwnModelRefusal::Effort { agent: who })
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(s: &str) -> ModelName {
        ModelName::new(s).unwrap_or_else(|| panic!("{s}"))
    }

    fn effort(s: &str) -> Effort {
        Effort::parse(s).unwrap_or_else(|| panic!("{s}"))
    }

    #[test]
    fn table_checks_names_efforts_and_suffixes() {
        let ok = |a, m: &str, e: Option<&str>| check(a, Some(&model(m)), e.map(effort)).is_ok();
        // Good and bad names per agent.
        assert!(ok("opencode", "openai/gpt-6-luna", None));
        assert!(!ok("opencode", "gpt-6-luna", None));
        assert!(ok("codex", "gpt-6-luna", None));
        assert!(!ok("codex", "-gpt", None));
        assert!(ok("antigravity", "gemini-helium", None));
        assert!(!ok("antigravity", "Gemini-helium", None));
        assert!(!ok("antigravity", &"a".repeat(65), None));
        // A stored token is refused for every agent.
        assert!(!ok("codex", &format!("px-{}", "a".repeat(29)), None));
        // Effort sets: OpenCode none, Codex with max, Antigravity without max.
        assert!(!ok("opencode", "openai/gpt-6-luna", Some("high")));
        assert!(OWN_MODELS.iter().all(|r| AgentName::new(r.agent).is_some()));
        assert!(ok("codex", "gpt-6-luna", Some("max")));
        assert!(!ok("antigravity", "gemini-helium", Some("max")));
        assert!(ok("antigravity", "gemini-4-hydrogen", Some("xhigh")));
        // A suffix that names an effort conflicts with an effort; alone it passes.
        assert!(!ok("antigravity", "gemini-helium-high", Some("low")));
        assert!(ok("antigravity", "gemini-helium-high", None));
        // An agent without a row passes.
        assert!(ok("claude", "sonnet-5.5", Some("max")));
    }
}
