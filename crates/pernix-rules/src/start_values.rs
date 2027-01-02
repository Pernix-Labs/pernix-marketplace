//! Model and effort checks that every agent start shares. A value the agent would misread is
//! refused before it reaches a command line.

use pernix_model::expert::effort_without_model;

use crate::project::EFFORT_WITHOUT_MODEL;

/// A model or effort no agent can take: the field and the reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueError {
    pub field: &'static str,
    pub why: &'static str,
}

/// Refuses a model or effort the agent would misread: empty, a flag, a control character.
pub fn check_values(model: Option<&str>, effort: Option<&str>) -> Result<(), ValueError> {
    for (field, value) in [("model", model), ("effort", effort)] {
        let why = match value {
            Some("") => "empty",
            Some(v) if v.starts_with('-') => "starts with -, the agent would read it as a flag",
            // Typed into a terminal: a control character is a key press there, also in quotes.
            Some(v) if v.contains(char::is_control) => "has a control character",
            _ => continue,
        };
        return Err(ValueError { field, why });
    }
    Ok(())
}

/// opencode's `<model>#<effort>`; an effort needs a model, and a model with `#` takes none.
pub fn opencode_model(
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<Option<String>, ValueError> {
    if effort_without_model("opencode", model.is_some(), effort.is_some()) {
        return Err(ValueError {
            field: "effort",
            why: EFFORT_WITHOUT_MODEL,
        });
    }
    match (model, effort) {
        (None, _) => Ok(None),
        (Some(m), Some(_)) if m.contains('#') => Err(ValueError {
            field: "model",
            why: "already names an effort after #",
        }),
        (Some(m), e) => Ok(Some(e.map_or_else(|| m.to_owned(), |e| format!("{m}#{e}")))),
    }
}
