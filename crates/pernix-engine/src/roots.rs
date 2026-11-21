//! `<data>/repos`: last known `(orca repo id, path)` lines, used when Orca is not answering at start (R12.2).

use std::io::{self, ErrorKind};
use std::path::PathBuf;

use crate::core::DataDir;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub orca_id: Box<str>,
    pub path: PathBuf,
}

pub(crate) const FILE: &str = "repos";

/// Missing file -> empty. One `<orca id>\t<path>` per line; malformed lines are skipped.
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
        .map(|(id, p)| Root {
            orca_id: id.into(),
            path: PathBuf::from(p),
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
        text.push('\n');
    }
    write_atomic(data, FILE, &text)
}

/// Writes `<data>/<name>` through `<name>.tmp` + rename.
pub(crate) fn write_atomic(data: &DataDir, name: &str, text: &str) -> io::Result<()> {
    let tmp = data.0.join(format!("{name}.tmp"));
    std::fs::write(&tmp, text)?;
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
                path: dir.join("a b"),
            },
            Root {
                orca_id: "r2".into(),
                path: dir.join("c"),
            },
        ];
        save(&data, &roots).unwrap();
        assert_eq!(load(&data).unwrap(), roots);
        assert!(!dir.join("repos.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
