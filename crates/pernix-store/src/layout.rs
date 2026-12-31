//! Data branch paths, file names and login validation (R1.4, R1.5, R7.2).
//!
//! Every component is an id, a login, a fixed name or hex, so paths are valid and
//! collision-free on case-insensitive and Windows file systems. Paths are relative to
//! the data worktree with `/` separators (git's form, accepted by `std::fs` everywhere).

#[cfg(test)]
use pernix_model::{AttachmentId, ThreadId};
use pernix_model::{ItemId, MediaType};

use crate::error::StoreError;

pub(crate) const SCHEMA_FILE: &str = "pernix.toml";
pub(crate) const ATTRIBUTES_FILE: &str = ".gitattributes";
pub(crate) const ITEM_MD: &str = "item.md";
pub(crate) const STATE_JSON: &str = "state.json";
pub(crate) const ACTORS: &str = "actors.jsonl";
pub(crate) const HISTORY: &str = "history.jsonl";
pub(crate) const ASSIGNMENTS: &str = "assignments.jsonl";
pub(crate) const ATTACHMENTS: &str = "attachments.jsonl";
pub(crate) const ATTACHMENT_DIR: &str = "attachments";
pub(crate) const THREAD_DIR: &str = "threads";
pub(crate) const NOTES: &str = "notes.jsonl";
/// Consultation lines (experts D4, D11): append-only, a file an older pernixd never reads (D10).
pub(crate) const CONSULTATIONS: &str = "consultations.jsonl";
/// Expert assignment lines (it_6ecb454421 D1, D2): append-only, an older pernixd skips the file.
pub(crate) const ITEM_EXPERTS: &str = "experts.jsonl";
/// Start-blocked lines (wait-permission D14): append-only, keyed, a file an older pernixd skips.
pub(crate) const ITEM_STARTS: &str = "starts.jsonl";
pub(crate) const REVIEWS: &str = "reviews.jsonl";
pub(crate) const QA: &str = "qa.jsonl";
pub(crate) const SEAL: &str = "seal";
pub(crate) const ITEMS_DIR: &str = "items";
pub(crate) const QUARANTINE_DIR: &str = "quarantine";
pub(crate) const QUARANTINE_MANIFEST: &str = "quarantine.jsonl";
/// `<login>/project/events.jsonl` (project-store D2): no project key in the path (R5.8).
pub(crate) const PROJECT_DIR: &str = "project";
pub(crate) const PROJECT_EVENTS: &str = "events.jsonl";
/// `<login>/project/experts.jsonl` (experts D4): expert events. pernixd v0.0.31 reads it too
/// (expert-projects D1).
pub(crate) const PROJECT_EXPERTS: &str = "experts.jsonl";
/// `<login>/project/models.jsonl` (custom-models D6): one `{"name":..}` line per wide model name,
/// a file an older pernixd never reads.
pub(crate) const PROJECT_MODELS: &str = "models.jsonl";

/// Prefix of store temp files; deleted at open (D16).
pub(crate) const TMP_PREFIX: &str = ".~px";

/// `<39>/items/it_x{10}/attachments/at_x{10}.webp` (design "Branch layout").
#[cfg(test)]
pub(crate) const LONGEST_REL_PATH: usize = 90;

/// Lowercases `login` and checks GitHub's shape: `[a-z0-9-]{1,39}`, no leading or trailing `-`.
pub fn validate_login(login: &str) -> Result<Box<str>, StoreError> {
    let lower = login.to_ascii_lowercase();
    let ok = (1..=39).contains(&lower.len())
        && lower
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !lower.starts_with('-')
        && !lower.ends_with('-');
    if ok {
        Ok(lower.into())
    } else {
        Err(StoreError::BadLogin {
            login: login.into(),
        })
    }
}

/// File extension of attachment bytes on disk.
pub(crate) const fn media_ext(m: &MediaType) -> &'static str {
    match m {
        MediaType::Png => "png",
        MediaType::Jpeg => "jpg",
        MediaType::Gif => "gif",
        MediaType::Webp => "webp",
        MediaType::Markdown => "md",
        MediaType::Other(_) => "bin",
    }
}

/// `<login>/items`.
#[cfg(test)]
pub(crate) fn items_dir(login: &str) -> String {
    format!("{login}/{ITEMS_DIR}")
}

/// `<login>/items/<item id>`.
pub(crate) fn item_dir(login: &str, id: ItemId) -> String {
    format!("{login}/{ITEMS_DIR}/{id}")
}

/// `<login>/items/<item id>/<name>` for a fixed file name such as `ITEM_MD`.
#[cfg(test)]
pub(crate) fn item_file(login: &str, id: ItemId, name: &str) -> String {
    format!("{login}/{ITEMS_DIR}/{id}/{name}")
}

/// `<login>/items/<item id>/attachments/<attachment id>.<ext>`.
#[cfg(test)]
pub(crate) fn attachment_path(login: &str, id: ItemId, at: AttachmentId, m: &MediaType) -> String {
    format!(
        "{login}/{ITEMS_DIR}/{id}/{ATTACHMENT_DIR}/{at}.{}",
        media_ext(m)
    )
}

/// `<login>/items/<item id>/threads/<thread id>.jsonl`.
#[cfg(test)]
pub(crate) fn thread_path(login: &str, id: ItemId, th: ThreadId) -> String {
    format!("{login}/{ITEMS_DIR}/{id}/{THREAD_DIR}/{th}.jsonl")
}

/// `<login>/quarantine/<32 hex>.bin`; `hex` is the first 32 hex chars of the SHA-256.
pub(crate) fn quarantine_blob(login: &str, hex: &str) -> String {
    format!("{login}/{QUARANTINE_DIR}/{hex}.bin")
}

/// `<login>/project/events.jsonl`.
pub(crate) fn project_events(login: &str) -> String {
    format!("{login}/{PROJECT_DIR}/{PROJECT_EVENTS}")
}

/// `<login>/project/experts.jsonl`.
pub(crate) fn project_experts(login: &str) -> String {
    format!("{login}/{PROJECT_DIR}/{PROJECT_EXPERTS}")
}

/// `<login>/project/models.jsonl`.
pub(crate) fn project_models(login: &str) -> String {
    format!("{login}/{PROJECT_DIR}/{PROJECT_MODELS}")
}

/// `<login>/quarantine.jsonl`.
pub(crate) fn quarantine_manifest(login: &str) -> String {
    format!("{login}/{QUARANTINE_MANIFEST}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_validation() {
        assert_eq!(validate_login("AvatarAps").as_deref(), Ok("avataraps"));
        assert_eq!(validate_login("a").as_deref(), Ok("a"));
        assert_eq!(validate_login("a-b-9").as_deref(), Ok("a-b-9"));
        let max = "x".repeat(39);
        assert_eq!(validate_login(&max).as_deref(), Ok(max.as_str()));
        for bad in [
            "",
            "-a",
            "a-",
            "a_b",
            "a.b",
            "a b",
            "ä",
            "../x",
            &"x".repeat(40),
        ] {
            assert_eq!(
                validate_login(bad),
                Err(StoreError::BadLogin { login: bad.into() }),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn longest_path_constant() {
        let login = "x".repeat(39);
        let id = ItemId::from_raw([0xff; 5]);
        let at = AttachmentId::from_raw([0xff; 5]);
        let th = ThreadId::from_raw([0xff; 5]);
        let media = [
            MediaType::Png,
            MediaType::Jpeg,
            MediaType::Gif,
            MediaType::Webp,
            MediaType::Markdown,
            MediaType::Other("application/x".into()),
        ];
        let mut all: Vec<String> = media
            .iter()
            .map(|m| attachment_path(&login, id, at, m))
            .collect();
        all.push(thread_path(&login, id, th));
        all.push(quarantine_blob(&login, &"f".repeat(32)));
        all.push(quarantine_manifest(&login));
        for name in [
            ITEM_MD,
            STATE_JSON,
            ACTORS,
            HISTORY,
            ASSIGNMENTS,
            ATTACHMENTS,
            NOTES,
            REVIEWS,
            QA,
            SEAL,
        ] {
            all.push(item_file(&login, id, name));
        }
        assert_eq!(all.iter().map(String::len).max(), Some(LONGEST_REL_PATH));
        assert_eq!(quarantine_blob(&login, &"f".repeat(32)).len(), 87);
        assert_eq!(
            attachment_path("u", id, at, &MediaType::Webp),
            "u/items/it_ffffffffff/attachments/at_ffffffffff.webp"
        );
        assert!(
            all.iter().all(|p| p.starts_with(&items_dir(&login))
                || p.starts_with(&format!("{login}/quarantine")))
        );
        assert!(item_dir(&login, id).len() < LONGEST_REL_PATH);
    }

    #[test]
    fn media_extensions() {
        let exts: Vec<_> = [
            MediaType::Png,
            MediaType::Jpeg,
            MediaType::Gif,
            MediaType::Webp,
            MediaType::Markdown,
            MediaType::Other("x".into()),
        ]
        .iter()
        .map(media_ext)
        .collect();
        assert_eq!(exts, ["png", "jpg", "gif", "webp", "md", "bin"]);
    }
}
