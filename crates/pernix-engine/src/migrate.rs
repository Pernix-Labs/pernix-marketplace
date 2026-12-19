//! `pernix migrate` daemon half (migrate D2, D7): derived ids, source hash and the pure item
//! builder. `Core::migrate` holds the slot, the store and the clock.

use std::fmt::Write as _;

use pernix_model::text::{check_body, check_file_name, check_title, parse_idem_key};
use pernix_model::wire::{MigrateFile, MigrateItem, MigrateOutcome};
use pernix_model::{
    ActorRef, Approval, Approver, Assignee, Attachment, AttachmentId, AttachmentKind, Channel,
    ContentHash, DocGate, DocKind, DocSet, DocState, History, IdemKey, Item, ItemId, ItemType,
    MediaType, Millis, Op, Origin, Outcome, ProjectKey, RepoKey, Skips, Status, Via,
};
use pernix_rules::Fnv;
use pernix_store::{Staged, legacy_one_off};
use serde_json::json;

/// Prefix of every migrated event's idempotency key.
pub const KEY_PREFIX: &str = "mig-";

fn low5(h: u64) -> [u8; 5] {
    let b = h.to_le_bytes();
    [b[0], b[1], b[2], b[3], b[4]]
}

/// D2: `repo` = slot `remote` when present, else `orca_id`.
pub fn id_of(repo: &str, source: &str) -> ItemId {
    let mut h = Fnv::new();
    h.bytes(b"pernix-migrate/1\0")
        .bytes(repo.as_bytes())
        .bytes(b"\0")
        .bytes(source.as_bytes());
    ItemId::from_raw(low5(h.finish()))
}

/// D2: Fnv of a fixed, versioned field list: every attached file, time, gate, title and
/// description, but not `origin`, so a moved source line stays `existing`. Each field is
/// length-prefixed; enums and times by their serde value, never the wire struct's layout.
pub fn source_hash(rec: &MigrateItem) -> u64 {
    fn put(h: &mut Fnv, b: &[u8]) {
        h.bytes(&(b.len() as u64).to_le_bytes()).bytes(b);
    }
    fn val(h: &mut Fnv, v: &serde_json::Value) {
        put(h, v.to_string().as_bytes());
    }
    let mut h = Fnv::new();
    h.bytes(b"pernix-migrate-src/1\0");
    put(&mut h, rec.source.as_bytes());
    val(&mut h, &json!(rec.also));
    val(
        &mut h,
        &json!([rec.ty, rec.created_status, rec.status, rec.human_go]),
    );
    val(
        &mut h,
        &json!([rec.assignee, rec.outcome, rec.created, rec.ended]),
    );
    put(&mut h, rec.title.as_bytes());
    put(&mut h, rec.description.as_bytes());
    for d in &rec.docs {
        match d {
            None => put(&mut h, b"-"),
            Some(d) => {
                val(
                    &mut h,
                    &json!([d.gate, d.created_at, d.updated_at, d.approved_at]),
                );
                put(&mut h, d.file.name.as_bytes());
                put(&mut h, d.file.text.as_bytes());
            }
        }
    }
    put(&mut h, &(rec.files.len() as u64).to_le_bytes());
    for f in &rec.files {
        put(&mut h, f.name.as_bytes());
        put(&mut h, f.text.as_bytes());
    }
    h.finish()
}

/// D2: low 5 bytes of `Fnv(item id raw + "\0" + file name)`.
pub fn attachment_id(item: ItemId, name: &str) -> AttachmentId {
    let mut h = Fnv::new();
    h.bytes(&item.raw()).bytes(b"\0").bytes(name.as_bytes());
    AttachmentId::from_raw(low5(h.finish()))
}

/// `mig-<id 10 hex>`.
pub fn key_of(id: ItemId) -> IdemKey {
    let hex = id.to_string();
    let hex = hex.strip_prefix("it_").unwrap_or(&hex);
    parse_idem_key(&format!("{KEY_PREFIX}{hex}"))
        .expect("14 ASCII bytes of [a-z0-9-] is a valid key")
}

/// `.md` is markdown, every other file `application/octet-stream` (D5).
pub fn media_of(name: &str) -> MediaType {
    if name.ends_with(".md") {
        MediaType::Markdown
    } else {
        MediaType::Other("application/octet-stream".into())
    }
}

/// Every attached file in staging order: present docs in gate order, then `files`.
pub fn attached(rec: &MigrateItem) -> impl Iterator<Item = &MigrateFile> {
    rec.docs
        .iter()
        .flatten()
        .map(|d| &d.file)
        .chain(rec.files.iter())
}

/// The checks the store applies on read (or render) that `Repo::create` skips for a migrated
/// record, so a refused record is never written unloadable. `Err` names the field.
pub fn check(rec: &MigrateItem) -> Result<(), &'static str> {
    // Read keeps the title untrimmed but refuses 0 or 121+ chars after trim.
    check_title(&rec.title).map_err(|_| "title")?;
    check_body(&rec.description).map_err(|_| "description")?;
    if attached(rec).any(|f| check_file_name(&f.name).is_err()) {
        return Err("file name");
    }
    // Review r2 F2: one name per attachment, else two files share one attachment id.
    let mut names: Vec<&str> = attached(rec).map(|f| &*f.name).collect();
    names.sort_unstable();
    if names.windows(2).any(|w| w[0] == w[1]) {
        return Err("file name");
    }
    if rec.ty != ItemType::Spec && rec.docs.iter().any(Option::is_some) {
        return Err("docs");
    }
    // Review r1 F1: no migrated record lands mid-workflow, where native rules own the state.
    const OK: [Status; 4] = [
        Status::Draft,
        Status::Planned,
        Status::Done,
        Status::Abandoned,
    ];
    if !OK.contains(&rec.status) || !OK[..2].contains(&rec.created_status) {
        return Err("status");
    }
    if rec.outcome.is_some() && (!rec.status.is_terminal() || rec.status == rec.created_status) {
        return Err("outcome");
    }
    // An agent assignee renders through the item's actor table, which a migrated item lacks.
    if matches!(rec.assignee, Assignee::Agent(_)) {
        return Err("assignee");
    }
    Ok(())
}

/// Quote head caps: with the fixed run-time list every migrate quote stays under 8192 B.
pub const SOURCE_MAX: usize = 1024;
const ORIGIN_MAX: usize = 2048;

/// Longest prefix of `s` within `max` bytes, on a char boundary.
pub fn clip(s: &str, max: usize) -> &str {
    &s[..s.floor_char_boundary(max)]
}

fn created_quote(item: &Item) -> Option<&str> {
    match &item.history.as_slice().first()?.op {
        Op::Created { quote: Some(q), .. } => Some(q),
        _ => None,
    }
}

/// Whether a held migrated item was created from `source`: its Created quote starts with the
/// clipped key, so a key holding `] ` matches.
pub fn recorded_as(item: &Item, source: &str) -> bool {
    created_quote(item)
        .is_some_and(|q| q.starts_with(&format!("migrated: [{}] ", clip(source, SOURCE_MAX))))
}

/// The recorded source key of a held migrated item, for the collision warning: the quote head
/// up to its last `] ` before ` (source `, so a key holding `] ` is kept whole.
pub fn recorded_key(item: &Item) -> Option<&str> {
    let q = created_quote(item)?.strip_prefix("migrated: [")?;
    let head = &q[..q.rfind(" (source ")?];
    head.rsplit_once("] ").map(|(k, _)| k)
}

const fn doc_name(d: DocKind) -> &'static str {
    match d {
        DocKind::Requirements => "requirements",
        DocKind::Design => "design",
        DocKind::TestCases => "test-cases",
        DocKind::Tasks => "tasks",
    }
}

/// Builds the migrated item (D7). `superseded` = the resolved id of an `outcome: superseded`
/// target; `staged` = one entry per `attached(rec)` file, same order. Pure: no store, no clock.
pub fn build(
    rec: &MigrateItem,
    id: ItemId,
    repo: RepoKey,
    project: ProjectKey,
    superseded: Option<ItemId>,
    staged: &[Staged],
    now: Millis,
) -> Item {
    let fp = source_hash(rec);
    let ik = key_of(id);
    let head = format!(
        "migrated: [{}] {} (source {fp:016x})",
        clip(&rec.source, SOURCE_MAX),
        clip(&rec.origin, ORIGIN_MAX)
    );
    let mut run: Vec<String> = Vec::new();
    let mut time = |t: Option<Millis>, what: &dyn Fn() -> String| {
        t.unwrap_or_else(|| {
            run.push(what());
            now
        })
    };
    let spec = rec.ty == ItemType::Spec;
    // Migrated non-Spec items are legacy One-Offs (R1.9, R1.10); migrate never sets skips.
    let (ty, needs_qa) = if spec {
        (rec.ty, None)
    } else {
        legacy_one_off(Skips::NONE, rec.status)
    };
    let created_at = time(rec.created, &|| "created".into());
    // Ops in D7 order with their times; history is appended once the quote is known.
    let mut ops: Vec<(Millis, Op)> = Vec::new();
    // R3.1: a Task holds its test-cases slot, as a load gives it.
    let mut docs: Option<Box<[DocState; 4]>> = (ty != ItemType::Spike).then(Box::default);
    let mut attachments = Vec::new();
    let mut st = staged.iter();
    let dir = {
        let o = clip(&rec.origin, ORIGIN_MAX);
        let p = o.rsplit_once(':').map_or(o, |(p, _)| p);
        match p.rsplit_once('/') {
            Some((d, f)) if f.contains('.') => d.to_owned(),
            _ => p.to_owned(),
        }
    };
    // Records hold the three legacy docs by kind; test cases stay missing.
    let legacy = [DocKind::Requirements, DocKind::Design, DocKind::Tasks];
    for (k, d) in legacy.iter().zip(&rec.docs) {
        let Some(d) = d else { continue };
        let s = st.next();
        let name = doc_name(*k);
        let aid = attachment_id(id, &d.file.name);
        let up = time(d.created_at, &|| format!("{name} uploaded"));
        attachments.push(attachment(aid, &d.file, s, AttachmentKind::SpecDoc(*k), up));
        ops.push((
            up,
            Op::DocUploaded {
                doc: *k,
                attachment: aid,
            },
        ));
        let mut state = DocState {
            gate: d.gate,
            current: Some(aid),
            ..DocState::default()
        };
        if matches!(
            d.gate,
            DocGate::PendingReview | DocGate::Approved | DocGate::ChangesRequested
        ) {
            let at = time(d.updated_at, &|| format!("{name} submitted"));
            state.submitted_at = Some(at);
            ops.push((at, Op::DocSubmitted(*k)));
        }
        if d.gate == DocGate::Approved {
            let at = time(d.approved_at, &|| format!("{name} approved"));
            let approval = Approval {
                by: Approver::System,
                via: Via::Migrated,
                quote: Some(
                    format!(
                        "migrated: approved per {dir}/{} frontmatter; approver not recorded in the source",
                        clip(&d.file.name, 255)
                    )
                    .into(),
                ),
                at,
                hash: s.map_or(ContentHash([0; 32]), |s| s.hash),
            };
            state.approval = Some(approval.clone());
            ops.push((
                at,
                Op::DocApproved {
                    doc: *k,
                    approval: Box::new(approval),
                },
            ));
        }
        if let Some(slot) = docs.as_mut().and_then(|ds| ds.get_mut(*k as usize)) {
            *slot = state;
        }
    }
    let mut status_since = created_at;
    let mut outcome = None;
    if rec.status != rec.created_status {
        let at = time(rec.ended, &|| "status".into());
        status_since = at;
        ops.push((
            at,
            Op::Status {
                from: rec.created_status,
                to: rec.status,
                reason: None,
                quote: Some(head.as_str().into()),
            },
        ));
        outcome = rec.outcome.as_ref().and_then(|o| match o {
            MigrateOutcome::Merged => Some(Outcome::Merged),
            MigrateOutcome::Report => Some(Outcome::Report),
            MigrateOutcome::Dropped => Some(Outcome::Dropped),
            MigrateOutcome::Superseded(_) => superseded.map(Outcome::Superseded),
        });
        if let Some(o) = outcome {
            ops.push((at, Op::Outcome(o)));
        }
    }
    for f in &rec.files {
        let aid = attachment_id(id, &f.name);
        attachments.push(attachment(aid, f, st.next(), AttachmentKind::File, now));
        ops.push((now, Op::AttachmentAdded(aid)));
    }
    // One summary entry, not one per file: the quote stays under the 8192 B quote cap.
    if !rec.files.is_empty() {
        run.push(format!("{} files attached", rec.files.len()));
    }
    let mut quote = head;
    if !run.is_empty() {
        let _ = write!(quote, "; run time: {}", run.join(", "));
    }
    let mut history = History::new();
    history.reserve(ops.len() + 1);
    let mut push = |at, op| {
        history.append(at, ActorRef::System, Channel::System, ik, fp, op);
    };
    push(
        created_at,
        Op::Created {
            status: rec.created_status,
            quote: Some(quote.into()),
        },
    );
    for (at, op) in ops {
        push(at, op);
    }
    Item {
        priority: None,
        size: None,
        category: None,
        id,
        ty,
        needs_qa,
        spike: None,
        status: rec.status,
        status_since,
        title: rec.title.clone(),
        description: rec.description.clone(),
        project,
        repo,
        agent: None,
        model: None,
        effort: None,
        assignee: rec.assignee,
        deps: Vec::new(),
        skips: Skips::NONE,
        // Spec and Task: unset, follows the default (D14, R4.4, R3.6); a Spike holds none.
        auto_approve: (ty == ItemType::Spike).then_some(DocSet::NONE),
        auto_merge: None,
        docs,
        branch: None,
        head: None,
        review: Default::default(),
        qa: Default::default(),
        pr: None,
        assignments: Vec::new(),
        attachments,
        threads: Vec::new(),
        notes: Vec::new(),
        submissions: Vec::new(),
        actors: Vec::new(),
        created_by: ActorRef::System,
        human_go: rec.human_go,
        relates_to: Box::new([]),
        outcome,
        history,
        start_request: None,
        dag: None,
    }
}

fn attachment(
    id: AttachmentId,
    f: &MigrateFile,
    s: Option<&Staged>,
    kind: AttachmentKind,
    at: Millis,
) -> Attachment {
    Attachment {
        id,
        name: f.name.clone(),
        media: media_of(&f.name),
        size: s.map_or(f.text.len() as u64, |s| s.size),
        hash: s.map_or(ContentHash([0; 32]), |s| s.hash),
        lines: s.and_then(|s| s.lines),
        kind,
        origin: Origin::Item,
        by: ActorRef::System,
        at,
    }
}
