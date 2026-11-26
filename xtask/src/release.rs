//! Release commands (P9 R2): `tag-check`, `dist`, `sums`, `manifest`.

use sha2::{Digest as _, Sha256};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const COMMANDS: [&str; 4] = ["tag-check", "dist", "sums", "manifest"];

/// R1.3 targets, sorted.
pub const TARGETS: [&str; 6] = [
    "aarch64-apple-darwin",
    "aarch64-pc-windows-msvc",
    "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-musl",
];

const BINS: [&str; 2] = ["pernix", "pernixd"];
const WORKSPACE: &str = env!("CARGO_PKG_VERSION");
const EMPTY_MANIFEST: &str = "format 1\nversion 0.0.0\n";
/// Marker comment in `crates/pernix-api/src/placeholder.html`: its presence means no web app embedded.
const PLACEHOLDER_MARKER: &str = "pernix-web-placeholder";

pub enum Error {
    /// Bad arguments: caller prints usage, exit 2.
    Usage,
    /// One line naming the value, exit 1.
    Fail(String),
}

impl From<String> for Error {
    fn from(m: String) -> Self {
        Error::Fail(m)
    }
}

pub fn run(cmd: &str, args: &[OsString]) -> Result<(), Error> {
    let mut a = Args::parse(args)?;
    match cmd {
        "tag-check" => {
            let tag = match a.free.len() {
                1 => a.free.remove(0),
                _ => return Err(Error::Usage),
            };
            a.done()?;
            Ok(tag_check(&tag, WORKSPACE)?)
        }
        "dist" => {
            let target = a.one("--target")?;
            let version = a.one("--version")?;
            let out = a.one("--out")?;
            a.done()?;
            let web_dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
            Ok(dist_in(&target, &version, Path::new(&out), &web_dist)?)
        }
        "sums" => {
            let version = a.one("--version")?;
            let dir = a.one("--dir")?;
            let targets = a.targets()?;
            a.done()?;
            let dir = Path::new(&dir);
            let text = sums_text(dir, &version, &targets)?;
            Ok(write(&dir.join("SHA256SUMS"), &text)?)
        }
        "manifest" if a.empty => {
            a.empty = false;
            let out = a.one("--out")?;
            a.done()?;
            Ok(write(Path::new(&out), EMPTY_MANIFEST)?)
        }
        "manifest" => {
            let sums = a.one("--sums")?;
            let version = a.one("--version")?;
            let url_base = a.one("--url-base")?;
            let out = a.one("--out")?;
            let targets = a.targets()?;
            a.done()?;
            let text = fs::read_to_string(&sums).map_err(|e| format!("cannot read {sums}: {e}"))?;
            let m = manifest_text(&sums, &text, &version, &url_base, &targets)?;
            Ok(write(Path::new(&out), &m)?)
        }
        _ => Err(Error::Usage),
    }
}

/// Hand-parsed `--flag value` pairs, `--empty`, and positional args.
struct Args {
    flags: Vec<(String, String)>,
    free: Vec<String>,
    empty: bool,
}

impl Args {
    fn parse(args: &[OsString]) -> Result<Self, Error> {
        let mut a = Args {
            flags: Vec::new(),
            free: Vec::new(),
            empty: false,
        };
        let mut it = args
            .iter()
            .map(|s| s.clone().into_string().map_err(|_| Error::Usage));
        while let Some(s) = it.next() {
            let s = s?;
            match s.as_str() {
                "--empty" => a.empty = true,
                "--target" | "--version" | "--out" | "--dir" | "--sums" | "--url-base" => {
                    let v = it.next().ok_or(Error::Usage)??;
                    a.flags.push((s, v));
                }
                _ if s.starts_with('-') => return Err(Error::Usage),
                _ => a.free.push(s),
            }
        }
        Ok(a)
    }

    fn one(&mut self, name: &str) -> Result<String, Error> {
        let mut vals = self.take(name);
        match (vals.pop(), vals.is_empty()) {
            (Some(v), true) => Ok(v),
            _ => Err(Error::Usage),
        }
    }

    fn targets(&mut self) -> Result<Vec<String>, Error> {
        let t = self.take("--target");
        for x in &t {
            check_target(x)?;
        }
        Ok(t)
    }

    fn take(&mut self, name: &str) -> Vec<String> {
        let (hit, rest) = std::mem::take(&mut self.flags)
            .into_iter()
            .partition(|(k, _)| k == name);
        self.flags = rest;
        hit.into_iter().map(|(_, v)| v).collect::<Vec<_>>()
    }

    /// Anything left over is an argument this command does not take.
    fn done(&self) -> Result<(), Error> {
        if self.flags.is_empty() && self.free.is_empty() && !self.empty {
            Ok(())
        } else {
            Err(Error::Usage)
        }
    }
}

pub fn tag_check(tag: &str, workspace: &str) -> Result<(), String> {
    if tag.strip_prefix('v') == Some(workspace) {
        Ok(())
    } else {
        Err(format!("tag {tag} != workspace {workspace}"))
    }
}

pub fn exe(target: &str) -> &'static str {
    if target.ends_with("-windows-msvc") {
        ".exe"
    } else {
        ""
    }
}

fn asset(bin: &str, version: &str, target: &str) -> String {
    format!("{bin}-{version}-{target}{}", exe(target))
}

fn check_target(t: &str) -> Result<(), String> {
    if TARGETS.contains(&t) {
        Ok(())
    } else {
        Err(format!("unknown target {t}"))
    }
}

fn check_version(v: &str) -> Result<(), String> {
    let parts: Vec<_> = v.split('.').collect();
    let ok = parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if ok {
        Ok(())
    } else {
        Err(format!("bad version {v}"))
    }
}

/// `--target` list (default `TARGETS`) sorted, deduped.
fn target_set(targets: &[String]) -> BTreeSet<&str> {
    if targets.is_empty() {
        TARGETS.into_iter().collect()
    } else {
        targets.iter().map(String::as_str).collect()
    }
}

/// Asset names for `targets` × `BINS`, sorted.
pub fn expected_names(version: &str, targets: &[String]) -> BTreeSet<String> {
    target_set(targets)
        .into_iter()
        .flat_map(|t| BINS.map(|b| asset(b, version, t)))
        .collect()
}

/// DR4: the built `pernixd` holds `VERSION_LINE` for `version`.
pub fn version_line_ok(bytes: &[u8], version: &str) -> bool {
    let needle = format!("pernixd {version}\n");
    bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn dist_in(target: &str, version: &str, out: &Path, web_dist: &Path) -> Result<(), String> {
    if version != WORKSPACE {
        return Err(format!("version {version} != workspace {WORKSPACE}"));
    }
    check_target(target)?;
    if !web_dist.join("index.html").is_file() {
        return Err("web/dist/index.html missing: run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build".into());
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.args([
        "build",
        "--release",
        "--locked",
        "-p",
        "pernix-cli",
        "-p",
        "pernix-daemon",
    ])
    .args(["--bin", "pernix", "--bin", "pernixd", "--target", target])
    .env("PERNIX_LIVE_SVC", "1") // DR3: only here, only on cargo build (R2.6)
    .env("PERNIX_WEB", "require"); // R7.2
    if target.ends_with("-linux-musl") {
        let var = format!(
            "CARGO_TARGET_{}_LINKER",
            target.to_uppercase().replace('-', "_")
        );
        cmd.env(var, "rust-lld"); // DR2
    }
    let status = cmd.status().map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build --target {target} failed ({status})"));
    }
    // shortcut: ignores a `build.target-dir` cargo config, add it if the repo ever sets one.
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target"));
    copy_built(
        &target_dir.join(target).join("release"),
        out,
        target,
        version,
        web_dist,
    )
}

/// Copies the built binaries from `built` into `out` under their asset names.
fn copy_built(
    built: &Path,
    out: &Path,
    target: &str,
    version: &str,
    web_dist: &Path,
) -> Result<(), String> {
    // Check every built file before copying any, so a failure leaves nothing in `out`.
    for bin in BINS {
        let from = built.join(format!("{bin}{}", exe(target)));
        if !from.is_file() {
            return Err(format!("missing binary {}", from.display()));
        }
        if bin == "pernixd" {
            let bytes =
                fs::read(&from).map_err(|e| format!("cannot read {}: {e}", from.display()))?;
            if !version_line_ok(&bytes, version) {
                return Err(format!(
                    "{}: version line \"pernixd {version}\" absent",
                    from.display()
                ));
            }
            web_check(&bytes, web_dist, &from)?;
        }
    }
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    for bin in BINS {
        let from = built.join(format!("{bin}{}", exe(target)));
        let to = out.join(asset(bin, version, target));
        fs::copy(&from, &to)
            .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))?;
    }
    Ok(())
}

/// R7.7: `pernixd` (`bytes`, read from `path`) embeds every file of `web_dist`, not the placeholder.
fn web_check(bytes: &[u8], web_dist: &Path, path: &Path) -> Result<(), String> {
    let has = |needle: &[u8]| needle.is_empty() || bytes.windows(needle.len()).any(|w| w == needle);
    if has(PLACEHOLDER_MARKER.as_bytes()) {
        return Err(format!(
            "{}: web app not embedded (placeholder build)",
            path.display()
        ));
    }
    // shortcut: naive contiguous search per file, about 30 files over a ~10 MB binary; switch to a single-pass multi-pattern search if `xtask dist` time grows noticeably.
    for rel in web_files(web_dist)? {
        let file = web_dist.join(&rel);
        let want = fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        if !has(&want) {
            return Err(format!(
                "{}: bytes of web/dist/{rel} absent",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Files the embed takes from `dir` (as `embed::scan`): no dotfiles or dot dirs, `.br`/`.gz` only beside their base. Sorted.
fn web_files(dir: &Path) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeSet<String>) -> Result<(), String> {
        let io = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
        for ent in fs::read_dir(dir).map_err(io)? {
            let ent = ent.map_err(io)?;
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let rel = format!("{prefix}{name}");
            if ent.file_type().map_err(io)?.is_dir() {
                walk(&ent.path(), &format!("{rel}/"), out)?;
            } else {
                out.insert(rel);
            }
        }
        Ok(())
    }
    let mut all = BTreeSet::new();
    walk(dir, "", &mut all)?;
    Ok(all
        .iter()
        .filter(|f| {
            let base = f.strip_suffix(".br").or_else(|| f.strip_suffix(".gz"));
            base.is_none_or(|b| all.contains(b))
        })
        .cloned()
        .collect())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let fail = |e: std::io::Error| format!("cannot hash {}: {e}", path.display());
    let mut f = fs::File::open(path).map_err(fail)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match f.read(&mut buf).map_err(fail)? {
            0 => break,
            n => h.update(&buf[..n]),
        }
    }
    Ok(hex(h.finalize().into()))
}

fn hex(d: [u8; 32]) -> String {
    d.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// `SHA256SUMS` text for `dir`, which must hold exactly the expected assets
/// (plus an optional `SHA256SUMS`, `manifest.txt`).
pub fn sums_text(dir: &Path, version: &str, targets: &[String]) -> Result<String, String> {
    check_version(version)?;
    let want = expected_names(version, targets);
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    let mut have = BTreeSet::new();
    for e in entries {
        let e = e.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        have.insert(e.file_name().to_string_lossy().into_owned());
    }
    if let Some(m) = want.iter().find(|n| !have.contains(*n)) {
        return Err(format!("missing binary {}", dir.join(m).display()));
    }
    let extra = have
        .iter()
        .find(|n| !want.contains(*n) && *n != "SHA256SUMS" && *n != "manifest.txt");
    if let Some(x) = extra {
        return Err(format!("unexpected file {}", dir.join(x).display()));
    }
    let mut text = String::new();
    for name in &want {
        let _ = writeln!(text, "{}  {name}", sha256_file(&dir.join(name))?);
    }
    Ok(text)
}

fn check_url_base(u: &str) -> Result<(), String> {
    let loopback = u.strip_prefix("http://127.0.0.1:").is_some_and(|rest| {
        let port_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        port_len > 0 && (rest.len() == port_len || rest.as_bytes()[port_len] == b'/')
    });
    let ok = (u.len() > "https://".len() && u.starts_with("https://") || loopback)
        && !u.ends_with('/')
        && !u.chars().any(char::is_whitespace);
    if ok {
        Ok(())
    } else {
        Err(format!("bad url base {u}"))
    }
}

/// Manifest text from `SHA256SUMS` text (`src` names it in errors).
pub fn manifest_text(
    src: &str,
    sums: &str,
    version: &str,
    url_base: &str,
    targets: &[String],
) -> Result<String, String> {
    check_version(version)?;
    check_url_base(url_base)?;
    let mut hashes = std::collections::BTreeMap::new();
    for (i, line) in sums.split_terminator('\n').enumerate() {
        let parsed = line.split_at_checked(64).and_then(|(hex, rest)| {
            let name = rest.strip_prefix("  ")?;
            let hex_ok = hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            (hex_ok && !name.is_empty() && !name.chars().any(char::is_whitespace))
                .then_some((name, hex))
        });
        let Some((name, hex)) = parsed else {
            return Err(format!("{src}:{}: bad line", i + 1));
        };
        if hashes.insert(name, hex).is_some() {
            return Err(format!("{src}: duplicate {name}"));
        }
    }
    let want = expected_names(version, targets);
    if let Some(m) = want.iter().find(|n| !hashes.contains_key(n.as_str())) {
        return Err(format!("{src} lacks {m}"));
    }
    if let Some(x) = hashes.keys().find(|n| !want.contains(**n)) {
        return Err(format!("{src} lists unexpected {x}"));
    }
    let mut m = format!("format 1\nversion {version}\n");
    for t in target_set(targets) {
        for bin in BINS {
            let a = asset(bin, version, t);
            let _ = writeln!(
                m,
                "asset {t} {bin} {a} {} {url_base}/{a}",
                hashes[a.as_str()]
            );
        }
    }
    Ok(m)
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let d =
                std::env::temp_dir().join(format!("pernix-xtask-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            Scratch(d)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn one(t: &str) -> Vec<String> {
        vec![t.to_owned()]
    }

    /// Fixed sums: each asset's hash is the SHA-256 of its own name.
    fn fixed_sums(version: &str) -> String {
        super::expected_names(version, &[])
            .iter()
            .fold(String::new(), |mut s, n| {
                let _ = writeln!(s, "{}  {n}", hex(Sha256::digest(n.as_bytes()).into()));
                s
            })
    }

    #[test]
    fn tag_check_ok() {
        assert!(tag_check("v0.1.0", "0.1.0").is_ok());
    }

    #[test]
    fn tag_check_mismatch_names_both() {
        assert_eq!(
            tag_check("v0.2.0", "0.1.0").unwrap_err(),
            "tag v0.2.0 != workspace 0.1.0"
        );
        assert!(tag_check("0.1.0", "0.1.0").is_err());
        assert!(tag_check("v0.1.0-rc1", "0.1.0").is_err());
    }

    #[test]
    fn expected_names() {
        let all = super::expected_names("1.2.3", &[]);
        assert_eq!(all.len(), 12);
        assert!(all.contains("pernix-1.2.3-x86_64-pc-windows-msvc.exe"));
        assert!(all.contains("pernixd-1.2.3-aarch64-unknown-linux-musl"));
        let mut sorted = TARGETS.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, TARGETS);
        let mac: Vec<_> = super::expected_names("1.2.3", &one("aarch64-apple-darwin"))
            .into_iter()
            .collect();
        assert_eq!(
            mac,
            [
                "pernix-1.2.3-aarch64-apple-darwin",
                "pernixd-1.2.3-aarch64-apple-darwin"
            ]
        );
    }

    #[test]
    fn exe_suffix() {
        for t in TARGETS {
            assert_eq!(exe(t) == ".exe", t.contains("windows"), "{t}");
        }
    }

    #[test]
    fn version_line_check() {
        assert!(version_line_ok(b"\0\0pernixd 0.1.0\n\0", "0.1.0"));
        assert!(!version_line_ok(b"\0pernixd 0.1.0\0", "0.1.0"));
        assert!(!version_line_ok(b"pernixd 0.1.1\n", "0.1.0"));
        assert!(!version_line_ok(b"", "0.1.0"));
    }

    fn mac_dir(name: &str) -> Scratch {
        let s = Scratch::new(name);
        fs::write(s.0.join("pernix-0.1.0-aarch64-apple-darwin"), b"a").unwrap();
        fs::write(s.0.join("pernixd-0.1.0-aarch64-apple-darwin"), b"b").unwrap();
        s
    }

    #[test]
    fn sums_golden() {
        let s = mac_dir("sums-golden");
        fs::write(s.0.join("manifest.txt"), b"ignored").unwrap();
        let text = sums_text(&s.0, "0.1.0", &one("aarch64-apple-darwin")).unwrap();
        assert_eq!(
            text,
            "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb  pernix-0.1.0-aarch64-apple-darwin\n\
             3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d  pernixd-0.1.0-aarch64-apple-darwin\n"
        );
    }

    #[test]
    fn sums_twice_identical() {
        let s = mac_dir("sums-twice");
        let t = one("aarch64-apple-darwin");
        let a = sums_text(&s.0, "0.1.0", &t).unwrap();
        write(&s.0.join("SHA256SUMS"), &a).unwrap();
        let b = sums_text(&s.0, "0.1.0", &t).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn sums_missing_binary_fails() {
        let s = mac_dir("sums-missing");
        fs::remove_file(s.0.join("pernixd-0.1.0-aarch64-apple-darwin")).unwrap();
        let e = sums_text(&s.0, "0.1.0", &one("aarch64-apple-darwin")).unwrap_err();
        assert!(
            e.starts_with("missing binary ") && e.ends_with("pernixd-0.1.0-aarch64-apple-darwin"),
            "{e}"
        );
        let e = sums_text(&s.0, "0.1.0", &[]).unwrap_err();
        assert!(e.starts_with("missing binary "), "{e}");
    }

    #[test]
    fn sums_extra_file_fails() {
        let s = mac_dir("sums-extra");
        fs::write(s.0.join("stray.txt"), b"x").unwrap();
        let e = sums_text(&s.0, "0.1.0", &one("aarch64-apple-darwin")).unwrap_err();
        assert!(
            e.starts_with("unexpected file ") && e.ends_with("stray.txt"),
            "{e}"
        );
    }

    const URL: &str = "https://example.com/r/v0.1.0";

    #[test]
    fn manifest_golden() {
        let m = manifest_text("SHA256SUMS", &fixed_sums("0.1.0"), "0.1.0", URL, &[]).unwrap();
        assert_eq!(m, include_str!("../../tests/fixtures/release/manifest.txt"));
        assert_eq!(m.lines().count(), 14);
    }

    #[test]
    fn manifest_bad_line_fails() {
        let good = fixed_sums("0.1.0");
        let first = good.lines().next().unwrap();
        let cases = [
            first.to_uppercase(),         // uppercase hex
            first.replacen("  ", " ", 1), // one space
            first[1..].to_owned(),        // 63 hex
            format!("{first}\r"),         // CRLF
            format!("{first} x"),         // whitespace in name
            String::new(),                // blank line
        ];
        for bad in cases {
            let text = good.replacen(first, &bad, 1);
            let e = manifest_text("S", &text, "0.1.0", URL, &[]).unwrap_err();
            assert_eq!(e, "S:1: bad line", "{bad:?}");
        }
    }

    #[test]
    fn manifest_set_mismatch_fails() {
        let good = fixed_sums("0.1.0");
        let cut = good.trim_end().rfind('\n').unwrap() + 1;
        let without_last = &good[..cut];
        let e = manifest_text("S", without_last, "0.1.0", URL, &[]).unwrap_err();
        assert_eq!(e, "S lacks pernixd-0.1.0-x86_64-unknown-linux-musl");
        let e = manifest_text("S", &good, "0.1.0", URL, &one("aarch64-apple-darwin")).unwrap_err();
        assert!(e.starts_with("S lists unexpected "), "{e}");
        let dup = format!("{good}{}\n", good.lines().next().unwrap());
        assert!(
            manifest_text("S", &dup, "0.1.0", URL, &[])
                .unwrap_err()
                .starts_with("S: duplicate ")
        );
        let e = manifest_text("S", &good, "0.2.0", URL, &[]).unwrap_err();
        assert!(e.starts_with("S lacks "), "{e}");
    }

    #[test]
    fn manifest_url_rules() {
        let sums = fixed_sums("0.1.0");
        for ok in [URL, "http://127.0.0.1:8080", "http://127.0.0.1:1/a/b"] {
            assert!(manifest_text("S", &sums, "0.1.0", ok, &[]).is_ok(), "{ok}");
        }
        for bad in [
            "http://example.com/r",
            "https://example.com/r/",
            "https://",
            "https://example.com/a b",
            "http://127.0.0.1/r",
            "http://127.0.0.1:x/r",
            "http://127.0.0.1:80x",
            "ftp://127.0.0.1:1",
        ] {
            assert_eq!(
                manifest_text("S", &sums, "0.1.0", bad, &[]).unwrap_err(),
                format!("bad url base {bad}")
            );
        }
    }

    #[test]
    fn dist_bad_version_line_copies_nothing() {
        let s = Scratch::new("dist-bad-line");
        let (built, out) = (s.0.join("built"), s.0.join("out"));
        fs::create_dir_all(&built).unwrap();
        fs::write(built.join("pernix"), b"a").unwrap();
        fs::write(built.join("pernixd"), b"pernixd 9.9.9\n").unwrap();
        let web = s.0.join("web");
        fs::create_dir_all(&web).unwrap();
        let e = copy_built(&built, &out, "aarch64-apple-darwin", "0.1.0", &web).unwrap_err();
        assert!(e.ends_with("version line \"pernixd 0.1.0\" absent"), "{e}");
        let left: Vec<_> = fs::read_dir(&out)
            .map(|d| d.map(|e| e.unwrap().file_name()).collect())
            .unwrap_or_default();
        assert!(left.is_empty(), "{left:?}");
    }

    fn out_files(out: &Path) -> Vec<OsString> {
        fs::read_dir(out)
            .map(|d| d.map(|e| e.unwrap().file_name()).collect())
            .unwrap_or_default()
    }

    const INDEX: &[u8] = b"<!doctype html><script src=/assets/a-12345678.js></script>";
    const JS: &[u8] = b"console.log('web app js')";
    const GZ: &[u8] = b"\x1f\x8bfake gz of a-12345678.js";

    /// Scratch `web/dist` (index, one hashed js and its `.gz`, a `.vite` dir and an orphan `.br`)
    /// and a `built` dir whose `pernixd` is the version line plus `parts`.
    fn web_case(name: &str, parts: &[&[u8]]) -> (Scratch, PathBuf, PathBuf, PathBuf) {
        let s = Scratch::new(name);
        let (built, out, web) = (s.0.join("built"), s.0.join("out"), s.0.join("dist"));
        fs::create_dir_all(web.join("assets")).unwrap();
        fs::create_dir_all(web.join(".vite")).unwrap();
        fs::write(web.join("index.html"), INDEX).unwrap();
        fs::write(web.join("assets/a-12345678.js"), JS).unwrap();
        fs::write(web.join("assets/a-12345678.js.gz"), GZ).unwrap();
        fs::write(web.join(".vite/manifest.json"), b"not embedded").unwrap();
        fs::write(web.join("assets/gone-12345678.js.br"), b"orphan").unwrap();
        fs::create_dir_all(&built).unwrap();
        fs::write(built.join("pernix"), b"a").unwrap();
        let mut d = b"\0pernixd 0.1.0\n\0".to_vec();
        for p in parts {
            d.extend_from_slice(p);
            d.push(0);
        }
        fs::write(built.join("pernixd"), d).unwrap();
        (s, built, out, web)
    }

    #[test]
    fn dist_placeholder_build_copies_nothing() {
        let (_s, built, out, web) = web_case(
            "dist-placeholder",
            &[b"<!-- pernix-web-placeholder -->", INDEX, JS, GZ],
        );
        let e = copy_built(&built, &out, "aarch64-apple-darwin", "0.1.0", &web).unwrap_err();
        assert!(
            e.ends_with("pernixd: web app not embedded (placeholder build)"),
            "{e}"
        );
        assert!(out_files(&out).is_empty());
    }

    #[test]
    fn dist_index_absent_copies_nothing() {
        let (_s, built, out, web) = web_case("dist-index-absent", &[JS, GZ]);
        let e = copy_built(&built, &out, "aarch64-apple-darwin", "0.1.0", &web).unwrap_err();
        assert!(
            e.ends_with("pernixd: bytes of web/dist/index.html absent"),
            "{e}"
        );
        assert!(out_files(&out).is_empty());
    }

    #[test]
    fn dist_asset_absent_copies_nothing() {
        let (_s, built, out, web) = web_case("dist-asset-absent", &[INDEX, GZ]);
        let e = copy_built(&built, &out, "aarch64-apple-darwin", "0.1.0", &web).unwrap_err();
        assert!(
            e.ends_with("pernixd: bytes of web/dist/assets/a-12345678.js absent"),
            "{e}"
        );
        assert!(out_files(&out).is_empty());
        let (_s, built, out, web) = web_case("dist-gz-absent", &[INDEX, JS]);
        let e = copy_built(&built, &out, "aarch64-apple-darwin", "0.1.0", &web).unwrap_err();
        assert!(
            e.ends_with("web/dist/assets/a-12345678.js.gz absent"),
            "{e}"
        );
        assert!(out_files(&out).is_empty());
    }

    #[test]
    fn dist_all_web_bytes_present_copies() {
        let (_s, built, out, web) = web_case("dist-all-present", &[GZ, JS, INDEX]);
        copy_built(&built, &out, "aarch64-apple-darwin", "0.1.0", &web).unwrap();
        let mut got = out_files(&out);
        got.sort();
        assert_eq!(
            got,
            [
                "pernix-0.1.0-aarch64-apple-darwin",
                "pernixd-0.1.0-aarch64-apple-darwin"
            ]
        );
    }

    #[test]
    fn dist_without_web_dist_refused_before_cargo() {
        let s = Scratch::new("dist-no-web");
        let out = s.0.join("out");
        // The index check returns before `Command::new`, so cargo never runs here.
        let e = dist_in(
            "aarch64-apple-darwin",
            WORKSPACE,
            &out,
            &s.0.join("web/dist"),
        )
        .unwrap_err();
        assert_eq!(
            e,
            "web/dist/index.html missing: run pnpm --dir web install --frozen-lockfile && pnpm --dir web run build"
        );
        assert!(!out.exists());
    }

    #[test]
    fn placeholder_holds_marker() {
        let html = include_str!("../../crates/pernix-api/src/placeholder.html");
        assert!(html.contains(PLACEHOLDER_MARKER));
    }

    /// R2.6: the live-service flag reaches only the `cargo build` child; xtask spawns no `cargo test`.
    #[test]
    fn no_live_cargo_test() {
        let src = include_str!("release.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        let flag = ["PERNIX", "LIVE", "SVC"].join("_");
        let hits: Vec<_> = code.lines().filter(|l| l.contains(&flag)).collect();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(
            hits[0]
                .trim_start()
                .starts_with(&format!(".env(\"{flag}\", \"1\")")),
            "{hits:?}"
        );
        let cmd = &code[code.find("Command::new(").unwrap()..code.find(&flag).unwrap()];
        assert!(cmd.contains("\"build\""), "{cmd}");
        assert_eq!(code.matches("Command::new(").count(), 1);
        assert!(!code.contains("\"test\""));
    }

    #[test]
    fn manifest_empty() {
        let s = Scratch::new("manifest-empty");
        let out = s.0.join("manifest.txt");
        let args: Vec<OsString> = [
            "--empty".into(),
            "--out".into(),
            out.clone().into_os_string(),
        ]
        .into();
        assert!(run("manifest", &args).is_ok());
        assert_eq!(
            fs::read_to_string(&out).unwrap(),
            "format 1\nversion 0.0.0\n"
        );
        let extra: Vec<OsString> = ["--empty", "--out", "x", "--version", "0.1.0"]
            .map(OsString::from)
            .into();
        assert!(matches!(run("manifest", &extra), Err(Error::Usage)));
    }
}
