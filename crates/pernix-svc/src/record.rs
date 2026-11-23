//! R1.4 install record `<data>/service.json`.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::manager::Kind;

pub const SCHEMA: u32 = 1;
pub const FILE: &str = "service.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub schema: u32,
    pub manager: Kind,
    /// Label, task name, `Run` value name or unit name.
    pub name: String,
    /// Definition file path, or the task name.
    pub definition: String,
    pub bin_dir: PathBuf,
    pub version: String,
    pub protocol: u32,
    /// Non-default `--data-dir` only.
    pub data_dir: Option<PathBuf>,
    /// Stop/start intent (DS6).
    pub enabled: bool,
    /// Unix millis.
    pub installed_at: u64,
    /// `Run` key command line; `run-key` only.
    pub run_value: Option<String>,
    /// Fields a newer writer added; kept on rewrite.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// `None` when absent, unreadable, corrupt or `schema < 1`.
pub fn read(data: &Path) -> Option<Record> {
    let bytes = std::fs::read(path(data)).ok()?;
    serde_json::from_slice::<Record>(&bytes)
        .ok()
        .filter(|r| r.schema >= 1)
}

/// tmp + fsync + rename; 0600 on unix (owner-only data dir DACL on Windows).
pub fn write(data: &Path, rec: &Record) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(rec).map_err(io::Error::other)?;
    let tmp = data.join(format!("{FILE}.tmp"));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    #[cfg(unix)]
    {
        // An existing tmp keeps its old mode through `open`.
        use std::os::unix::fs::PermissionsExt as _;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("pernix-svc-record-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample() -> Record {
        Record {
            schema: SCHEMA,
            manager: Kind::Launchd,
            name: crate::paths::LABEL.to_owned(),
            definition: "/home/user/Library/LaunchAgents/io.github.pernix-labs.pernixd.plist"
                .to_owned(),
            bin_dir: PathBuf::from("/home/user/.local/bin"),
            version: "0.0.1".to_owned(),
            protocol: 2,
            data_dir: None,
            enabled: true,
            installed_at: 1_763_886_301_000,
            run_value: None,
            rest: serde_json::Map::new(),
        }
    }

    #[test]
    fn round_trip_and_shape() {
        let d = scratch("rt");
        assert_eq!(read(&d), None);
        write(&d, &sample()).unwrap();
        assert_eq!(read(&d), Some(sample()));
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path(&d)).unwrap()).unwrap();
        for k in [
            "schema",
            "manager",
            "name",
            "definition",
            "binDir",
            "version",
            "protocol",
            "dataDir",
            "enabled",
            "installedAt",
            "runValue",
        ] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
        assert_eq!(v["manager"], "launchd");
        assert!(!d.join("service.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unknown_fields_kept() {
        let d = scratch("unknown");
        let mut v = serde_json::to_value(sample()).unwrap();
        v["future"] = serde_json::json!({"x": [1, 2]});
        v["schema"] = 2.into();
        std::fs::write(path(&d), serde_json::to_vec(&v).unwrap()).unwrap();
        let r = read(&d).unwrap();
        assert_eq!(r.schema, 2);
        assert_eq!(r.rest["future"], serde_json::json!({"x": [1, 2]}));
        write(&d, &r).unwrap();
        assert_eq!(
            read(&d).unwrap().rest["future"],
            serde_json::json!({"x": [1, 2]})
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_is_absent() {
        let d = scratch("corrupt");
        for bad in [&b"{not json"[..], b"", b"{\"schema\":1}", b"[]"] {
            std::fs::write(path(&d), bad).unwrap();
            assert_eq!(read(&d), None);
        }
        let mut v = serde_json::to_value(sample()).unwrap();
        v["schema"] = 0.into();
        std::fs::write(path(&d), serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(read(&d), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn mode_0600() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = scratch("mode");
        std::fs::write(d.join("service.json.tmp"), b"stale").unwrap();
        std::fs::set_permissions(
            d.join("service.json.tmp"),
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        write(&d, &sample()).unwrap();
        let mode = std::fs::metadata(path(&d)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&d);
    }
}
