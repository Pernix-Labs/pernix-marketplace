//! `<data>/repos`: last known `(orca repo id, path, kind)` lines, used when Orca is not answering at start (R12.2).

use std::io::{self, ErrorKind};
use std::path::PathBuf;

use crate::core::DataDir;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub orca_id: Box<str>,
    /// Orca display name; repo arguments accept it when unique (2026-12-04 ruling). Not persisted: empty from `<data>/repos`.
    pub name: Box<str>,
    pub path: PathBuf,
    /// Orca repo kind other than `git` (R12.1): never opened. `None` kind (older Orca) is git.
    pub folder: bool,
    /// Orca `gitRemoteIdentity.canonicalKey` (e.g. `github.com/o/r`); not persisted in `<data>/repos`.
    pub remote: Option<Box<str>>,
}

pub(crate) const FILE: &str = "repos";

/// Missing file -> empty. One `<orca id>\t<path>[\tfolder]` per line (no third column = git);
/// malformed lines are skipped.
pub fn load(data: &DataDir) -> io::Result<Vec<Root>> {
    let text = match std::fs::read_to_string(data.0.join(FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    Ok(text
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(id, p)| !id.is_empty() && !p.is_empty())
        .map(|(id, p)| {
            let (p, folder) = match p.rsplit_once('\t') {
                Some((p, k)) => (p, k == "folder"),
                None => (p, false),
            };
            Root {
                orca_id: id.into(),
                name: "".into(),
                path: PathBuf::from(p),
                folder,
                remote: None,
            }
        })
        .collect())
}

/// tmp + rename.
pub fn save(data: &DataDir, roots: &[Root]) -> io::Result<()> {
    let mut text = String::new();
    for r in roots {
        text.push_str(&r.orca_id);
        text.push('\t');
        text.push_str(&r.path.to_string_lossy());
        text.push_str(if r.folder { "\tfolder\n" } else { "\tgit\n" });
    }
    write_atomic(data, FILE, &text)
}

/// Writes `<data>/<name>` through `<name>.tmp` + fsync + rename: a crash never leaves it empty.
pub(crate) fn write_atomic(data: &DataDir, name: &str, text: &str) -> io::Result<()> {
    use std::io::Write as _;
    let tmp = data.0.join(format!("{name}.tmp"));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, data.0.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_missing() {
        let dir = std::env::temp_dir().join(format!("pernix-roots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data = DataDir(dir.clone());
        assert_eq!(load(&data).unwrap(), []);
        let roots = vec![
            Root {
                orca_id: "repo:a/b".into(),
                name: "".into(),
                path: dir.join("a b"),
                folder: false,
                remote: None,
            },
            Root {
                orca_id: "r2".into(),
                name: "".into(),
                path: dir.join("c"),
                folder: true,
                remote: None,
            },
        ];
        save(&data, &roots).unwrap();
        assert_eq!(load(&data).unwrap(), roots);
        // Two-column file from before the kind column: git.
        std::fs::write(dir.join(FILE), "r3\t/x\n").unwrap();
        assert!(!load(&data).unwrap()[0].folder);
        assert!(!dir.join("repos.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
