//! The fake runtime answers raw transport calls; the fake CLI prints, logs and fails on cue.

mod support;

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use pernix_orca::Method;
use pernix_orca::discovery::{self, Discovery, Endpoint};
use pernix_orca::fake::{FakeRuntime, Script};
use serde_json::{Value, json};

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

fn open(endpoint: &Endpoint) -> io::Result<Box<dyn Stream>> {
    match endpoint {
        #[cfg(unix)]
        Endpoint::Unix(path) => Ok(Box::new(std::os::unix::net::UnixStream::connect(path)?)),
        #[cfg(windows)]
        Endpoint::Pipe(name) => {
            let name = String::from_utf16_lossy(name.strip_suffix(&[0]).unwrap_or(name));
            let pipe = fs::OpenOptions::new().read(true).write(true).open(name)?;
            Ok(Box::new(pipe))
        }
        #[allow(unreachable_patterns)] // the other platform's endpoint
        _ => Err(io::ErrorKind::Unsupported.into()),
    }
}

fn discover(fake: &FakeRuntime) -> Discovery {
    discovery::read(fake.user_data_dir()).expect("fake discovery file")
}

fn request(d: &Discovery, method: &str, params: &str) -> Vec<u8> {
    let token = String::from_utf8_lossy(d.token.expose());
    format!(
        "{{\"id\":\"p1\",\"authToken\":\"{token}\",\"method\":\"{method}\",\"params\":{params}}}\n"
    )
    .into_bytes()
}

/// One raw call: every byte the fake wrote before closing.
fn raw(d: &Discovery, line: &[u8]) -> io::Result<Vec<u8>> {
    let mut stream = open(&d.endpoint)?;
    stream.write_all(line)?;
    let mut out = Vec::new();
    // A pipe read ends in a broken-pipe error after the server disconnects; the bytes stay.
    let _ = stream.read_to_end(&mut out);
    Ok(out)
}

fn call(fake: &FakeRuntime, method: &str, params: &str) -> Vec<u8> {
    let d = discover(fake);
    raw(&d, &request(&d, method, params)).expect("connect to fake")
}

/// The single response line as JSON.
fn envelope(out: &[u8]) -> Value {
    assert_eq!(out.last(), Some(&b'\n'), "{}", String::from_utf8_lossy(out));
    assert_eq!(out.iter().filter(|&&b| b == b'\n').count(), 1);
    serde_json::from_slice(out).expect("json envelope")
}

fn fixtures(dir: &Path) {
    fs::write(
        dir.join("terminal.list.json"),
        "{\n  \"terminals\": [\n    {\"handle\": \"term_a\"}\n  ]\n}\n",
    )
    .unwrap();
    fs::write(dir.join("other.json"), r#"{"terminals":[]}"#).unwrap();
    fs::write(
        dir.join("status.get.json"),
        r#"{"runtimeId":"rt-rec","appVersion":"1.4.259","runtimeProtocolVersion":3}"#,
    )
    .unwrap();
    fs::write(
        dir.join("terminal.show.json"),
        r#"{"term_a":{"terminal":{"handle":"term_a","agentWait":null}}}"#,
    )
    .unwrap();
}

fn started(tag: &str) -> (support::Scratch, FakeRuntime) {
    let s = support::Scratch::new(tag);
    fixtures(s.path());
    let fake = FakeRuntime::start(s.path());
    (s, fake)
}

#[test]
fn default_fixture_in_envelope_and_calls_logged() {
    let (_s, fake) = started("fake-default");
    let d = discover(&fake);
    let got = envelope(&call(
        &fake,
        "terminal.list",
        r#"{"includeVisualLayouts":false}"#,
    ));
    assert_eq!(
        got,
        json!({"id": "p1", "ok": true, "result": {"terminals": [{"handle": "term_a"}]},
               "_meta": {"runtimeId": &*d.runtime_id}})
    );
    assert_eq!(
        fake.calls(),
        vec![(
            "terminal.list".into(),
            br#"{"includeVisualLayouts":false}"#.as_slice().into()
        )]
    );
    let missing = envelope(&call(&fake, "repo.list", "{}"));
    assert_eq!(missing["error"]["code"], "fake_fixture_missing");
}

#[test]
fn each_script_variant_then_default() {
    let (_s, fake) = started("fake-scripts");
    let m = Method::TerminalList;
    for script in [
        Script::Fixture("other.json".into()),
        Script::Bytes(b"{\"raw\":1}".to_vec()),
        Script::Error {
            code: "boom".into(),
            message: "scripted".into(),
        },
        Script::Keepalives(2),
        Script::WrongId,
        Script::NotJson,
        Script::CloseMid,
        Script::Delay(150),
    ] {
        fake.script(m, script);
    }
    let call = || call(&fake, "terminal.list", "{}");
    assert_eq!(envelope(&call())["result"], json!({"terminals": []}));
    assert_eq!(call(), b"{\"raw\":1}\n");
    let err = envelope(&call());
    assert_eq!(
        (err["ok"].clone(), err["error"]["code"].clone()),
        (json!(false), json!("boom"))
    );

    let out = call();
    let lines: Vec<&[u8]> = out.split(|&b| b == b'\n').collect();
    assert_eq!(lines.len(), 4, "2 keepalives, reply, empty tail");
    assert_eq!(lines[0], br#"{"_keepalive":true}"#);
    assert_eq!(lines[1], br#"{"_keepalive":true}"#);
    let reply: Value = serde_json::from_slice(lines[2]).unwrap();
    assert_eq!(reply["result"]["terminals"][0]["handle"], "term_a");

    let wrong = envelope(&call());
    assert_eq!(
        (wrong["id"].clone(), wrong["ok"].clone()),
        (json!("wrong-id"), json!(true))
    );
    assert!(serde_json::from_slice::<Value>(&call()).is_err(), "NotJson");
    let mid = call();
    assert!(!mid.is_empty() && !mid.contains(&b'\n'), "CloseMid");
    assert!(serde_json::from_slice::<Value>(&mid).is_err());

    let start = Instant::now();
    assert_eq!(envelope(&call())["ok"], true);
    assert!(start.elapsed() >= Duration::from_millis(150), "Delay");

    assert_eq!(
        envelope(&call())["result"]["terminals"][0]["handle"],
        "term_a"
    );
    assert_eq!(fake.calls().len(), 9);
}

#[test]
fn terminal_show_by_handle() {
    let (_s, fake) = started("fake-show");
    let hit = envelope(&call(&fake, "terminal.show", r#"{"terminal":"term_a"}"#));
    assert_eq!(
        hit["result"],
        json!({"terminal": {"handle": "term_a", "agentWait": null}})
    );
    let miss = envelope(&call(&fake, "terminal.show", r#"{"terminal":"term_b"}"#));
    assert_eq!(miss["error"]["code"], "terminal_handle_stale");
}

#[test]
fn terminal_focus_listed_handle_only() {
    let (_s, fake) = started("fake-focus");
    let focus = |h: &str| {
        envelope(&call(
            &fake,
            pernix_orca::FOCUS,
            &format!(r#"{{"navigation":"host","terminal":"{h}"}}"#),
        ))
    };
    assert_eq!(focus("term_a")["result"], json!({}));
    assert_eq!(focus("term_b")["error"]["code"], "terminal_not_found");
    fake.focus_error("boom");
    assert_eq!(focus("term_a")["error"]["code"], "boom");
    assert_eq!(focus("term_a")["ok"], true, "one-shot");
    assert_eq!(fake.calls().len(), 4);
    assert_eq!(
        fake.calls()[0],
        (
            "terminal.focus".into(),
            br#"{"navigation":"host","terminal":"term_a"}"#.as_slice().into()
        )
    );
}

#[test]
fn globals() {
    let (_s, fake) = started("fake-globals");
    let d = discover(&fake);

    let status = envelope(&call(&fake, "status.get", "{}"));
    assert_eq!(status["result"]["runtimeId"], &*d.runtime_id);
    assert_eq!(status["result"]["appVersion"], "1.4.259");
    fake.set_app_version("1.4.300");
    fake.set_runtime_id("rt-new");
    let status = envelope(&call(&fake, "status.get", "{}"));
    assert_eq!(status["result"]["appVersion"], "1.4.300");
    assert_eq!(status["result"]["runtimeId"], "rt-new");
    assert_eq!(status["result"]["runtimeProtocolVersion"], 3);
    assert_eq!(status["_meta"]["runtimeId"], "rt-new");

    let code = |out: &[u8]| envelope(out)["error"]["code"].clone();
    fake.reject_token(true);
    assert_eq!(code(&call(&fake, "status.get", "{}")), "unauthorized");
    fake.reject_token(false);
    let bad = br#"{"id":"p1","authToken":"nope","method":"status.get","params":{}}"#;
    assert_eq!(
        code(&raw(&d, &[bad.as_slice(), b"\n"].concat()).unwrap()),
        "unauthorized"
    );
    assert_eq!(
        code(&call(&fake, "orchestration.check", "{}")),
        "method_not_found"
    );

    assert_eq!(&*discover(&fake).runtime_id, &*d.runtime_id, "file kept");
    fake.rewrite_discovery();
    let fresh = discover(&fake);
    assert_eq!(&*fresh.runtime_id, "rt-new");
    assert_ne!(fresh.token, d.token);
    assert_eq!(
        code(&raw(&d, &request(&d, "status.get", "{}")).unwrap()),
        "unauthorized"
    );
    assert_eq!(envelope(&call(&fake, "status.get", "{}"))["ok"], true);

    fake.stop();
    assert!(raw(&fresh, &request(&fresh, "status.get", "{}")).is_err());
    fake.resume();
    assert_eq!(envelope(&call(&fake, "status.get", "{}"))["ok"], true);
}

#[test]
fn drop_removes_user_data_dir() {
    let (_s, fake) = started("fake-drop");
    let dir = fake.user_data_dir().to_path_buf();
    fake.script(Method::StatusGet, Script::Delay(100));
    let d = discover(&fake);
    let line = request(&d, "status.get", "{}");
    let client = std::thread::spawn(move || raw(&d, &line));
    std::thread::sleep(Duration::from_millis(30));
    drop(fake);
    assert!(!dir.exists());
    let _ = client.join();
}

fn run(exe: &Path, args: &[&str]) -> Output {
    Command::new(exe)
        .args(args)
        .env_clear()
        .env("PERNIX_B", "1")
        .env("PERNIX_A", "1")
        .output()
        .expect("run fake orca")
}

#[test]
fn fake_cli_prints_logs_and_exits() {
    let s = support::Scratch::new("fake-cli");
    let fixture = s.path().join("terminal-list.json");
    fs::write(&fixture, r#"{"ok":true,"result":{"terminals":[]}}"#).unwrap();
    let rule = format!("terminal list --json\t{}\t0", fixture.display());
    let status = format!("status --json\t{}\t3", fixture.display());
    let exe = support::fake_cli(s.path(), &[&rule, &status]);

    let out = run(&exe, &["terminal", "list", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, fs::read(&fixture).unwrap());
    assert_eq!(run(&exe, &["status", "--json"]).status.code(), Some(3));
    assert_eq!(
        run(&exe, &["orchestration", "check"]).status.code(),
        Some(2)
    );

    let log = fs::read_to_string(exe.with_file_name("fake-orca.log")).unwrap();
    let cwd = std::env::current_dir().unwrap();
    let cwd = cwd.display();
    assert_eq!(
        log,
        format!(
            "terminal list --json\tPERNIX_A PERNIX_B\tcwd={cwd}\n\
             status --json\tPERNIX_A PERNIX_B\tcwd={cwd}\n\
             orchestration check\tPERNIX_A PERNIX_B\tcwd={cwd}\n"
        )
    );
}

#[test]
fn fake_cli_rejects_full_when_told() {
    let s = support::Scratch::new("fake-cli-full");
    let fixture = s.path().join("w.json");
    fs::write(&fixture, "{}").unwrap();
    let full = format!("worker list --json --full\t{}\t0", fixture.display());
    let concise = format!("worker list --json\t{}\t0", fixture.display());
    let exe = support::fake_cli(s.path(), &["reject-full", &full, &concise]);

    let out = run(&exe, &["worker", "list", "--json", "--full"]);
    assert_eq!(out.status.code(), Some(1));
    let env: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["error"]["code"], "invalid_argument");
    assert!(env["error"]["message"].as_str().unwrap().contains("--full"));
    let out = run(&exe, &["worker", "list", "--json"]);
    assert_eq!((out.status.code(), out.stdout), (Some(0), b"{}".to_vec()));
}

#[test]
fn fake_cli_sleeps() {
    let s = support::Scratch::new("fake-cli-sleep");
    let fixture = s.path().join("s.json");
    fs::write(&fixture, "{}").unwrap();
    let rule = format!("status --json\t{}\t0", fixture.display());
    let exe = support::fake_cli(s.path(), &["sleep-ms 200", &rule]);
    let start = Instant::now();
    assert_eq!(run(&exe, &["status", "--json"]).status.code(), Some(0));
    assert!(start.elapsed() >= Duration::from_millis(200));
}
