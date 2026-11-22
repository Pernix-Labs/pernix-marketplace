//! One row per command word path (plus one per `item edit` flag group); the parity test's table.

use pernix_model::wire::CmdTag;

#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub words: &'static [&'static str],
    /// `(method, path)` as in `pernix_api::ROUTES`; `None` for local-only forms.
    pub route: Option<(&'static str, &'static str)>,
    pub tag: Option<CmdTag>,
    /// `item edit` flag group.
    pub group: Option<&'static str>,
}

/// Task 6 fills the rows.
pub const FORMS: &[Form] = &[];
