//! R2 definitions: pure renderers from paths, flags and the captured `PATH` (C4: nothing else).
//!
//! shortcut: non-UTF-8 path bytes are rendered lossily; upgrade to a refusal if a real
//! HOME or `--data-dir` ever holds them.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::Path;

use crate::manager::{Def, Kind};

#[derive(Clone, Copy, Debug)]
pub struct Spec<'a> {
    /// `<bin>/pernixd[.exe]`.
    pub exe: &'a Path,
    /// Non-default `--data-dir` only.
    pub data_dir: Option<&'a Path>,
    pub manager: Kind,
    /// From [`crate::capture::path_env`] (launchd, systemd).
    pub path_env: Option<&'a OsStr>,
    /// `USERDOMAIN\USERNAME` (Task Scheduler `UserId`).
    pub user: Option<&'a str>,
}

impl<'a> Spec<'a> {
    pub fn of(def: &'a Def, path_env: Option<&'a OsStr>, user: Option<&'a str>) -> Self {
        Spec {
            exe: &def.exe,
            data_dir: def.data_dir.as_deref(),
            manager: def.kind,
            path_env,
            user,
        }
    }
}

fn xml(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c => o.push(c),
        }
    }
    o
}

/// A newline or other control character would inject unit directives or break the XML.
pub fn has_control(p: &OsStr) -> bool {
    p.to_string_lossy().chars().any(char::is_control)
}

fn lossy(p: &OsStr) -> String {
    p.to_string_lossy().into_owned()
}

/// Windows command-line quoting for a path (no `"` possible in Windows paths): a trailing
/// backslash run is doubled so it does not escape the closing quote.
fn win_quote(s: &str) -> String {
    let trail = s.len() - s.trim_end_matches('\\').len();
    format!("\"{s}{}\"", "\\".repeat(trail))
}

/// Windows args after the exe: `run --service <m>` [+ `--data-dir "<d>"`].
fn win_args(spec: &Spec<'_>) -> String {
    let mut a = format!("run --service {}", spec.manager.as_str());
    if let Some(d) = spec.data_dir {
        let _ = write!(a, " --data-dir {}", win_quote(&lossy(d.as_os_str())));
    }
    a
}

/// launchd plist (0644 on disk).
pub fn plist(spec: &Spec<'_>) -> Vec<u8> {
    let mut args = vec![
        lossy(spec.exe.as_os_str()),
        "run".to_owned(),
        "--service".to_owned(),
        spec.manager.as_str().to_owned(),
    ];
    if let Some(d) = spec.data_dir {
        args.push("--data-dir".to_owned());
        args.push(lossy(d.as_os_str()));
    }
    let mut o = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
        "<plist version=\"1.0\">\n<dict>\n",
    ));
    let _ = writeln!(
        o,
        "\t<key>Label</key>\n\t<string>{}</string>",
        xml(crate::paths::LABEL)
    );
    o.push_str("\t<key>ProgramArguments</key>\n\t<array>\n");
    for a in &args {
        let _ = writeln!(o, "\t\t<string>{}</string>", xml(a));
    }
    o.push_str("\t</array>\n");
    if let Some(p) = spec.path_env {
        let _ = writeln!(
            o,
            "\t<key>EnvironmentVariables</key>\n\t<dict>\n\t\t<key>PATH</key>\n\t\t<string>{}</string>\n\t</dict>",
            xml(&lossy(p))
        );
    }
    o.push_str(concat!(
        "\t<key>RunAtLoad</key>\n\t<true/>\n",
        "\t<key>KeepAlive</key>\n\t<dict>\n\t\t<key>SuccessfulExit</key>\n\t\t<false/>\n\t</dict>\n",
        "\t<key>ThrottleInterval</key>\n\t<integer>60</integer>\n",
        "\t<key>ProcessType</key>\n\t<string>Background</string>\n",
        "</dict>\n</plist>\n",
    ));
    o.into_bytes()
}

/// Task Scheduler XML as UTF-8 text (goldens compare this).
pub fn task_xml_text(spec: &Spec<'_>) -> String {
    let user = xml(spec.user.unwrap_or_default());
    let rep = "      <Repetition>\n        <Interval>PT1M</Interval>\n      </Repetition>\n      <Enabled>true</Enabled>\n";
    let mut o = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n",
        "<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n",
        "  <RegistrationInfo>\n    <Description>Pernix daemon</Description>\n  </RegistrationInfo>\n",
        "  <Triggers>\n",
    ));
    let _ = write!(
        o,
        "    <RegistrationTrigger>\n{rep}    </RegistrationTrigger>\n    <LogonTrigger>\n{rep}      <UserId>{user}</UserId>\n    </LogonTrigger>\n  </Triggers>\n"
    );
    let _ = write!(
        o,
        "  <Principals>\n    <Principal id=\"Author\">\n      <UserId>{user}</UserId>\n      <LogonType>InteractiveToken</LogonType>\n      <RunLevel>LeastPrivilege</RunLevel>\n    </Principal>\n  </Principals>\n"
    );
    o.push_str(concat!(
        "  <Settings>\n",
        "    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n",
        "    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n",
        "    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n",
        "    <StartWhenAvailable>true</StartWhenAvailable>\n",
        "    <Enabled>true</Enabled>\n",
        "    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n",
        "  </Settings>\n",
    ));
    let _ = write!(
        o,
        "  <Actions Context=\"Author\">\n    <Exec>\n      <Command>{}</Command>\n      <Arguments>{}</Arguments>\n    </Exec>\n  </Actions>\n</Task>\n",
        xml(&lossy(spec.exe.as_os_str())),
        xml(&win_args(spec))
    );
    o
}

/// Task Scheduler XML as written to disk: UTF-16LE with BOM (0600).
pub fn task_xml(spec: &Spec<'_>) -> Vec<u8> {
    let text = task_xml_text(spec);
    let mut o = Vec::with_capacity(2 + text.len() * 2);
    o.extend_from_slice(&[0xFF, 0xFE]);
    for u in text.encode_utf16() {
        o.extend_from_slice(&u.to_le_bytes());
    }
    o
}

/// systemd quoting inside `"…"`: `\`, `"`, `%` (specifier) and `$` (variable).
fn unit_quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '%' => o.push_str("%%"),
            '$' => o.push_str("$$"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// systemd user unit (0644).
pub fn unit(spec: &Spec<'_>) -> Vec<u8> {
    let mut exec = format!(
        "{} run --service {}",
        unit_quote(&lossy(spec.exe.as_os_str())),
        spec.manager.as_str()
    );
    if let Some(d) = spec.data_dir {
        let _ = write!(exec, " --data-dir {}", unit_quote(&lossy(d.as_os_str())));
    }
    let mut o =
        format!("[Unit]\nDescription=Pernix daemon\n\n[Service]\nType=simple\nExecStart={exec}\n");
    if let Some(p) = spec.path_env {
        let _ = writeln!(
            o,
            "Environment={}",
            unit_quote(&format!("PATH={}", lossy(p)))
        );
    }
    o.push_str("Restart=on-failure\nRestartSec=60\n\n[Install]\nWantedBy=default.target\n");
    o.into_bytes()
}

/// HKCU `Run` value: `"<exe>" run --service run-key` [+ `--data-dir "<d>"`].
pub fn run_value(spec: &Spec<'_>) -> String {
    format!(
        "{} {}",
        win_quote(&lossy(spec.exe.as_os_str())),
        win_args(spec)
    )
}

/// Bytes of the definition file for `spec.manager`; `None` for the `Run` key (a registry value).
pub fn bytes(spec: &Spec<'_>) -> Option<Vec<u8>> {
    match spec.manager {
        Kind::Launchd => Some(plist(spec)),
        Kind::TaskScheduler => Some(task_xml(spec)),
        Kind::Systemd => Some(unit(spec)),
        Kind::RunKey => None,
    }
}

#[cfg(test)]
pub(crate) fn golden(name: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, actual).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        actual, want,
        "golden {name} differs (UPDATE_GOLDEN=1 rewrites)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{Os, definition, test_base};

    const PATH_ENV: &str = "/home/user/.orca/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin";

    fn def(os: Os, kind: Kind) -> Def {
        definition(&test_base(os), kind, None).unwrap()
    }

    #[test]
    fn golden_plist() {
        let d = def(Os::Macos, Kind::Launchd);
        let s = Spec::of(&d, Some(OsStr::new(PATH_ENV)), None);
        golden("launchd.plist", &String::from_utf8(plist(&s)).unwrap());
    }

    #[test]
    fn golden_task_xml() {
        let d = def(Os::Windows, Kind::TaskScheduler);
        let s = Spec::of(&d, None, Some(r"HOST\user"));
        golden("task.xml", &task_xml_text(&s));
        let disk = task_xml(&s);
        assert_eq!(&disk[..2], &[0xFF, 0xFE]);
        let units: Vec<u16> = disk[2..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(String::from_utf16(&units).unwrap(), task_xml_text(&s));
    }

    #[test]
    fn golden_unit() {
        let d = def(Os::Linux, Kind::Systemd);
        let path = "/home/user/.orca/bin:/usr/local/bin:/usr/bin:/bin";
        let s = Spec::of(&d, Some(OsStr::new(path)), None);
        golden("pernixd.service", &String::from_utf8(unit(&s)).unwrap());
    }

    #[test]
    fn golden_run_value() {
        let d = def(Os::Windows, Kind::RunKey);
        golden("run.txt", &(run_value(&Spec::of(&d, None, None)) + "\n"));
    }

    #[test]
    fn plist_without_path_has_no_env() {
        let d = def(Os::Macos, Kind::Launchd);
        let t = String::from_utf8(plist(&Spec::of(&d, None, None))).unwrap();
        assert!(!t.contains("EnvironmentVariables"));
        assert!(!t.contains("StandardOutPath") && !t.contains("StandardErrorPath"));
        let u =
            String::from_utf8(unit(&Spec::of(&def(Os::Linux, Kind::Systemd), None, None))).unwrap();
        assert!(!u.contains("Environment="));
    }

    #[test]
    fn escaping() {
        let exe = Path::new("/home/a & b/<x>/\"q\"/100%/$HOME/pernixd");
        let data = Path::new("/d d/50%");
        let s = Spec {
            exe,
            data_dir: Some(data),
            manager: Kind::Launchd,
            path_env: Some(OsStr::new("/a&b:/usr/bin")),
            user: None,
        };
        let p = String::from_utf8(plist(&s)).unwrap();
        assert!(p.contains(
            "<string>/home/a &amp; b/&lt;x&gt;/&quot;q&quot;/100%/$HOME/pernixd</string>"
        ));
        assert!(p.contains("<string>--data-dir</string>\n\t\t<string>/d d/50%</string>"));
        assert!(p.contains("<string>/a&amp;b:/usr/bin</string>"));
        let u = String::from_utf8(unit(&Spec {
            manager: Kind::Systemd,
            ..s
        }))
        .unwrap();
        assert!(u.contains(
            r#"ExecStart="/home/a & b/<x>/\"q\"/100%%/$$HOME/pernixd" run --service systemd --data-dir "/d d/50%%""#
        ));
        assert!(u.contains(r#"Environment="PATH=/a&b:/usr/bin""#));
        let w = Spec {
            exe: Path::new(r"C:\Users\a b\Pernix\bin\pernixd.exe"),
            data_dir: Some(Path::new(r"C:\data & co\")),
            manager: Kind::TaskScheduler,
            path_env: None,
            user: Some(r"HOST\a&b"),
        };
        let x = task_xml_text(&w);
        assert!(x.contains(r"<UserId>HOST\a&amp;b</UserId>"));
        assert!(x.contains(
            r#"<Arguments>run --service task-scheduler --data-dir &quot;C:\data &amp; co\\&quot;</Arguments>"#
        ));
        assert_eq!(
            run_value(&Spec {
                manager: Kind::RunKey,
                ..w
            }),
            r#""C:\Users\a b\Pernix\bin\pernixd.exe" run --service run-key --data-dir "C:\data & co\\""#
        );
    }

    #[test]
    fn no_secret_in_definitions() {
        // Everything a definition may hold comes from Spec; render every manager with a
        // non-default data dir and check no secret-shaped or agent-env text appears.
        let token = "a".repeat(64);
        for (os, kind) in [
            (Os::Macos, Kind::Launchd),
            (Os::Windows, Kind::TaskScheduler),
            (Os::Windows, Kind::RunKey),
            (Os::Linux, Kind::Systemd),
        ] {
            let b = test_base(os);
            let d = definition(&b, kind, Some(Path::new("/scratch/data"))).unwrap();
            let s = Spec::of(&d, Some(OsStr::new(PATH_ENV)), Some(r"HOST\user"));
            let text = match kind {
                Kind::TaskScheduler => task_xml_text(&s),
                Kind::RunKey => run_value(&s),
                _ => String::from_utf8(bytes(&s).unwrap()).unwrap(),
            };
            for bad in [
                token.as_str(),
                "X-Pernix-Token",
                "ORCA_",
                "CLAUDE_",
                "PERNIX_",
                "cli.token",
            ] {
                assert!(!text.contains(bad), "{kind:?} holds {bad}");
            }
            let hex_run = text
                .as_bytes()
                .split(|c| !c.is_ascii_hexdigit())
                .map(<[u8]>::len)
                .max()
                .unwrap_or(0);
            assert!(hex_run < 32, "{kind:?} holds a hex run of {hex_run}");
            assert!(!text.contains("--log-file"));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn plutil_lint() {
        let dir = std::env::temp_dir().join(format!("pernix-svc-plutil-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("io.github.pernix-labs.pernixd.plist");
        let d = def(Os::Macos, Kind::Launchd);
        std::fs::write(
            &file,
            plist(&Spec::of(&d, Some(OsStr::new(PATH_ENV)), None)),
        )
        .unwrap();
        let out = std::process::Command::new("/usr/bin/plutil")
            .arg("-lint")
            .arg(&file)
            .env_clear()
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
