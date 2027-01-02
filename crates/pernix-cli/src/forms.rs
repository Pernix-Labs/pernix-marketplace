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
    /// Dispatched by `svc.rs`; `route` is the route it reaches as one step, `None` if none.
    pub svc: bool,
}

pub const HEALTH: (&str, &str) = ("GET", "/healthz");
pub const TOKEN: (&str, &str) = ("POST", "/api/session/token");
pub const SESSION: (&str, &str) = ("DELETE", "/api/session");
pub const BOARD: (&str, &str) = ("GET", "/api/board");
pub const SEARCH: (&str, &str) = ("GET", "/api/board/search");
pub const CREATE: (&str, &str) = ("POST", "/api/items");
pub const COMMANDS: (&str, &str) = ("POST", "/api/items/{id}/commands");
pub const ITEM: (&str, &str) = ("GET", "/api/items/{id}");
pub const START: (&str, &str) = ("POST", "/api/items/{id}/start");
pub const ROLE_START: (&str, &str) = ("POST", "/api/items/{id}/role-start");
pub const AGENTS: (&str, &str) = ("GET", "/api/agents");
pub const LIMIT: (&str, &str) = ("GET", "/api/limit");
pub const LIMIT_SET: (&str, &str) = ("PUT", "/api/limit");
pub const AUTO_MERGE_DEFAULT: (&str, &str) = ("GET", "/api/settings/auto-merge");
pub const AUTO_MERGE_DEFAULT_SET: (&str, &str) = ("PUT", "/api/settings/auto-merge");
pub const AUTO_APPROVE_DEFAULT: (&str, &str) = ("GET", "/api/settings/auto-approve");
pub const AUTO_APPROVE_DEFAULT_SET: (&str, &str) = ("PUT", "/api/settings/auto-approve");
pub const CARDS_PER_COLUMN: (&str, &str) = ("GET", "/api/settings/cards-per-column");
pub const CARDS_PER_COLUMN_SET: (&str, &str) = ("PUT", "/api/settings/cards-per-column");
pub const ROLE_AGENTS: (&str, &str) = ("GET", "/api/settings/role-agents");
pub const ROLE_AGENTS_SET: (&str, &str) = ("PUT", "/api/settings/role-agents");
pub const AI_HELP: (&str, &str) = ("GET", "/api/settings/form-help");
pub const AI_HELP_SET: (&str, &str) = ("PUT", "/api/settings/form-help");
pub const AI_HELP_STATE: (&str, &str) = ("GET", "/api/settings/form-help/state");
pub const HELP_CHATS: (&str, &str) = ("GET", "/api/settings/help-chats");
pub const HELP_CHATS_SET: (&str, &str) = ("PUT", "/api/settings/help-chats");
pub const OWN_MODELS: (&str, &str) = ("GET", "/api/settings/models");
pub const OWN_MODELS_SET: (&str, &str) = ("POST", "/api/settings/models");
pub const OWN_MODELS_REMOVE: (&str, &str) = ("DELETE", "/api/settings/models");
pub const LISTEN: (&str, &str) = ("GET", "/api/settings/listen");
pub const LISTEN_ADD: (&str, &str) = ("POST", "/api/settings/listen");
pub const LISTEN_REMOVE: (&str, &str) = ("DELETE", "/api/settings/listen");
pub const LISTEN_PAIR: (&str, &str) = ("POST", "/api/settings/listen/pair");
pub const READ: (&str, &str) = ("POST", "/api/items/{id}/threads/{th}/read");
pub const SEAL: (&str, &str) = ("GET", "/api/items/{id}/seal");
pub const RESTORE: (&str, &str) = ("POST", "/api/items/{id}/seal/restore");
pub const ITEM_PATH: (&str, &str) = ("GET", "/api/items/{id}/path");
pub const UPLOADS: (&str, &str) = ("POST", "/api/items/{id}/uploads");
pub const ATTACHMENT: (&str, &str) = ("GET", "/api/items/{id}/attachments/{at}");
pub const RENDERED: (&str, &str) = ("GET", "/api/items/{id}/attachments/{at}/rendered");
pub const NOTES: (&str, &str) = ("GET", "/api/items/{id}/attachments/{at}/notes");
pub const DESCRIPTION_NOTES: (&str, &str) = ("GET", "/api/items/{id}/description/notes");
pub const RENDER: (&str, &str) = ("POST", "/api/render");
pub const SYSTEM: (&str, &str) = ("GET", "/api/system");
pub const PUSH_POLICY: (&str, &str) = ("POST", "/api/repos/push-policy");
pub const SYNC: (&str, &str) = ("POST", "/api/repos/sync");
pub const MIGRATE: (&str, &str) = ("POST", "/api/repos/migrate");
pub const READ_NOW: (&str, &str) = ("POST", "/api/orca/read-now");
pub const LOGIN: (&str, &str) = ("POST", "/api/repos/login");
pub const LOGINS: (&str, &str) = ("PUT", "/api/logins");
pub const EVENTS: (&str, &str) = ("GET", "/api/events");
pub const ACKS: (&str, &str) = ("POST", "/api/watch/acks");
pub const DAEMON_STOP: (&str, &str) = ("POST", "/api/daemon/stop");
pub const DAG: (&str, &str) = ("POST", "/api/items/{id}/dag");
pub const DAG_SPEC: (&str, &str) = ("GET", "/api/items/{id}/dag/spec");
pub const PROJECT: (&str, &str) = ("GET", "/api/project");
pub const PROJECT_HISTORY: (&str, &str) = ("GET", "/api/project/history");
pub const PROJECT_COMMANDS: (&str, &str) = ("POST", "/api/project/commands");
pub const PROJECT_MIGRATE: (&str, &str) = ("POST", "/api/project/migrate");
pub const CONSULTATIONS: (&str, &str) = ("GET", "/api/items/{id}/consultations");
pub const CONSULT_POST: (&str, &str) = ("POST", "/api/items/{id}/consultations");
pub const CONSULT_STOP: (&str, &str) = ("POST", "/api/items/{id}/consultations/{cs}/stop");
pub const EXPERT_START: (&str, &str) = ("POST", "/api/items/{id}/expert-start");
pub const EXPERT_DRAFT: (&str, &str) = ("POST", "/api/experts/draft");
pub const EXPERT_AVAILABILITY: (&str, &str) = ("GET", "/api/experts/availability");
pub const ITEM_EXPERTS: (&str, &str) = ("GET", "/api/items/{id}/experts");
pub const ITEM_EXPERTS_POST: (&str, &str) = ("POST", "/api/items/{id}/experts");
pub const EXPERTS: (&str, &str) = ("GET", "/api/experts");
pub const EXPERT_COMMANDS: (&str, &str) = ("POST", "/api/experts/commands");
pub const EXPERT_SAVE: (&str, &str) = ("POST", "/api/experts/save");
pub const EXPERTS_ALL: (&str, &str) = ("GET", "/api/experts/all");
pub const PAUSES: (&str, &str) = ("POST", "/api/pauses");
pub const PAUSES_RESUME: (&str, &str) = ("POST", "/api/pauses/resume");
pub const MESSAGES: (&str, &str) = ("GET", "/api/messages");
pub const MESSAGE: (&str, &str) = ("GET", "/api/messages/{id}");
pub const MESSAGE_ASK: (&str, &str) = ("POST", "/api/messages/{id}/ask");
pub const MESSAGE_FINISH: (&str, &str) = ("POST", "/api/messages/{id}/finish");
pub const HELP: (&str, &str) = ("GET", "/api/help");
pub const HELP_SETUP: (&str, &str) = ("POST", "/api/help/setup");
pub const HELP_AGENTS: (&str, &str) = ("GET", "/api/help/agents");
pub const CHATS: (&str, &str) = ("GET", "/api/chats");
pub const CHAT_NEW: (&str, &str) = ("POST", "/api/chats");
pub const CHAT_SEARCH: (&str, &str) = ("GET", "/api/chats/search");
pub const CHAT: (&str, &str) = ("GET", "/api/chats/{id}");
pub const CHAT_DELETE: (&str, &str) = ("DELETE", "/api/chats/{id}");
pub const CHAT_MESSAGE: (&str, &str) = ("POST", "/api/chats/{id}/messages");
pub const CHAT_STOP: (&str, &str) = ("POST", "/api/chats/{id}/stop");
pub const CHAT_AGAIN: (&str, &str) = ("POST", "/api/chats/{id}/again");
pub const CHAT_ARCHIVE: (&str, &str) = ("POST", "/api/chats/{id}/archive");
pub const CHAT_ACTIVATE: (&str, &str) = ("POST", "/api/chats/{id}/activate");
pub const CHAT_AGENT: (&str, &str) = ("PUT", "/api/chats/{id}/agent");
pub const CHAT_SEEN: (&str, &str) = ("POST", "/api/chats/{id}/seen");
pub const CHAT_REPLY: (&str, &str) = ("POST", "/api/chats/{id}/reply");

const fn f(words: &'static [&'static str], route: (&'static str, &'static str)) -> Form {
    Form {
        words,
        route: Some(route),
        tag: None,
        group: None,
        svc: false,
    }
}

/// A `CmdTag` form on the commands route.
const fn c(words: &'static [&'static str], tag: CmdTag) -> Form {
    Form {
        words,
        route: Some(COMMANDS),
        tag: Some(tag),
        group: None,
        svc: false,
    }
}

const fn g(words: &'static [&'static str], group: &'static str, tag: CmdTag) -> Form {
    Form {
        words,
        route: Some(COMMANDS),
        tag: Some(tag),
        group: Some(group),
        svc: false,
    }
}

/// A `ProjectCommand` kind on the project commands route (D9).
const fn p(words: &'static [&'static str], kind: &'static str) -> Form {
    Form {
        words,
        route: Some(PROJECT_COMMANDS),
        tag: None,
        group: Some(kind),
        svc: false,
    }
}

/// A `ProjectCommand` kind on the global experts route (global experts D4).
const fn ge(words: &'static [&'static str], kind: &'static str) -> Form {
    Form {
        words,
        route: Some(EXPERT_COMMANDS),
        tag: None,
        group: Some(kind),
        svc: false,
    }
}

const fn local(words: &'static [&'static str]) -> Form {
    Form {
        words,
        route: None,
        tag: None,
        group: None,
        svc: false,
    }
}

const fn svc(words: &'static [&'static str], route: Option<(&'static str, &'static str)>) -> Form {
    Form {
        words,
        route,
        tag: None,
        group: None,
        svc: true,
    }
}

pub const FORMS: &[Form] = &[
    local(&["help"]),
    local(&["--version"]),
    local(&["worker", "dispose"]),
    local(&["worker", "sweep"]),
    local(&["worker", "rm-worktree"]),
    local(&["spec", "validate"]),
    Form {
        words: &["spec", "render"],
        route: None,
        tag: None,
        group: Some("phase"),
        svc: false,
    },
    f(&["spec", "render"], DAG_SPEC),
    f(&["spec", "materialize"], DAG),
    f(&["spec", "event", "impl-done"], DAG),
    f(&["spec", "event", "verify-done"], DAG),
    c(&["spec", "event", "override"], CmdTag::Dag),
    f(&["spec", "status"], ITEM),
    svc(&["daemon", "status"], Some(HEALTH)),
    svc(&["daemon", "install"], None),
    svc(&["daemon", "uninstall"], None),
    svc(&["daemon", "start"], None),
    svc(&["daemon", "stop"], Some(DAEMON_STOP)),
    svc(&["daemon", "restart"], None),
    f(&["open"], TOKEN),
    Form {
        words: &["open"],
        route: Some(LISTEN_PAIR),
        tag: None,
        group: Some("addr"),
        svc: false,
    },
    f(&["session", "revoke"], SESSION),
    f(&["item", "list"], BOARD),
    Form {
        words: &["item", "list"],
        route: Some(SEARCH),
        tag: None,
        group: Some("text"),
        svc: false,
    },
    Form {
        words: &["item", "create"],
        route: Some(CREATE),
        tag: Some(CmdTag::Create),
        group: None,
        svc: false,
    },
    f(&["item", "show"], ITEM),
    f(&["item", "seal"], SEAL),
    f(&["item", "restore"], RESTORE),
    f(&["item", "path"], ITEM_PATH),
    f(&["item", "upload"], UPLOADS),
    f(&["item", "download"], ATTACHMENT),
    f(&["item", "render"], RENDERED),
    f(&["item", "notes"], NOTES),
    Form {
        words: &["item", "notes"],
        route: Some(DESCRIPTION_NOTES),
        tag: None,
        group: Some("description"),
        svc: false,
    },
    f(&["render"], RENDER),
    f(&["system"], SYSTEM),
    f(&["agents"], AGENTS),
    f(&["limit"], LIMIT),
    f(&["limit", "set"], LIMIT_SET),
    f(&["settings", "auto-merge"], AUTO_MERGE_DEFAULT),
    Form {
        words: &["settings", "auto-merge"],
        route: Some(AUTO_MERGE_DEFAULT_SET),
        tag: None,
        group: Some("set"),
        svc: false,
    },
    f(&["settings", "auto-approve"], AUTO_APPROVE_DEFAULT),
    Form {
        words: &["settings", "auto-approve"],
        route: Some(AUTO_APPROVE_DEFAULT_SET),
        tag: None,
        group: Some("set"),
        svc: false,
    },
    f(&["settings", "cards-per-column"], CARDS_PER_COLUMN),
    Form {
        words: &["settings", "cards-per-column"],
        route: Some(CARDS_PER_COLUMN_SET),
        tag: None,
        group: Some("set"),
        svc: false,
    },
    f(&["settings", "role-agents"], ROLE_AGENTS),
    f(&["settings", "role-agent"], ROLE_AGENTS_SET),
    // Form help reads both GET routes; `group` tells the state row apart (assist-agent D8).
    f(&["settings", "form-help"], AI_HELP),
    Form {
        words: &["settings", "form-help"],
        route: Some(AI_HELP_STATE),
        tag: None,
        group: Some("state"),
        svc: false,
    },
    Form {
        words: &["settings", "form-help"],
        route: Some(AI_HELP_SET),
        tag: None,
        group: Some("set"),
        svc: false,
    },
    f(&["settings", "help-chats"], HELP_CHATS),
    Form {
        words: &["settings", "help-chats"],
        route: Some(HELP_CHATS_SET),
        tag: None,
        group: Some("set"),
        svc: false,
    },
    f(&["settings", "models"], OWN_MODELS),
    f(&["settings", "models", "add"], OWN_MODELS_SET),
    f(&["settings", "models", "rm"], OWN_MODELS_REMOVE),
    f(&["settings", "listen"], LISTEN),
    f(&["settings", "listen", "add"], LISTEN_ADD),
    f(&["settings", "listen", "remove"], LISTEN_REMOVE),
    f(&["repo", "push"], PUSH_POLICY),
    f(&["repo", "sync"], SYNC),
    // migrate R11.2: `Cmd::Migrate`, no `CmdTag` (its own route).
    f(&["migrate"], MIGRATE),
    // project-store D10: the plan.md charter and rulings.
    Form {
        words: &["migrate"],
        route: Some(PROJECT_MIGRATE),
        tag: None,
        group: Some("project"),
        svc: false,
    },
    f(&["project", "show"], PROJECT),
    f(&["project", "charter"], PROJECT),
    f(&["project", "rulings"], PROJECT),
    f(&["project", "context"], PROJECT),
    f(&["project", "context", "show"], PROJECT),
    f(&["project", "history"], PROJECT_HISTORY),
    p(&["project", "charter", "edit"], "save-charter"),
    p(&["project", "ruling", "add"], "add-ruling"),
    p(&["project", "ruling", "retire"], "retire-ruling"),
    p(&["project", "context", "add"], "add-context"),
    p(&["project", "context", "rm"], "remove-context"),
    p(&["project", "context", "note"], "add-note"),
    p(&["project", "role-agent"], "set-role-agent"),
    // expert-projects D10: add, edit and rm of a project save over `POST /api/experts/save`.
    // Add, edit and rm also read the agent matrix and the project before they write: the
    // routes the table already has, not rows of their own.
    f(&["expert", "add"], EXPERT_SAVE),
    f(&["expert", "edit"], EXPERT_SAVE),
    f(&["expert", "rm"], EXPERT_SAVE),
    // R10.7: the removed copy command sends nothing.
    local(&["expert", "copy"]),
    // expert-projects D10: an id of `edit` and `rm` is read from the list of all experts.
    f(&["expert", "edit"], EXPERTS_ALL),
    f(&["expert", "rm"], EXPERTS_ALL),
    // global-experts D4, D9: `--global` writes take the global route.
    ge(&["expert", "add"], "add-expert"),
    ge(&["expert", "edit"], "edit-expert"),
    ge(&["expert", "rm"], "rm-expert"),
    // global-experts D8: `show` and `list` read the lookup of the project, the item or the global ones.
    f(&["expert", "show"], EXPERTS),
    f(&["expert", "list"], EXPERTS),
    // expert-projects D10: `list --all` reads every expert in one request; a project `list` and
    // `show` read the copies and places of each expert from it too.
    f(&["expert", "list"], EXPERTS_ALL),
    f(&["expert", "show"], EXPERTS_ALL),
    // expert-settings D9: `show` reads availability too; the route needs a row, and `list` is its own.
    f(&["expert", "list"], EXPERT_AVAILABILITY),
    // it_6ecb454421 D11: `list --item` reads the item's experts; the three verbs post them.
    f(&["expert", "list"], ITEM_EXPERTS),
    f(&["expert", "assign"], ITEM_EXPERTS_POST),
    f(&["expert", "change"], ITEM_EXPERTS_POST),
    f(&["expert", "unassign"], ITEM_EXPERTS_POST),
    f(&["expert", "draft"], EXPERT_DRAFT),
    f(&["expert", "log"], CONSULTATIONS),
    f(&["expert", "verify"], CONSULTATIONS),
    // experts D2, D6a: `ask` reads the expert's start (the one route that hands out its
    // instructions) and posts the turn's lines; `wait` posts the end; `stop` the stop route.
    f(&["expert", "ask"], CONSULT_POST),
    Form {
        words: &["expert", "ask"],
        route: Some(EXPERT_START),
        tag: None,
        group: Some("start"),
        svc: false,
    },
    f(&["expert", "wait"], CONSULT_POST),
    f(&["expert", "stop"], CONSULT_STOP),
    f(&["project", "pause"], PAUSES),
    f(&["project", "resume"], PAUSES_RESUME),
    f(&["orca", "read-now"], READ_NOW),
    f(&["repo", "login"], LOGIN),
    f(&["logins", "set"], LOGINS),
    f(&["message", "list"], MESSAGES),
    f(&["message", "show"], MESSAGE),
    f(&["message", "ask"], MESSAGE_ASK),
    f(&["message", "finish"], MESSAGE_FINISH),
    // Help chats (R7): `chat setup --status` reads both GET routes, as `form-help` does.
    f(&["chat", "setup"], HELP_SETUP),
    Form {
        words: &["chat", "setup"],
        route: Some(HELP),
        tag: None,
        group: Some("status"),
        svc: false,
    },
    Form {
        words: &["chat", "setup"],
        route: Some(HELP_AGENTS),
        tag: None,
        group: Some("agents"),
        svc: false,
    },
    f(&["chat", "new"], CHAT_NEW),
    f(&["chat", "send"], CHAT_MESSAGE),
    f(&["chat", "list"], CHATS),
    // `chat read` sends `seen` after it prints, for the human only: a write, so its own row.
    f(&["chat", "read"], CHAT),
    Form {
        words: &["chat", "read"],
        route: Some(CHAT_SEEN),
        tag: None,
        group: Some("seen"),
        svc: false,
    },
    f(&["chat", "search"], CHAT_SEARCH),
    f(&["chat", "archive"], CHAT_ARCHIVE),
    f(&["chat", "activate"], CHAT_ACTIVATE),
    f(&["chat", "stop"], CHAT_STOP),
    f(&["chat", "again"], CHAT_AGAIN),
    f(&["chat", "delete"], CHAT_DELETE),
    f(&["chat", "agent"], CHAT_AGENT),
    f(&["chat", "reply"], CHAT_REPLY),
    Form {
        words: &["watch"],
        route: Some(EVENTS),
        tag: None,
        group: Some("stream"),
        svc: false,
    },
    Form {
        words: &["watch"],
        route: Some(ACKS),
        tag: None,
        group: Some("ack"),
        svc: false,
    },
    c(&["item", "move"], CmdTag::Move),
    c(&["item", "start"], CmdTag::Start),
    // Record-only receipt form with `--restart --cause` (Q7 b1).
    g(&["item", "start"], "restart", CmdTag::Restart),
    Form {
        words: &["item", "start"],
        route: Some(START),
        tag: None,
        group: Some("flow"),
        svc: false,
    },
    f(&["role", "start"], ROLE_START),
    // `--use-agent`: its history line, once the agent runs.
    Form {
        words: &["role", "start"],
        route: Some(COMMANDS),
        tag: None,
        group: Some("use-agent"),
        svc: false,
    },
    c(&["item", "request-start"], CmdTag::RequestStart),
    c(&["item", "cancel-start"], CmdTag::CancelStartRequest),
    c(&["item", "override"], CmdTag::Override),
    c(&["item", "wait"], CmdTag::Wait),
    g(&["item", "edit"], "title", CmdTag::EditTitle),
    g(&["item", "edit"], "description", CmdTag::EditDescription),
    g(&["item", "edit"], "agent-model", CmdTag::EditAgentModel),
    g(&["item", "edit"], "effort", CmdTag::EditEffort),
    g(&["item", "edit"], "type", CmdTag::EditType),
    g(&["item", "edit"], "priority", CmdTag::EditPriority),
    g(&["item", "edit"], "size", CmdTag::EditSize),
    g(&["item", "edit"], "category", CmdTag::EditCategory),
    c(&["item", "dep", "add"], CmdTag::AddDependency),
    c(&["item", "dep", "rm"], CmdTag::RemoveDependency),
    c(&["item", "skips"], CmdTag::SetSkips),
    c(&["item", "qa"], CmdTag::DeclareQa),
    c(&["item", "auto-approve"], CmdTag::SetAutoApprove),
    c(&["item", "auto-merge"], CmdTag::SetAutoMerge),
    c(&["pr", "grant-merge"], CmdTag::GrantMerge),
    c(&["pr", "revoke-merge"], CmdTag::RevokeMerge),
    c(&["item", "attach"], CmdTag::AddAttachment),
    c(&["doc", "upload"], CmdTag::UploadDoc),
    c(&["doc", "submit"], CmdTag::SubmitDoc),
    c(&["doc", "approve"], CmdTag::ApproveDoc),
    c(&["doc", "decide"], CmdTag::DecideDoc),
    g(&["item", "note"], "lines", CmdTag::AddNote),
    g(&["item", "note"], "edit", CmdTag::EditNote),
    g(&["item", "note"], "delete", CmdTag::DeleteNote),
    c(&["item", "request-changes"], CmdTag::RequestChanges),
    c(&["thread", "open"], CmdTag::OpenThread),
    c(&["thread", "reply"], CmdTag::Reply),
    c(&["thread", "resolve"], CmdTag::ResolveThread),
    c(&["thread", "reopen"], CmdTag::ReopenThread),
    f(&["thread", "read"], READ),
    c(&["item", "branch"], CmdTag::RecordBranch),
    c(&["item", "pushed"], CmdTag::RecordPush),
    // `--pr` links the open PR (E8).
    g(&["item", "pushed"], "pr", CmdTag::RecordPr),
    c(&["item", "dispatched"], CmdTag::RecordDispatch),
    c(&["review", "record"], CmdTag::RecordReview),
    c(&["qa", "run"], CmdTag::RecordRun),
    c(&["qa", "waive"], CmdTag::WaiveCase),
    c(&["spike", "report"], CmdTag::RecordSpikeReport),
    c(&["spike", "accept"], CmdTag::AcceptSpike),
    c(&["pr", "ci"], CmdTag::RecordCi),
    c(&["pr", "conflict"], CmdTag::RecordConflict),
    c(&["pr", "merged"], CmdTag::RecordMerged),
    c(&["pr", "verdict"], CmdTag::RecordVerdict),
    c(&["pr", "merge"], CmdTag::RequestMerge),
    c(&["pr", "merge-refused"], CmdTag::RecordMergeRefused),
    c(&["item", "cleanup"], CmdTag::RecordCleanup),
    c(&["item", "end"], CmdTag::EndAssignment),
    c(&["item", "pause"], CmdTag::Pause),
    c(&["item", "resume"], CmdTag::Resume),
    c(&["item", "ruling"], CmdTag::RecordRuling),
    c(&["item", "role-agent"], CmdTag::SetRoleAgent),
];
