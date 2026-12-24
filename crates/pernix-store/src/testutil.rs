//! Test harness shared by unit tests (`mod testutil`) and integration tests
//! (`tests/support/mod.rs` includes this file): scratch git repos isolated from the
//! machine (R18), an injected clock and seeded randomness. No `crate::` imports, so the
//! file compiles in both places.
#![allow(dead_code)] // each test binary uses a subset

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use pernix_model::Millis;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// Temp dir `pernix-store-<pid>-<n>` with a scratch HOME and scratch git config files; removed on drop.
pub struct Scratch {
    pub root: PathBuf,
}

impl Scratch {
    pub fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("pernix-store-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // The guard owns `root` before the steps below, which can panic.
        let s = Self { root };
        std::fs::create_dir_all(s.root.join("home")).expect("scratch home");
        // A push starts `git maintenance` in the receiving repo, which drops loose objects under a
        // running clone. Git clears `-c` and repo env for the receiver, global config reaches it.
        std::fs::write(
            s.root.join("gitconfig-global"),
            "[maintenance]\n\tauto = false\n",
        )
        .expect("scratch global config");
        std::fs::write(s.root.join("gitconfig-system"), "").expect("scratch system config");
        s
    }

    /// Child env: clear flag `true` plus the only vars a git child sees (callers wrap it in `GitEnv`).
    pub fn env(&self) -> (bool, Vec<(OsString, OsString)>) {
        let mut vars: Vec<(OsString, OsString)> = Vec::new();
        let mut inherit = |k: &str| {
            if let Some(v) = std::env::var_os(k) {
                vars.push((k.into(), v));
            }
        };
        inherit("PATH");
        if cfg!(windows) {
            for k in ["SYSTEMROOT", "SystemRoot", "TEMP", "TMP"] {
                inherit(k);
            }
        }
        let home = self.root.join("home");
        vars.push(("HOME".into(), home.clone().into()));
        vars.push(("USERPROFILE".into(), home.into()));
        vars.push((
            "GIT_CONFIG_GLOBAL".into(),
            self.root.join("gitconfig-global").into(),
        ));
        vars.push((
            "GIT_CONFIG_SYSTEM".into(),
            self.root.join("gitconfig-system").into(),
        ));
        vars.push(("GIT_CONFIG_NOSYSTEM".into(), "1".into()));
        (true, vars)
    }

    /// A fresh scratch holding a copy of `template`: file mtimes kept, and the template root
    /// rewritten to the new root in every file outside `objects/` dirs.
    pub fn copy_of(template: &Scratch) -> Self {
        let s = Self::new();
        // The store writes canonical paths: on Windows CI `temp_dir()` is `C:\Users\RUNNER~1\...`
        // but git and the store record `C:\Users\runneradmin\...`, so rewrite both roots.
        // Mirrors `canonical` in `worktree.rs` (this file is also built without the crate).
        let canon = |p: &Path| {
            let c = p.canonicalize().expect("canonical scratch root");
            let c = c.to_string_lossy().into_owned();
            if let Some(rest) = c.strip_prefix(r"\\?\UNC\") {
                return format!(r"\\{rest}");
            }
            c.strip_prefix(r"\\?\")
                .map_or_else(|| c.clone(), str::to_owned)
        };
        let roots = [
            (canon(&template.root), canon(&s.root)),
            (
                template.root.to_string_lossy().into_owned(),
                s.root.to_string_lossy().into_owned(),
            ),
        ];
        // Native, `/`-separated and backslash-escaped (git config, JSON) forms of each root.
        let mut forms: Vec<(String, String)> = Vec::new();
        for (native, to) in &roots {
            for f in [
                |p: &str| p.to_owned(),
                |p: &str| p.replace('\\', "/"),
                |p: &str| p.replace('\\', "\\\\"),
            ] {
                let form = (f(native), f(to));
                if !forms.contains(&form) {
                    forms.push(form);
                }
            }
        }
        // Longest first, so a form that starts with another wins where both match.
        forms.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
        copy_tree(&template.root, &s.root, &forms, false);
        s
    }

    /// Runs `git <args>` in `dir` with `env()` only.
    pub fn git(&self, dir: &Path, args: &[&str]) -> Output {
        let (_, vars) = self.env();
        Command::new("git")
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(vars)
            .output()
            .expect("spawn git")
    }

    /// Like `git` but panics on a non-zero exit; returns stdout.
    pub fn ok(&self, dir: &Path, args: &[&str]) -> String {
        let out = self.git(dir, args);
        assert!(
            out.status.success(),
            "git {args:?} in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("utf-8 git output")
    }

    fn identity(&self, dir: &Path) {
        self.ok(dir, &["config", "--local", "user.name", "Scratch"]);
        self.ok(
            dir,
            &["config", "--local", "user.email", "scratch@example.invalid"],
        );
    }

    /// Non-bare repo `<root>/<name>` with a local identity and one commit on `main`.
    pub fn repo(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        std::fs::create_dir_all(&dir).expect("repo dir");
        self.ok(&dir, &["init", "-q", "-b", "main"]);
        self.identity(&dir);
        std::fs::write(dir.join("README.md"), "scratch\n").expect("readme");
        self.ok(&dir, &["add", "README.md"]);
        self.ok(&dir, &["commit", "-q", "-m", "init"]);
        dir
    }

    /// Bare repo `<root>/<name>` (a local remote).
    pub fn bare(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        std::fs::create_dir_all(&dir).expect("bare dir");
        self.ok(&dir, &["init", "-q", "--bare", "-b", "main"]);
        dir
    }

    /// Clone of `bare` at `<root>/<name>` with a local identity.
    pub fn clone(&self, bare: &Path, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        let (src, dst) = (bare.to_string_lossy(), dir.to_string_lossy());
        self.ok(&self.root, &["clone", "-q", &src, &dst]);
        self.identity(&dir);
        dir
    }
}

impl Default for Scratch {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// `Scratch::copy_of` walk: `objects` is true under an `objects/` dir (bytes copied as they are).
fn copy_tree(from: &Path, to: &Path, forms: &[(String, String)], objects: bool) {
    use std::fs;
    fs::create_dir_all(to).expect("copy dir");
    for e in fs::read_dir(from).expect("read template dir") {
        let e = e.expect("template entry");
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let meta = e.metadata().expect("template entry meta");
        if meta.is_dir() {
            copy_tree(&src, &dst, forms, objects || e.file_name() == "objects");
            continue;
        }
        // The store lock is always empty, and Windows LockFileEx bars reading it while a template
        // `Repo` (index_behind `World::b`) holds it: recreate it empty.
        let mut bytes = if src.ends_with("pernix/lock") {
            Vec::new()
        } else {
            fs::read(&src).expect("read template file")
        };
        if !objects {
            bytes = replace(&bytes, forms);
        }
        fs::write(&dst, &bytes).expect("write copy");
        let f = fs::OpenOptions::new()
            .write(true)
            .open(&dst)
            .expect("open copy");
        f.set_modified(meta.modified().expect("template mtime"))
            .expect("keep mtime");
        drop(f);
        fs::set_permissions(&dst, meta.permissions()).expect("copy permissions");
    }
}

/// Replaces every form in one left-to-right pass (first match in `forms` order wins), never
/// rescanning output: a new root can hold an old one (`...-2` in `...-21`).
fn replace(hay: &[u8], forms: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hay.len());
    let mut i = 0;
    while i < hay.len() {
        if let Some((old, new)) = forms
            .iter()
            .find(|(o, _)| hay[i..].starts_with(o.as_bytes()))
        {
            out.extend_from_slice(new.as_bytes());
            i += old.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

/// Injected clock: a `Millis` counter.
pub struct Clock(pub Millis);

impl Clock {
    pub fn now(&self) -> Millis {
        self.0
    }

    /// Advances by `ms` and returns the new time.
    pub fn tick(&mut self, ms: i64) -> Millis {
        self.0 = Millis(self.0.0 + ms);
        self.0
    }
}

/// Seeds every randomized test runs with.
pub const SEEDS: [u64; 3] = [1, 0x5052_4e58, 0xdead_beef];

/// xorshift64; seed must be non-zero.
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform-enough value in `0..n` (`n > 0`).
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    /// 5 bytes of id entropy.
    pub fn id_bytes(&mut self) -> [u8; 5] {
        let b = self.next_u64().to_le_bytes();
        [b[0], b[1], b[2], b[3], b[4]]
    }
}
