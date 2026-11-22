//! One row per command word path (plus one per `item edit` flag group and per `item note`
//! mode); the parity test's table.

use pernix_model::wire::CmdTag;

#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub words: &'static [&'static str],
    /// `(method, path)` as in `pernix_api::ROUTES`; `None` for local-only forms.
    pub route: Option<(&'static str, &'static str)>,
    pub tag: Option<CmdTag>,
    /// `item edit` flag group, `item note` mode.
    pub group: Option<&'static str>,
}

pub const HEALTH: (&str, &str) = ("GET", "/healthz");
pub const TOKEN: (&str, &str) = ("POST", "/api/session/token");
pub const SESSION: (&str, &str) = ("DELETE", "/api/session");
pub const BOARD: (&str, &str) = ("GET", "/api/board");
pub const CREATE: (&str, &str) = ("POST", "/api/items");
pub const COMMANDS: (&str, &str) = ("POST", "/api/items/{id}/commands");
pub const ITEM: (&str, &str) = ("GET", "/api/items/{id}");
pub const UPLOADS: (&str, &str) = ("POST", "/api/items/{id}/uploads");
pub const ATTACHMENT: (&str, &str) = ("GET", "/api/items/{id}/attachments/{at}");
pub const RENDERED: (&str, &str) = ("GET", "/api/items/{id}/attachments/{at}/rendered");
pub const NOTES: (&str, &str) = ("GET", "/api/items/{id}/attachments/{at}/notes");
pub const RENDER: (&str, &str) = ("POST", "/api/render");
pub const SYSTEM: (&str, &str) = ("GET", "/api/system");
pub const PUSH_POLICY: (&str, &str) = ("POST", "/api/repos/push-policy");
pub const SYNC: (&str, &str) = ("POST", "/api/repos/sync");
pub const READ_NOW: (&str, &str) = ("POST", "/api/orca/read-now");
pub const LOGIN: (&str, &str) = ("POST", "/api/repos/login");
pub const LOGINS: (&str, &str) = ("PUT", "/api/logins");
pub const EVENTS: (&str, &str) = ("GET", "/api/events");
pub const ACKS: (&str, &str) = ("POST", "/api/watch/acks");

const fn f(words: &'static [&'static str], route: (&'static str, &'static str)) -> Form {
    Form {
        words,
        route: Some(route),
        tag: None,
        group: None,
    }
}

/// A `CmdTag` form on the commands route.
const fn c(words: &'static [&'static str], tag: CmdTag) -> Form {
    Form {
        words,
        route: Some(COMMANDS),
        tag: Some(tag),
        group: None,
    }
}

const fn g(words: &'static [&'static str], group: &'static str, tag: CmdTag) -> Form {
    Form {
        words,
        route: Some(COMMANDS),
        tag: Some(tag),
        group: Some(group),
    }
}

const fn local(words: &'static [&'static str]) -> Form {
    Form {
        words,
        route: None,
        tag: None,
        group: None,
    }
}

pub const FORMS: &[Form] = &[
    local(&["help"]),
    local(&["--version"]),
    f(&["daemon", "status"], HEALTH),
    f(&["open"], TOKEN),
    f(&["session", "revoke"], SESSION),
    f(&["item", "list"], BOARD),
    Form {
        words: &["item", "create"],
        route: Some(CREATE),
        tag: Some(CmdTag::Create),
        group: None,
    },
    f(&["item", "show"], ITEM),
    f(&["item", "upload"], UPLOADS),
    f(&["item", "download"], ATTACHMENT),
    f(&["item", "render"], RENDERED),
    f(&["item", "notes"], NOTES),
    f(&["render"], RENDER),
    f(&["system"], SYSTEM),
    f(&["repo", "push"], PUSH_POLICY),
    f(&["repo", "sync"], SYNC),
    f(&["orca", "read-now"], READ_NOW),
    f(&["repo", "login"], LOGIN),
    f(&["logins", "set"], LOGINS),
    Form {
        words: &["watch"],
        route: Some(EVENTS),
        tag: None,
        group: Some("stream"),
    },
    Form {
        words: &["watch"],
        route: Some(ACKS),
        tag: None,
        group: Some("ack"),
    },
    c(&["item", "move"], CmdTag::Move),
    c(&["item", "start"], CmdTag::Start),
    c(&["item", "override"], CmdTag::Override),
    g(&["item", "edit"], "title", CmdTag::EditTitle),
    g(&["item", "edit"], "description", CmdTag::EditDescription),
    g(&["item", "edit"], "agent-model", CmdTag::EditAgentModel),
    g(&["item", "edit"], "effort", CmdTag::EditEffort),
    g(&["item", "edit"], "type", CmdTag::EditType),
    c(&["item", "dep", "add"], CmdTag::AddDependency),
    c(&["item", "dep", "rm"], CmdTag::RemoveDependency),
    c(&["item", "skips"], CmdTag::SetSkips),
    c(&["item", "auto-approve"], CmdTag::SetAutoApprove),
    c(&["item", "auto-merge"], CmdTag::SetAutoMerge),
    c(&["pr", "grant-merge"], CmdTag::GrantMerge),
    c(&["pr", "revoke-merge"], CmdTag::RevokeMerge),
    c(&["item", "attach"], CmdTag::AddAttachment),
    c(&["doc", "upload"], CmdTag::UploadDoc),
    c(&["doc", "submit"], CmdTag::SubmitDoc),
    c(&["doc", "approve"], CmdTag::ApproveDoc),
    g(&["item", "note"], "lines", CmdTag::AddNote),
    g(&["item", "note"], "edit", CmdTag::EditNote),
    g(&["item", "note"], "delete", CmdTag::DeleteNote),
    c(&["item", "request-changes"], CmdTag::RequestChanges),
    c(&["thread", "open"], CmdTag::OpenThread),
    c(&["thread", "reply"], CmdTag::Reply),
    c(&["thread", "resolve"], CmdTag::ResolveThread),
    c(&["thread", "reopen"], CmdTag::ReopenThread),
    c(&["item", "branch"], CmdTag::RecordBranch),
    c(&["item", "pushed"], CmdTag::RecordPush),
    c(&["review", "record"], CmdTag::RecordReview),
    c(&["qa", "cases"], CmdTag::RecordQaCases),
    c(&["qa", "case-review"], CmdTag::RecordCaseReview),
    c(&["qa", "run"], CmdTag::RecordRun),
    c(&["qa", "waive"], CmdTag::WaiveCase),
    c(&["pr", "ci"], CmdTag::RecordCi),
    c(&["pr", "conflict"], CmdTag::RecordConflict),
    c(&["pr", "merged"], CmdTag::RecordMerged),
    c(&["pr", "verdict"], CmdTag::RecordVerdict),
    c(&["item", "cleanup"], CmdTag::RecordCleanup),
    c(&["item", "end"], CmdTag::EndAssignment),
    c(&["item", "pause"], CmdTag::Pause),
    c(&["item", "resume"], CmdTag::Resume),
    c(&["item", "ruling"], CmdTag::RecordRuling),
];
