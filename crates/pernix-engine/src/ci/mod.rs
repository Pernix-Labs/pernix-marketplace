//! CI recorder (spec ci-recorder): polls GitHub for own PR items and records `record-ci` on change.

pub mod gh;
pub mod map;
pub mod port;
pub mod rec;
#[cfg(any(test, feature = "seams"))]
pub mod testing;

pub use map::{Ask, Decision};
pub use port::{Fail, GitHub};
pub use rec::{CiStatus, Recorder, Round, Target};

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
