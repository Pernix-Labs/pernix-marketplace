//! `POST /api/repos/migrate` (migrate D3): CLI listener only, one item per request. Human only
//! (review r1 F1): a migrated record can carry `humanGo`, approved gates and a seal, so the
//! caller must be the one actor allowed to grant all three. The daemon writes, the CLI never
//! touches `.pernix/`.

use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::response::Response;
use bytes::Bytes;
use pernix_model::Action;
use pernix_model::wire::{MigrateRequest, MigrateStatus};

use crate::errors::ApiError;
use crate::listen::Listener;
use crate::routes::{Conn, Gate, MIGRATE_MAX, Who, only, parse, to_json, with_core};

pub async fn migrate(
    _g: Gate,
    State(c): State<Conn>,
    who: Result<Who, ApiError>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    only(&c, Listener::Cli)?;
    // No migrate action exists: `Create` is the closest (the route creates items).
    who?.human_only(Action::Create)?;
    let req: MigrateRequest = parse(body, MIGRATE_MAX)?;
    let (now, dry) = (c.app.clock.now(), req.dry_run);
    let r = with_core(&c.app, move |core, _| Ok(core.migrate(&req, now)?)).await?;
    if r.result == MigrateStatus::Created && !dry {
        c.app.wake.notify_one();
    }
    Ok(to_json(&r))
}
