//! CI recorder (spec ci-recorder): polls GitHub for own PR items and records `record-ci` on change.

pub mod gh;
pub mod map;
pub mod merge;
pub mod port;
pub mod rec;
#[cfg(any(test, feature = "seams"))]
pub mod testing;

pub use map::{Ask, Decision};
pub use merge::{MergeDone, MergeJob, Outcome};
pub use port::{Fail, GitHub};
pub use rec::{CiStatus, Recorder, Round, Target};

/// `mrg-` + 16 hex of `fnv64(item id ‖ PR number ‖ merge sha)`: the same merge gets the same key
/// on every poll, restart and clone, so a repeat record replays instead of writing a second line.
pub fn merged_key(
    id: pernix_model::ItemId,
    number: u32,
    sha: pernix_model::GitSha,
) -> pernix_model::IdemKey {
    let mut h = pernix_rules::Fnv::new();
    h.bytes(&id.raw())
        .bytes(&number.to_le_bytes())
        .bytes(sha.to_string().as_bytes());
    // 20 chars of `[a-z0-9-]` always fit the idem key shape.
    pernix_model::text::parse_idem_key(&format!("mrg-{:016x}", h.finish()))
        .unwrap_or_else(|_| unreachable!())
}

/// `(owner, repo)` when the Orca remote key is `github.com/<owner>/<repo>`, parts `[A-Za-z0-9._-]{1,100}` (api-gaps R3.1).
pub fn github_slug(remote: &str) -> Option<(&str, &str)> {
    let part = |s: &str| {
        (1..=100).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    let (owner, repo) = remote.strip_prefix("github.com/")?.split_once('/')?;
    (part(owner) && part(repo)).then_some((owner, repo))
}

#[cfg(test)]
mod tests {
    #[test]
    fn github_slug_rule() {
        assert_eq!(super::github_slug("github.com/o/r"), Some(("o", "r")));
        for bad in [
            "gitlab.com/o/r",
            "github.com/o",
            "github.com/o/r/x",
            "github.com//r",
        ] {
            assert_eq!(super::github_slug(bad), None, "{bad}");
        }
    }
}
