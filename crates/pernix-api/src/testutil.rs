//! Scratch data dirs shared by this crate's unit tests.

use pernix_engine::DataDir;
use std::ops::Deref;
use std::sync::atomic::{AtomicU32, Ordering};

/// Fresh empty data dir `pna-<tag>-<pid>-<n>` under the temp dir, removed on drop. Derefs to
/// `DataDir`. Keep it alive until every use of it, and every thread or child that uses it, has
/// ended.
pub(crate) struct Scratch(DataDir);

impl Scratch {
    pub(crate) fn new(tag: &str) -> Scratch {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pna-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Scratch(DataDir(dir))
    }
}

impl Deref for Scratch {
    type Target = DataDir;

    fn deref(&self) -> &DataDir {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0.0);
    }
}
