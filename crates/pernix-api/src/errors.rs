//! `ApiError` -> status + `wire::Error` (R6.5).

use std::borrow::Cow;

use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, HeaderValue};
use axum::response::{IntoResponse, Response};
use pernix_engine::CoreError;
use pernix_engine::events::store_code;
use pernix_engine::verify::NotVerified;
use pernix_model::wire::{
    AuthReason, Error, ErrorDetail, ErrorKind, ExpertSaveCode, ListenRefusal, StoreErrorView,
    VerifyReason,
};
use pernix_model::{ChatRefusal, ConsultRefusal, DagRefusal, ImageReject, RuleError};

/// `tab-not-open`: an unattended agent may not open the tab itself, so it reads its way out here.
/// CLI text and `--json` print it whole. The watch state line cuts it at 200 chars, so what the
/// agent must do comes first.
const NO_TAB: &str = "actor not verified: this terminal has no open tab in Orca. Agent: run it \
    once more, then tell whoever started you (orca orchestration send; a human: in your \
    terminal). Never run orca terminal switch. Without a tab Pernix cannot check who is calling. \
    Keep your files. Send type escalation, naming tab-not-open and your terminal handle, so they \
    start another terminal. orca terminal switch is for the human's request only";

/// `no-row`, the pane has a row with another handle: Orca gave the terminal a new handle (R5.7).
const MOVED: &str = "actor not verified: Orca gave this terminal a new handle, probably at an \
    Orca restart. Pernix cannot prove that you are the agent that used the old one. Worker or \
    coordinator: tell whoever started you (orca orchestration send), then stop. Foreman: tell \
    the human. A new session needs a NEW terminal: this one keeps the old handle. Never change \
    the claim variables and never retry as another identity.";

/// Orca did not answer in time: the state is unknown, a retry can succeed (it_ed724e9415).
const RETRY_ONCE: &str = "actor not verified: Orca did not answer in time. Agent: retry once; if \
    it fails again, tell whoever started you (orca orchestration send), then stop. Human: retry \
    once, then use the web UI. Never change the claim variables and never retry as another \
    identity.";

/// `no-row`, neither the handle nor the pane is listed by Orca (R5.8).
const GONE: &str = "actor not verified: Orca no longer lists this terminal, neither its handle \
    nor its pane. Worker or coordinator: tell whoever started you (orca orchestration send), \
    then stop. Foreman: tell the human. A new session needs a NEW terminal: this one keeps the \
    old handle. Never change the claim variables and never retry as another identity.";

#[derive(Debug)]
pub enum ApiError {
    Core(CoreError),
    Auth(AuthReason),
    NotVerified(NotVerified),
    BadRequest(&'static str),
    /// Request body that failed to deserialize; carries the serde error (P2 parser error).
    Body(Box<str>),
    Image(ImageReject),
    NotFound(Box<str>),
    TooLarge(u64),
    /// A DAG plan answer of `size` bytes over `limit` (it_088b21836c): 413 naming what repeats.
    PlanTooLarge {
        size: u64,
        limit: u64,
    },
    Unavailable(&'static str),
    /// Another form's prompt-box run is open (expert-settings D4): 409.
    DraftBusy,
    /// The agent is not found on this computer (expert-settings D2, assist-agent D4): 503.
    AgentMissing(Box<str>),
    /// The Form help agent left the list (assist-agent D7): 409.
    AiHelpAgent(Box<str>),
    /// `Host` mismatch: 421, no body.
    Misdirected,
}

/// Unknown ids named by a rule error are `not-found` with the id (R6.6).
fn unknown_id(e: &RuleError) -> Option<String> {
    match e {
        RuleError::UnknownItem(id) => Some(id.to_string()),
        RuleError::UnknownThread(id) => Some(id.to_string()),
        RuleError::UnknownNote(id) => Some(id.to_string()),
        RuleError::UnknownAttachment(id) => Some(id.to_string()),
        _ => None,
    }
}

fn rule_status(e: &RuleError) -> StatusCode {
    match e {
        RuleError::ActorNotAllowed { .. }
        | RuleError::HumanOnly { .. }
        | RuleError::ExpertsWho
        | RuleError::ExpertAssignWho
        | RuleError::Consult {
            code: ConsultRefusal::StopWho | ConsultRefusal::ExpertAsksExpert,
        }
        | RuleError::NotIndependent { .. } => StatusCode::FORBIDDEN,
        RuleError::Text(_)
        | RuleError::Id(_)
        | RuleError::BodyTooLarge { .. }
        | RuleError::ImageRejected { .. }
        | RuleError::AttachmentTooLarge { .. }
        | RuleError::LineRangeInvalid
        | RuleError::OwnModel(_) => StatusCode::UNPROCESSABLE_ENTITY,
        RuleError::Dag(r) if matches!(**r, DagRefusal::TasksInvalid { .. }) => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
        RuleError::Chat(code) => match **code {
            ChatRefusal::BadSource { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            ChatRefusal::ReadOnly => StatusCode::FORBIDDEN,
            _ => StatusCode::CONFLICT,
        },
        RuleError::Listen { code } => match code {
            ListenRefusal::InvalidAddress | ListenRefusal::AddressNotAllowed => {
                StatusCode::UNPROCESSABLE_ENTITY
            }
            ListenRefusal::LoopbackOnly => StatusCode::FORBIDDEN,
            ListenRefusal::NotConfigured => StatusCode::NOT_FOUND,
            ListenRefusal::AlreadyOn
            | ListenRefusal::LoopbackFixed
            | ListenRefusal::Duplicate
            | ListenRefusal::TooMany
            | ListenRefusal::UnencryptedNotAllowed
            | ListenRefusal::NotServing => StatusCode::CONFLICT,
        },
        _ if unknown_id(e).is_some() => StatusCode::NOT_FOUND,
        _ => StatusCode::CONFLICT,
    }
}

/// Every `StoreError` code (no store edge here, so by name). Only transient ones say retry.
fn store_status(code: &str) -> StatusCode {
    match code {
        // Retry later.
        "locked" | "git-busy" | "io" | "git-timeout" | "git" | "network" | "push-raced" => {
            StatusCode::SERVICE_UNAVAILABLE
        }
        // Repo state or setup the human must change first.
        "sealed"
        | "not-own-item"
        | "tampered"
        | "late-for-sealed"
        | "not-a-repo"
        | "bare-repo"
        | "git-missing"
        | "git-unsupported"
        | "path-occupied"
        | "foreign-branch"
        | "branch-checked-out-elsewhere"
        | "schema-too-new"
        | "user-unset"
        | "identity-unset"
        | "auth-failed"
        | "credentials-needed"
        | "push-rejected"
        | "not-tampered"
        | "unclean"
        | "seal-source-missing"
        | "restore-incomplete"
        | "stale-charter" => StatusCode::CONFLICT,
        "bad-login" => StatusCode::UNPROCESSABLE_ENTITY,
        "not-found" => StatusCode::NOT_FOUND,
        "too-large" | "frontmatter-too-large" => StatusCode::PAYLOAD_TOO_LARGE,
        // `corrupt`, `duplicate-item`, a report variant, or a code added without a row here.
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl ApiError {
    pub fn status(&self) -> StatusCode {
        match self {
            ApiError::Core(CoreError::Rule(e)) => rule_status(e),
            ApiError::Core(CoreError::Store(e) | CoreError::StillClosed(e, _)) => {
                store_status(&store_code(e))
            }
            ApiError::Core(CoreError::ChannelNotAllowed(_)) | ApiError::NotVerified(_) => {
                StatusCode::FORBIDDEN
            }
            // expert-projects D6: a name, a project or a global expert that is not there is 409;
            // a project that cannot be written now, or nothing saved, is 503.
            ApiError::Core(CoreError::ExpertSave(r)) => match r.code {
                ExpertSaveCode::NameTaken
                | ExpertSaveCode::NoProject
                | ExpertSaveCode::NoNewGlobal
                | ExpertSaveCode::NotInProject => StatusCode::CONFLICT,
                ExpertSaveCode::NotWritable | ExpertSaveCode::NothingSaved => {
                    StatusCode::SERVICE_UNAVAILABLE
                }
            },
            ApiError::Core(
                CoreError::BadRequest(_) | CoreError::BadValue { .. } | CoreError::AmbiguousRepo(_),
            )
            | ApiError::BadRequest(_)
            | ApiError::Body(_) => StatusCode::BAD_REQUEST,
            ApiError::Core(
                CoreError::NotFound(_)
                | CoreError::NoRepo(_)
                | CoreError::NoWatch
                | CoreError::NoEntry(_),
            )
            | ApiError::NotFound(_) => StatusCode::NOT_FOUND,
            ApiError::Core(
                CoreError::Unavailable(_) | CoreError::Pending(_) | CoreError::Closed(_),
            )
            | ApiError::Unavailable(_)
            | ApiError::AgentMissing(_) => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::DraftBusy | ApiError::AiHelpAgent(_) => StatusCode::CONFLICT,
            ApiError::Auth(AuthReason::BadOrigin) => StatusCode::FORBIDDEN,
            ApiError::Auth(_) => StatusCode::UNAUTHORIZED,
            ApiError::Image(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::TooLarge(_) | ApiError::PlanTooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
            ApiError::Misdirected => StatusCode::MISDIRECTED_REQUEST,
        }
    }

    /// The JSON body; `None` for `Misdirected`.
    pub fn body(&self) -> Option<Vec<u8>> {
        let image;
        let code;
        let id;
        let msg;
        let (kind, detail, message): (ErrorKind, ErrorDetail<'_>, &str) = match self {
            ApiError::Misdirected => return None,
            ApiError::Core(CoreError::Rule(e)) => {
                msg = e.to_string();
                match unknown_id(e) {
                    Some(i) => {
                        id = i;
                        (ErrorKind::NotFound, ErrorDetail::NotFound { id: &id }, &msg)
                    }
                    None => (ErrorKind::Rule, ErrorDetail::Rule(Cow::Borrowed(e)), &msg),
                }
            }
            ApiError::Image(reason) => {
                image = RuleError::ImageRejected { reason: *reason };
                msg = image.to_string();
                (
                    ErrorKind::Rule,
                    ErrorDetail::Rule(Cow::Borrowed(&image)),
                    &msg,
                )
            }
            ApiError::Core(CoreError::Store(e) | CoreError::StillClosed(e, _)) => {
                code = store_code(e);
                let (item, path) = pernix_engine::store_error_at(e);
                let view = StoreErrorView {
                    code: &code,
                    item,
                    path: path.and_then(std::path::Path::to_str).map(Into::into),
                };
                // R4.6: restore refusals carry their text (item-relative paths, next step);
                // a stale charter save names the current version (project-store D4); a repo that
                // `repo login` leaves closed names its reason and next step (it_dd45ee26dc).
                msg = match code.as_str() {
                    _ if let ApiError::Core(CoreError::StillClosed(_, t)) = self => t.to_string(),
                    "not-tampered"
                    | "unclean"
                    | "seal-source-missing"
                    | "restore-incomplete"
                    | "stale-charter"
                    | "schema-too-new" => e.to_string(),
                    _ => code.clone(),
                };
                (ErrorKind::Store, ErrorDetail::Store(view), &msg)
            }
            ApiError::Core(CoreError::ExpertSave(r)) => {
                msg = r.code.as_str().to_owned();
                (
                    ErrorKind::ExpertSave,
                    ErrorDetail::ExpertSave(r.clone()),
                    &msg,
                )
            }
            ApiError::Core(CoreError::ChannelNotAllowed(c)) => (
                ErrorKind::ChannelNotAllowed,
                ErrorDetail::ChannelNotAllowed {
                    kind: c.kind,
                    channel: c.channel,
                },
                "command not allowed on this channel",
            ),
            ApiError::NotVerified(n) => (
                ErrorKind::NotVerified,
                ErrorDetail::NotVerified {
                    reason: n.reason,
                    data_age_ms: n.data_age_ms,
                },
                match (&n.reason, n.moved) {
                    (VerifyReason::TabNotOpen, _) => NO_TAB,
                    (VerifyReason::NoRow, true) => MOVED,
                    (VerifyReason::NoRow, false) => GONE,
                    (VerifyReason::AgentStateUnknown | VerifyReason::OrcaUnavailable, _) => {
                        RETRY_ONCE
                    }
                    _ => "actor not verified",
                },
            ),
            ApiError::Core(CoreError::BadRequest(f)) | ApiError::BadRequest(f) => (
                ErrorKind::BadRequest,
                ErrorDetail::BadRequest {
                    field: f,
                    reason: None,
                },
                "bad request",
            ),
            ApiError::Body(e) => (
                ErrorKind::BadRequest,
                ErrorDetail::BadRequest {
                    field: "body",
                    reason: Some(e),
                },
                "bad request",
            ),
            ApiError::Core(CoreError::BadValue { field, reason }) => (
                ErrorKind::BadRequest,
                ErrorDetail::BadRequest {
                    field,
                    reason: Some(reason),
                },
                *reason,
            ),
            ApiError::Core(CoreError::AmbiguousRepo(m)) => (
                ErrorKind::BadRequest,
                ErrorDetail::BadRequest {
                    field: "repo",
                    reason: Some(m),
                },
                m,
            ),
            ApiError::Core(CoreError::NotFound(i)) => {
                id = i.to_string();
                (
                    ErrorKind::NotFound,
                    ErrorDetail::NotFound { id: &id },
                    "not found",
                )
            }
            ApiError::Core(CoreError::NoRepo(i)) | ApiError::NotFound(i) => (
                ErrorKind::NotFound,
                ErrorDetail::NotFound { id: i },
                "not found",
            ),
            ApiError::Core(CoreError::NoEntry(i)) => (
                ErrorKind::NotFound,
                ErrorDetail::NotFound { id: i },
                "not found",
            ),
            ApiError::Core(CoreError::NoWatch) => (
                ErrorKind::NotFound,
                ErrorDetail::NotFound { id: "watch" },
                "not found",
            ),
            ApiError::Core(CoreError::Unavailable(r)) | ApiError::Unavailable(r) => (
                ErrorKind::Unavailable,
                ErrorDetail::Unavailable { reason: r },
                "unavailable",
            ),
            ApiError::DraftBusy => (
                ErrorKind::DraftBusy,
                ErrorDetail::Unavailable { reason: "draft" },
                "another fill-in is running",
            ),
            ApiError::AgentMissing(agent) => {
                msg = format!("{agent} is not found on this computer");
                (
                    ErrorKind::AgentMissing,
                    ErrorDetail::Unavailable { reason: agent },
                    &msg,
                )
            }
            ApiError::AiHelpAgent(agent) => {
                let name = match &**agent {
                    "claude" => "Claude",
                    "codex" => "Codex",
                    other => other,
                };
                msg = format!("Form help no longer works with {name}.");
                (
                    ErrorKind::AiHelpAgent,
                    ErrorDetail::Unavailable { reason: agent },
                    &msg,
                )
            }
            ApiError::Core(CoreError::Pending(r)) => {
                msg = format!("{r} (still opening, retry in a moment)");
                (
                    ErrorKind::Unavailable,
                    ErrorDetail::Unavailable { reason: r },
                    &msg,
                )
            }
            // The reason and the next step are the message (it_dd45ee26dc).
            ApiError::Core(CoreError::Closed(r)) => (
                ErrorKind::Unavailable,
                ErrorDetail::Unavailable { reason: r },
                &**r,
            ),
            ApiError::Auth(r) => (
                ErrorKind::Auth,
                ErrorDetail::Auth(*r),
                match r {
                    AuthReason::LinkInvalid => "this link no longer works",
                    AuthReason::NoSession => "session ended",
                    _ => "not authorized",
                },
            ),
            ApiError::TooLarge(limit) => (
                ErrorKind::TooLarge,
                ErrorDetail::TooLarge { limit: *limit },
                "body too large",
            ),
            ApiError::PlanTooLarge { size, limit } => {
                msg = format!(
                    "plan of {size} bytes, over the limit of {limit} bytes; every task repeats \
                     the `## All tasks` of tasks.md and `.claude/orca-spec/standards.md`: \
                     shorten those"
                );
                (
                    ErrorKind::TooLarge,
                    ErrorDetail::TooLarge { limit: *limit },
                    &msg,
                )
            }
        };
        let e = Error {
            kind,
            detail,
            message,
        };
        Some(serde_json::to_vec(&e).unwrap_or_default())
    }
}

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> ApiError {
        ApiError::Core(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        match self.body() {
            None => status.into_response(),
            Some(b) => {
                let mut r = (status, b).into_response();
                r.headers_mut()
                    .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
                r
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use pernix_engine::channels::ChannelNotAllowed;
    use pernix_model::text::TextField;
    use pernix_model::wire::{CmdTag, VerifyReason};
    use pernix_model::{Channel, ItemId, TextError};

    use super::*;

    fn json(e: &ApiError) -> serde_json::Value {
        serde_json::from_slice(&e.body().unwrap()).unwrap()
    }

    /// listen-addresses design "Messages": each code's HTTP status, kind `rule`, its text.
    #[test]
    fn listen_status_table() {
        use ListenRefusal as L;
        for (code, status) in [
            (L::AlreadyOn, 409),
            (L::LoopbackFixed, 409),
            (L::InvalidAddress, 422),
            (L::AddressNotAllowed, 422),
            (L::Duplicate, 409),
            (L::TooMany, 409),
            (L::UnencryptedNotAllowed, 409),
            (L::LoopbackOnly, 403),
            (L::NotServing, 409),
            (L::NotConfigured, 404),
        ] {
            let e = ApiError::Core(CoreError::Rule(RuleError::Listen { code }));
            assert_eq!(e.status().as_u16(), status, "{code:?}");
            assert_eq!(json(&e)["kind"], "rule", "{code:?}");
            assert_eq!(json(&e)["message"], code.to_string(), "{code:?}");
        }
    }

    #[test]
    fn status_table() {
        let cases: Vec<(ApiError, u16, &str)> = vec![
            (
                ApiError::Core(CoreError::Rule(RuleError::ItemTerminal)),
                409,
                "rule",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::IdempotencyConflict)),
                409,
                "rule",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::LineRangeInvalid)),
                422,
                "rule",
            ),
            // Review API-4: who may not is 403, a turn state is 409.
            (
                ApiError::Core(CoreError::Rule(RuleError::Consult {
                    code: ConsultRefusal::StopWho,
                })),
                403,
                "rule",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::Consult {
                    code: ConsultRefusal::TurnOpen,
                })),
                409,
                "rule",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::Text(TextError::Shape {
                    field: TextField::Title,
                }))),
                422,
                "rule",
            ),
            (ApiError::Image(ImageReject::MediaType), 422, "rule"),
            (
                ApiError::Core(CoreError::Rule(RuleError::Dag(Box::new(
                    DagRefusal::NotMaterialized,
                )))),
                409,
                "rule",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::Dag(Box::new(
                    DagRefusal::TasksInvalid {
                        errors: 1,
                        first: Box::new([]),
                    },
                )))),
                422,
                "rule",
            ),
            (
                ApiError::Core(CoreError::ChannelNotAllowed(ChannelNotAllowed {
                    kind: CmdTag::Override,
                    channel: Channel::CliTerminal,
                })),
                403,
                "channel-not-allowed",
            ),
            (
                ApiError::NotVerified(NotVerified {
                    reason: VerifyReason::PeerUnknown,
                    data_age_ms: None,
                    moved: false,
                }),
                403,
                "not-verified",
            ),
            (ApiError::Auth(AuthReason::BadToken), 401, "auth"),
            (ApiError::Auth(AuthReason::NoSession), 401, "auth"),
            (ApiError::Auth(AuthReason::BadOrigin), 403, "auth"),
            (ApiError::BadRequest("via"), 400, "bad-request"),
            (
                ApiError::Core(CoreError::AmbiguousRepo("repo name x matches a, b".into())),
                400,
                "bad-request",
            ),
            (ApiError::NotFound("it_x".into()), 404, "not-found"),
            (
                ApiError::Core(CoreError::NoRepo("r".into())),
                404,
                "not-found",
            ),
            (ApiError::TooLarge(64), 413, "too-large"),
            (ApiError::Unavailable("orca"), 503, "unavailable"),
            (ApiError::DraftBusy, 409, "draft-busy"),
            (
                ApiError::AgentMissing("claude".into()),
                503,
                "agent-missing",
            ),
            (
                ApiError::AiHelpAgent("opencode".into()),
                409,
                "ai-help-agent",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::Chat(Box::new(
                    ChatRefusal::TurnRuns,
                )))),
                409,
                "rule",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::Chat(Box::new(
                    ChatRefusal::ReadOnly,
                )))),
                403,
                "rule",
            ),
            (
                ApiError::Core(CoreError::Rule(RuleError::Chat(Box::new(
                    ChatRefusal::BadSource {
                        reason: "the path has ..".into(),
                    },
                )))),
                422,
                "rule",
            ),
        ];
        for (e, status, kind) in cases {
            assert_eq!(e.status().as_u16(), status, "{e:?}");
            assert_eq!(json(&e)["kind"], kind, "{e:?}");
            assert!(json(&e)["message"].is_string());
        }
        let e = ApiError::AiHelpAgent("codex".into());
        assert_eq!(json(&e)["message"], "Form help no longer works with Codex.");
        assert_eq!(json(&e)["detail"]["unavailable"]["reason"], "codex");
        let e = ApiError::Core(CoreError::AmbiguousRepo("repo name x matches a, b".into()));
        assert_eq!(json(&e)["message"], "repo name x matches a, b");
    }

    #[test]
    fn unknown_id_is_not_found_with_id() {
        let id = ItemId::from_raw([1; 5]);
        let e = ApiError::Core(CoreError::Rule(RuleError::UnknownItem(id)));
        assert_eq!(e.status(), StatusCode::NOT_FOUND);
        let v = json(&e);
        assert_eq!(v["kind"], "not-found");
        assert_eq!(v["detail"]["not-found"]["id"], id.to_string());
        let e = ApiError::Core(CoreError::NotFound(id));
        assert_eq!(json(&e)["detail"]["not-found"]["id"], id.to_string());
        let e = ApiError::Core(CoreError::NoWatch);
        assert_eq!(e.status(), StatusCode::NOT_FOUND);
        assert_eq!(json(&e)["detail"]["not-found"]["id"], "watch");
    }

    #[test]
    fn closed_repo_says_why_and_the_next_step() {
        let why = "repo r1: needs a login: run `pernix repo login r1 --login <login>`";
        let e = ApiError::Core(CoreError::Closed(why.into()));
        assert_eq!(e.status(), StatusCode::SERVICE_UNAVAILABLE);
        let v = json(&e);
        assert_eq!(v["kind"], "unavailable");
        assert_eq!(v["message"], why);
        assert_eq!(v["detail"]["unavailable"]["reason"], why);
    }

    #[test]
    fn store_codes() {
        assert_eq!(store_status("sealed"), StatusCode::CONFLICT);
        assert_eq!(store_status("not-own-item"), StatusCode::CONFLICT);
        for c in [
            "not-tampered",
            "unclean",
            "seal-source-missing",
            "restore-incomplete",
            "stale-charter",
        ] {
            assert_eq!(store_status(c), StatusCode::CONFLICT, "{c}");
        }
        assert_eq!(store_status("locked"), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(store_status("git-busy"), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(store_status("io"), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(store_status("corrupt"), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(store_status("network"), StatusCode::SERVICE_UNAVAILABLE);
        // Permanent until the human acts: never "retry later".
        for c in [
            "user-unset",
            "identity-unset",
            "schema-too-new",
            "not-a-repo",
            "git-missing",
            "credentials-needed",
            "push-rejected",
        ] {
            assert_eq!(store_status(c), StatusCode::CONFLICT, "{c}");
        }
        assert_eq!(store_status("bad-login"), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            store_status("no-such-code"),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    #[test]
    fn misdirected_has_no_body() {
        let r = ApiError::Misdirected.into_response();
        assert_eq!(r.status(), StatusCode::MISDIRECTED_REQUEST);
        assert!(ApiError::Misdirected.body().is_none());
    }
}
