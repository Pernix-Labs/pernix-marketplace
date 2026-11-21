//! Own-login set: union of open repos' logins and `<data>/logins` (one lowercase login per line).

use std::io::{self, ErrorKind};

use crate::core::DataDir;
use crate::roots::write_atomic;

#[derive(Debug, Default)]
pub struct Logins {
    /// `<data>/logins` lines.
    file: Vec<Box<str>>,
    /// `file` plus every open repo's `login()`, sorted, deduplicated.
    own: Vec<Box<str>>,
}

const FILE: &str = "logins";

/// GitHub login rule: 1-39 ASCII alphanumerics or single inner hyphens. Returns it lowercased.
pub fn valid_login(s: &str) -> Option<Box<str>> {
    let ok = (1..=39).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--");
    ok.then(|| s.to_ascii_lowercase().into())
}

impl Logins {
    pub fn load(data: &DataDir) -> io::Result<Logins> {
        let text = match std::fs::read_to_string(data.0.join(FILE)) {
            Ok(t) => t,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let mut l = Logins {
            file: text.lines().filter_map(|l| valid_login(l.trim())).collect(),
            own: Vec::new(),
        };
        l.union(&[]);
        Ok(l)
    }

    /// Replaces the file set (tmp + rename) and recomputes `own`.
    pub fn set(&mut self, data: &DataDir, logins: &[Box<str>], repos: &[&str]) -> io::Result<()> {
        let mut file: Vec<Box<str>> = logins.iter().filter_map(|l| valid_login(l)).collect();
        file.sort_unstable();
        file.dedup();
        let mut text = String::new();
        for l in &file {
            text.push_str(l);
            text.push('\n');
        }
        write_atomic(data, FILE, &text)?;
        self.file = file;
        self.union(repos);
        Ok(())
    }

    /// Recomputes `own` after the repo set changed.
    pub fn union(&mut self, repos: &[&str]) {
        let mut own = self.file.clone();
        own.extend(repos.iter().filter_map(|l| valid_login(l)));
        own.sort_unstable();
        own.dedup();
        self.own = own;
    }

    pub fn own(&self) -> &[Box<str>] {
        &self.own
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_rule() {
        assert_eq!(valid_login("Alice-B").as_deref(), Some("alice-b"));
        for bad in ["", "-a", "a-", "a--b", "a_b", &"x".repeat(40)] {
            assert_eq!(valid_login(bad), None, "{bad}");
        }
    }

    #[test]
    fn file_and_union() {
        let dir = std::env::temp_dir().join(format!("pernix-logins-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data = DataDir(dir.clone());
        let mut l = Logins::load(&data).unwrap();
        assert!(l.own().is_empty());
        l.set(
            &data,
            &["Bob".into(), "bob".into(), "x_y".into()],
            &["Alice"],
        )
        .unwrap();
        assert_eq!(l.own(), [Box::from("alice"), Box::from("bob")]);
        assert_eq!(
            std::fs::read_to_string(dir.join("logins")).unwrap(),
            "bob\n"
        );
        let mut again = Logins::load(&data).unwrap();
        assert_eq!(again.own(), [Box::from("bob")]);
        again.union(&["carol", "bob"]);
        assert_eq!(again.own(), [Box::from("bob"), Box::from("carol")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
