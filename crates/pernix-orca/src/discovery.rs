//! Runtime discovery like the Orca CLI (R1.1-R1.3, DD7).

use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::json::{Scanner, Span, Token, unescape};
use crate::route::Reason;

/// Discovery file name in the user-data dir.
pub const FILE: &str = "orca-runtime.json";
/// Larger discovery files are `DiscoveryInvalid` (Orca writes < 1 KiB).
const MAX_FILE: u64 = 64 << 10;

/// Auth token, pre-escaped for the request line once at discovery (DD5). Never formatted.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Box<[u8]>);

impl Secret {
    pub fn new(escaped: Box<[u8]>) -> Secret {
        Secret(escaped)
    }

    /// Escaped bytes for the request line only.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Operating system whose default user-data dir applies (`metadata.js` `getPlatformUserDataPath`).
#[allow(dead_code)] // one variant per target; the tests build the others
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    #[cfg(target_os = "macos")]
    pub const CURRENT: Os = Os::Mac;
    #[cfg(windows)]
    pub const CURRENT: Os = Os::Windows;
    #[cfg(not(any(target_os = "macos", windows)))]
    pub const CURRENT: Os = Os::Linux;
}

/// First local transport of the discovery file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    Unix(PathBuf),
    /// NUL-terminated UTF-16 pipe name, cached for `CreateFileW` (DD6).
    Pipe(Box<[u16]>),
}

#[derive(Clone, Debug)]
pub struct Discovery {
    pub runtime_id: Box<str>,
    pub token: Secret,
    pub endpoint: Endpoint,
}

/// User-data dir: caller path, else `ORCA_USER_DATA_PATH`, else the `os` default from `env`.
/// Empty variables count as unset.
pub fn user_data_dir(
    configured: Option<&Path>,
    os: Os,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, Reason> {
    if let Some(dir) = configured {
        return Ok(dir.to_path_buf());
    }
    let var = |key: &str| env(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("ORCA_USER_DATA_PATH") {
        return Ok(dir);
    }
    let base = match os {
        Os::Mac => var("HOME").map(|h| h.join("Library").join("Application Support")),
        Os::Windows => var("APPDATA"),
        Os::Linux => var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config"))),
    };
    Ok(base.ok_or(Reason::DiscoveryMissing)?.join("orca"))
}

/// Reads and parses `orca-runtime.json` in `dir`; unix endpoints pass the trust check.
pub fn read(dir: &Path) -> Result<Discovery, Reason> {
    let mut file = File::open(dir.join(FILE)).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Reason::DiscoveryMissing,
        _ => Reason::DiscoveryInvalid,
    })?;
    let mut bytes = Vec::new();
    (&mut file)
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Reason::DiscoveryInvalid)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Reason::DiscoveryInvalid);
    }
    let (runtime_id, token, endpoint) = parse(&bytes)?;
    #[cfg(unix)]
    if let Endpoint::Unix(socket) = &endpoint {
        use std::os::unix::fs::MetadataExt;
        let uid = file.metadata().map_err(|_| Reason::DiscoveryInvalid)?.uid();
        if !trusted(socket, uid) {
            return Err(Reason::UntrustedSocketDir);
        }
    }
    Ok(Discovery {
        runtime_id,
        token,
        endpoint,
    })
}

const INVALID: Reason = Reason::DiscoveryInvalid;

fn parse(src: &[u8]) -> Result<(Box<str>, Secret, Endpoint), Reason> {
    let mut sc = Scanner::new(src).map_err(|_| INVALID)?;
    if sc.next_token().map_err(|_| INVALID)? != Some(Token::ObjStart) {
        return Err(INVALID);
    }
    let (mut id, mut token, mut transports, mut legacy) = (None, None, None, None);
    while let Some(key) = sc.next_key().map_err(|_| INVALID)? {
        let value = sc.skip_value().map_err(|_| INVALID)?;
        match key.bytes(src) {
            b"runtimeId" => id = Some(value),
            b"authToken" => token = Some(value),
            b"transports" => transports = Some(value),
            b"transport" => legacy = Some(value),
            _ => {}
        }
    }
    sc.finish().map_err(|_| INVALID)?;
    let id = unescape(string(src, id).ok_or(INVALID)?).map_err(|_| INVALID)?;
    let token = string(src, token).ok_or(INVALID)?;
    // Validated here, then kept escaped: the request line embeds it verbatim (DD5).
    unescape(token).map_err(|_| INVALID)?;
    let mut endpoint = None;
    if let Some(list) = transports.map(|t| t.bytes(src))
        && let Ok(mut sc) = Scanner::new(list)
        && sc.next_token() == Ok(Some(Token::ArrStart))
    {
        let mut i = 0;
        while endpoint.is_none() && sc.next_elem(i).map_err(|_| INVALID)? {
            endpoint = local(sc.skip_value().map_err(|_| INVALID)?.bytes(list))?;
            i += 1;
        }
    }
    if endpoint.is_none()
        && let Some(t) = legacy
    {
        endpoint = local(t.bytes(src))?;
    }
    let endpoint = endpoint.ok_or(Reason::NoLocalTransport)?;
    Ok((id, Secret::new(token.into()), endpoint))
}

/// Inner escaped bytes of a string value span (which includes the quotes), else `None`.
fn string(src: &[u8], value: Option<Span>) -> Option<&[u8]> {
    match value?.bytes(src) {
        [b'"', inner @ .., b'"'] => Some(inner),
        _ => None,
    }
}

/// A `{kind, endpoint}` object of this platform's kind (`unix`, Windows `named-pipe`), else `None`
/// (`websocket`, the other platform's kind: R1.3 `NoLocalTransport`).
fn local(src: &[u8]) -> Result<Option<Endpoint>, Reason> {
    let Ok(mut sc) = Scanner::new(src) else {
        return Ok(None);
    };
    if sc.next_token() != Ok(Some(Token::ObjStart)) {
        return Ok(None);
    }
    let (mut kind, mut endpoint) = (None, None);
    while let Some(key) = sc.next_key().map_err(|_| INVALID)? {
        let value = sc.skip_value().map_err(|_| INVALID)?;
        match key.bytes(src) {
            b"kind" => kind = string(src, Some(value)),
            b"endpoint" => endpoint = Some(value),
            _ => {}
        }
    }
    let unix = match kind {
        Some(b"unix") if cfg!(unix) => true,
        Some(b"named-pipe") if cfg!(windows) => false,
        _ => return Ok(None),
    };
    let path = unescape(string(src, endpoint).ok_or(INVALID)?).map_err(|_| INVALID)?;
    if path.is_empty() || path.contains('\0') {
        return Err(INVALID);
    }
    Ok(Some(if unix {
        Endpoint::Unix(PathBuf::from(&*path))
    } else {
        Endpoint::Pipe(path.encode_utf16().chain([0]).collect())
    }))
}

/// DD7: Orca refuses a socket under its daemon dir `.orca-daemon-<uid>` unless every dir from
/// the socket's own up to that one is a real dir owned by the discovery file's owner, mode `0o?00`.
#[cfg(unix)]
fn trusted(socket: &Path, uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    let daemon = socket.ancestors().position(|d| {
        d.file_name()
            .is_some_and(|n| n.as_encoded_bytes().starts_with(b".orca-daemon-"))
    });
    let Some(daemon) = daemon else {
        return true;
    };
    socket.ancestors().skip(1).take(daemon).all(|d| {
        std::fs::symlink_metadata(d)
            .is_ok_and(|m| m.is_dir() && m.uid() == uid && m.mode() & 0o077 == 0)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Fresh empty dir `po-<tag>-<pid>-<n>` under the temp dir (short, for unix socket paths),
    /// removed on drop. Keep it alive until every use of `path()` and every thread or process
    /// that uses it has ended.
    pub(crate) struct Scratch(PathBuf);

    impl Scratch {
        pub(crate) fn new(tag: &str) -> Scratch {
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("po-{tag}-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn scratch_removed_on_drop_and_panic() {
        let s = Scratch::new("drop");
        let dir = s.path().to_path_buf();
        assert!(dir.is_dir());
        drop(s);
        assert!(!dir.exists());

        let mut seen = None;
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let s = Scratch::new("panic");
            seen = Some(s.path().to_path_buf());
            panic!("boom");
        }));
        assert!(caught.is_err());
        assert!(!seen.expect("path recorded").exists());
    }

    fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let vars: Vec<(String, OsString)> = vars
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        move |key| vars.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn user_data_dir_table() {
        type Case<'a> = (
            Option<&'a str>,
            Os,
            &'a [(&'a str, &'a str)],
            Result<PathBuf, Reason>,
        );
        let p = PathBuf::from;
        let cases: &[Case<'_>] = &[
            (
                Some("/given"),
                Os::Mac,
                &[("ORCA_USER_DATA_PATH", "/env")],
                Ok(p("/given")),
            ),
            (
                None,
                Os::Linux,
                &[("ORCA_USER_DATA_PATH", "/env"), ("HOME", "/h")],
                Ok(p("/env")),
            ),
            (
                None,
                Os::Mac,
                &[("ORCA_USER_DATA_PATH", ""), ("HOME", "/h")],
                Ok(p("/h")
                    .join("Library")
                    .join("Application Support")
                    .join("orca")),
            ),
            (None, Os::Mac, &[], Err(Reason::DiscoveryMissing)),
            (
                None,
                Os::Windows,
                &[("APPDATA", "C:/a"), ("HOME", "/h")],
                Ok(p("C:/a").join("orca")),
            ),
            (
                None,
                Os::Windows,
                &[("HOME", "/h")],
                Err(Reason::DiscoveryMissing),
            ),
            (
                None,
                Os::Linux,
                &[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")],
                Ok(p("/x").join("orca")),
            ),
            (
                None,
                Os::Linux,
                &[("XDG_CONFIG_HOME", ""), ("HOME", "/h")],
                Ok(p("/h").join(".config").join("orca")),
            ),
            (
                None,
                Os::Linux,
                &[("APPDATA", "/a")],
                Err(Reason::DiscoveryMissing),
            ),
        ];
        for (configured, os, vars, want) in cases {
            let got = user_data_dir(configured.map(Path::new), *os, &env(vars));
            assert_eq!(&got, want, "{configured:?} {os:?} {vars:?}");
        }
    }

    fn read_json(json: &str) -> Result<Discovery, Reason> {
        let s = Scratch::new("disc");
        std::fs::write(s.path().join(FILE), json).unwrap();
        read(s.path())
    }

    #[test]
    fn read_reasons() {
        let s = Scratch::new("none");
        assert_eq!(read(s.path()).unwrap_err(), Reason::DiscoveryMissing);
        // This platform's transport kind.
        let unix = if cfg!(windows) {
            r#"{"kind":"named-pipe","endpoint":"/s.sock"}"#
        } else {
            r#"{"kind":"unix","endpoint":"/s.sock"}"#
        };
        let cases = [
            ("not json".to_string(), Reason::DiscoveryInvalid),
            ("[]".to_string(), Reason::DiscoveryInvalid),
            (format!(r#"{{"runtimeId":"r","transports":[{unix}]}}"#), Reason::DiscoveryInvalid),
            (format!(r#"{{"authToken":"t","transports":[{unix}]}}"#), Reason::DiscoveryInvalid),
            (format!(r#"{{"runtimeId":1,"authToken":"t","transports":[{unix}]}}"#), Reason::DiscoveryInvalid),
            (format!(r#"{{"runtimeId":"r","authToken":"\q","transports":[{unix}]}}"#), Reason::DiscoveryInvalid),
            (format!(r#"{{"runtimeId":"r","authToken":"t","transports":[{}]}}"#, unix.replace("/s.sock", "")), Reason::DiscoveryInvalid),
            (r#"{"runtimeId":"r","authToken":"t"}"#.into(), Reason::NoLocalTransport),
            (r#"{"runtimeId":"r","authToken":"t","transports":[{"kind":"websocket","endpoint":"ws://x"}]}"#.into(), Reason::NoLocalTransport),
            (r#"{"runtimeId":"r","authToken":"t","transports":[]}"#.into(), Reason::NoLocalTransport),
        ];
        for (json, want) in cases {
            assert_eq!(read_json(&json).unwrap_err(), want, "{json}");
        }
        let big = format!(
            r#"{{"runtimeId":"r","authToken":"t","pad":"{}"}}"#,
            "x".repeat(70_000)
        );
        assert_eq!(read_json(&big).unwrap_err(), Reason::DiscoveryInvalid);
    }

    #[test]
    fn read_endpoints_and_token() {
        let d = read_json(
            r#"{"runtimeId":"rt\u0031","authToken":"a\"b\\c","extra":{"x":[1]},
                "transports":[{"kind":"websocket","endpoint":"ws://x"},
                              {"kind":"unix","endpoint":"/tmp/o.sock"},
                              {"kind":"named-pipe","endpoint":"\\\\.\\pipe\\o"}]}"#,
        )
        .unwrap();
        assert_eq!(&*d.runtime_id, "rt1");
        assert_eq!(d.token.expose(), br#"a\"b\\c"#); // still escaped for the request line
        assert_eq!(format!("{:?}", d.token), "<redacted>");
        assert!(!format!("{d:?}").contains("a\\\"b"));
        let want: Vec<u16> = r"\\.\pipe\o".encode_utf16().chain([0]).collect();
        if cfg!(windows) {
            assert_eq!(d.endpoint, Endpoint::Pipe(want.into()));
        } else {
            assert_eq!(d.endpoint, Endpoint::Unix(PathBuf::from("/tmp/o.sock")));
        }
        if cfg!(windows) {
            return; // the unix cases below are foreign there
        }

        let legacy = read_json(
            r#"{"runtimeId":"r","authToken":"t","transport":{"kind":"unix","endpoint":"/l.sock"}}"#,
        )
        .unwrap();
        assert_eq!(legacy.endpoint, Endpoint::Unix(PathBuf::from("/l.sock")));
        let fallback = read_json(
            r#"{"runtimeId":"r","authToken":"t","transports":[{"kind":"websocket","endpoint":"ws://x"}],"transport":{"kind":"unix","endpoint":"/l.sock"}}"#,
        )
        .unwrap();
        assert_eq!(fallback.endpoint, Endpoint::Unix(PathBuf::from("/l.sock")));
    }

    /// R1.3: the other platform's transport is not local here (else `Connect(Unsupported)` at call time).
    #[test]
    fn foreign_transport_is_no_local_transport() {
        let unix = r#"{"kind":"unix","endpoint":"/tmp/o.sock"}"#;
        let pipe = r#"{"kind":"named-pipe","endpoint":"\\\\.\\pipe\\o"}"#;
        let (native, foreign) = if cfg!(windows) {
            (pipe, unix)
        } else {
            (unix, pipe)
        };
        let only = format!(r#"{{"runtimeId":"r","authToken":"t","transports":[{foreign}]}}"#);
        assert_eq!(read_json(&only).unwrap_err(), Reason::NoLocalTransport);
        let legacy = format!(r#"{{"runtimeId":"r","authToken":"t","transport":{foreign}}}"#);
        assert_eq!(read_json(&legacy).unwrap_err(), Reason::NoLocalTransport);
        let both =
            format!(r#"{{"runtimeId":"r","authToken":"t","transports":[{foreign},{native}]}}"#);
        let d = read_json(&both).unwrap();
        assert_eq!(matches!(d.endpoint, Endpoint::Pipe(_)), cfg!(windows));
    }

    #[cfg(unix)]
    #[test]
    fn untrusted_socket_dir() {
        use std::os::unix::fs::PermissionsExt;
        let s = Scratch::new("trust");
        let dir = s.path().to_path_buf();
        let daemon = dir.join(".orca-daemon-1");
        let rt = daemon.join("rt");
        std::fs::create_dir_all(&rt).unwrap();
        let mode =
            |p: &Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        mode(&daemon, 0o700);
        mode(&rt, 0o700);
        let json = format!(
            r#"{{"runtimeId":"r","authToken":"t","transports":[{{"kind":"unix","endpoint":"{}"}}]}}"#,
            rt.join("o.sock").display()
        );
        std::fs::write(dir.join(FILE), &json).unwrap();
        assert!(read(&dir).is_ok());
        mode(&rt, 0o755);
        assert_eq!(read(&dir).unwrap_err(), Reason::UntrustedSocketDir);
        mode(&rt, 0o700);
        mode(&daemon, 0o750);
        assert_eq!(read(&dir).unwrap_err(), Reason::UntrustedSocketDir);
        // Outside a daemon dir no check applies (the scratch dir's parent may be world-readable).
        mode(&daemon, 0o755);
        let free = json.replace(".orca-daemon-1", "plain");
        std::fs::write(dir.join(FILE), free).unwrap();
        assert!(read(&dir).is_ok());
    }
}
