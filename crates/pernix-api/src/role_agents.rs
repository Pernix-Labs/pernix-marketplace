//! Agent per built-in role (it_59e90fcbf6): `GET|PUT /api/settings/role-agents`, and the one
//! gate on the item, project and one-start writes.

use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::response::Response;
use bytes::Bytes;
use pernix_engine::CoreError;
use pernix_model::wire;

use crate::errors::ApiError;
use crate::routes::{Conn, Gate, JSON_MAX, Who, json_body, to_json, with_core};

/// Off for one release, as `NOTE_WRITES` (it_3402bde059 BRK-1): a pernixd from before role
/// agents fails a whole item on a `role-agent` history line and a whole project file on a
/// `role-agent` project line. Reads and the global entries (machine-local `settings.json`)
/// stay on. The follow-up sets it to `true`.
pub(crate) const ROLE_AGENT_WRITES: bool = false;
const ROLE_AGENT_WRITES_OFF: &str = concat!(
    "pernix ",
    env!("CARGO_PKG_VERSION"),
    " reads item and project role agents only: setting one, or an agent for one start, opens in the next release"
);

/// Refuses an item-level, project-level or one-start role-agent write while they are off.
pub(crate) fn gate(write: bool) -> Result<(), ApiError> {
    if write && !ROLE_AGENT_WRITES {
        return Err(ApiError::Core(CoreError::BadValue {
            field: "kind",
            reason: ROLE_AGENT_WRITES_OFF,
        }));
    }
    Ok(())
}

/// Global entries, the last change of each role set: any actor reads them.
pub async fn get(_g: Gate, State(c): State<Conn>, _who: Who) -> Result<Response, ApiError> {
    with_core(&c.app, |core, _| Ok(to_json(&core.role_agents_global()))).await
}

/// Sets a global entry: the human, or the foreman with the human's quote.
pub async fn put(
    _g: Gate,
    State(c): State<Conn>,
    who: Who,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: wire::SetRoleAgent = serde_json::from_slice(&json_body(body, JSON_MAX)?)
        .map_err(|_| ApiError::BadRequest("role"))?;
    let r = with_core(&c.app, move |core, _| {
        Ok(to_json(&core.set_role_agent_global(req, &who.actor)?))
    })
    .await;
    c.app.wake.notify_one();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_refuses_writes_only() {
        assert!(gate(false).is_ok());
        let Err(ApiError::Core(CoreError::BadValue { field, reason })) = gate(true) else {
            panic!("role-agent writes are open");
        };
        assert_eq!(field, "kind");
        assert!(reason.contains("next release"), "{reason}");
    }
}
