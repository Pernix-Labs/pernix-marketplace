//! `watch::run` against a stub daemon on a unix socket in a scratch dir: scripted `/healthz`,
//! SSE frames per arm, recorded acks (design "CLI loop", R5.6, R6.5, R8, R10).
//! Tests share the process-wide stop flag, so they run one at a time.
#![cfg(unix)] // Windows: the stub would need a named-pipe server; the loop is cross-clippy only there.
#![allow(
    unsafe_code,
    reason = "pthread_kill delivers SIGTERM to the watch thread"
)]

mod common;

use std::borrow::Cow;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use common::support::Scratch;
use pernix_cli::Env;
use pernix_cli::watch::{self, WatchOpts};
use pernix_model::wire::{ActorView, EventDetail, EventId, EventKind, EventView, Health, UiState};
use pernix_model::{Channel, ItemId, Millis, Op, Status};
use serde_json::Value;

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

const IT: &str = "it_3f9a01c2d4";

enum Act {
    Frame(String),
    Pause(u64),
    /// Last chunk, then the connection closes.
    Close,
}

#[derive(Default)]
struct Script {
    /// One entry per `GET /api/events`; none left = hold the stream open.
    arms: VecDeque<Vec<Act>>,
    /// Ack answers in order; none left = 204.
    acks: VecDeque<u16>,
    /// `/healthz` never answers.
    hang_healthz: bool,
}

struct Stub {
    _s: Scratch,
    data: PathBuf,
    home: PathBuf,
    /// `GET /healthz`, `GET /api/events?..`, `ACK <body>` in arrival order.
    log: Arc<Mutex<Vec<String>>>,
    script: Arc<Mutex<Script>>,
    protocol: u32,
    stop: Arc<AtomicBool>,
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Stub {
    fn new(protocol: u32, script: Script) -> Stub {
        let s = Scratch::new("watch-loop");
        let data = s.root.join("data");
        std::fs::create_dir_all(data.join("run")).unwrap();
        // Built at runtime: no token-shaped literal in the source.
        std::fs::write(data.join("cli.token"), "a1".repeat(32)).unwrap();
        Stub {
            home: s.root.join("home"),
            _s: s,
            data,
            log: Arc::default(),
            script: Arc::new(Mutex::new(script)),
            protocol,
            stop: Arc::default(),
        }
    }

    fn serve(&self) {
        let l = UnixListener::bind(self.data.join("run").join("pernixd.sock")).unwrap();
        l.set_nonblocking(true).unwrap();
        let (log, script, stop, protocol) = (
            Arc::clone(&self.log),
            Arc::clone(&self.script),
            Arc::clone(&self.stop),
            self.protocol,
        );
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match l.accept() {
                    Ok((c, _)) => {
                        c.set_nonblocking(false).unwrap();
                        let (log, script, stop) =
                            (Arc::clone(&log), Arc::clone(&script), Arc::clone(&stop));
                        std::thread::spawn(move || {
                            let _ = conn(c, protocol, &log, &script, &stop);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn acks(&self) -> Vec<Value> {
        self.log()
            .iter()
            .filter_map(|l| l.strip_prefix("ACK "))
            .map(|b| serde_json::from_str(b).unwrap())
            .collect()
    }

    fn env(&self) -> Env {
        Env {
            home: Some(self.home.clone().into()),
            ..Env::default()
        }
    }

    fn opts(&self) -> WatchOpts {
        WatchOpts {
            data_dir: Some(self.data.clone()),
            timeout: 5,
            items: vec![IT.into()],
            ..WatchOpts::default()
        }
    }
}

/// One keep-alive client connection.
fn conn(
    c: UnixStream,
    protocol: u32,
    log: &Mutex<Vec<String>>,
    script: &Mutex<Script>,
    stop: &AtomicBool,
) -> io::Result<()> {
    let mut w = c.try_clone()?;
    let mut r = BufReader::new(c);
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let target = line.split(' ').take(2).collect::<Vec<_>>().join(" ");
        let mut len = 0;
        loop {
            let mut h = String::new();
            r.read_line(&mut h)?;
            if h == "\r\n" || h.is_empty() {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
        }
        let mut body = vec![0u8; len];
        r.read_exact(&mut body)?;
        match target.as_str() {
            "GET /healthz" => {
                log.lock().unwrap().push(target);
                if script.lock().unwrap().hang_healthz {
                    while !stop.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    return Ok(());
                }
                let b = serde_json::to_vec(&Health {
                    app: "pernix",
                    version: "0.0.0",
                    protocol,
                    pid: 1,
                    boot: 7,
                    ui: UiState::Ok,
                })
                .unwrap();
                write!(
                    w,
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
                    b.len()
                )?;
                w.write_all(&b)?;
            }
            "POST /api/watch/acks" => {
                log.lock()
                    .unwrap()
                    .push(format!("ACK {}", String::from_utf8(body).unwrap()));
                let status = script.lock().unwrap().acks.pop_front().unwrap_or(204);
                if status == 204 {
                    w.write_all(b"HTTP/1.1 204 No Content\r\n\r\n")?;
                } else {
                    write!(w, "HTTP/1.1 {status} Err\r\ncontent-length: 0\r\n\r\n")?;
                }
            }
            t if t.starts_with("GET /api/events") => {
                log.lock().unwrap().push(target.clone());
                let acts = script.lock().unwrap().arms.pop_front().unwrap_or_default();
                w.write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
                      transfer-encoding: chunked\r\n\r\n",
                )?;
                for a in acts {
                    match a {
                        Act::Frame(f) => {
                            write!(w, "{:x}\r\n{f}\r\n", f.len())?;
                        }
                        Act::Pause(ms) => std::thread::sleep(Duration::from_millis(ms)),
                        Act::Close => {
                            w.write_all(b"0\r\n\r\n")?;
                            return Ok(());
                        }
                    }
                }
                while !stop.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                return Ok(());
            }
            _ => w.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n")?,
        }
    }
}

fn hello(sid: u64) -> Act {
    Act::Frame(format!(
        "event: hello\ndata: {{\"watch\":\"{sid:016x}\"}}\n\n"
    ))
}

fn ev(key: &str, summary: &str) -> Act {
    let op = Op::Created {
        status: Status::Planned,
        quote: None,
    };
    let v = EventView {
        id: EventId {
            item: ItemId::parse(IT).unwrap(),
            key,
            group: 0,
        },
        pos: 1,
        boot: 7,
        at: Millis(1),
        actor: ActorView::Human,
        channel: Channel::CliTerminal,
        kind: EventKind::Created,
        summary: summary.into(),
        detail: EventDetail::Op(Cow::Borrowed(&op)),
        thread: None,
    };
    let data = serde_json::to_string(&v).unwrap();
    Act::Frame(format!("id: 7-1\nevent: ev\ndata: {data}\n\n"))
}

fn replaced() -> Act {
    Act::Frame("event: state\ndata: \"replaced\"\n\n".into())
}

fn keepalive() -> Act {
    Act::Frame(":\n\n".into())
}

fn line(key: &str, summary: &str) -> String {
    format!("{IT} created {key}/0 by=human {summary}\n")
}

/// Records every `write` call; `fail` answers `BrokenPipe` (stdout closed).
#[derive(Clone, Default)]
struct Out {
    writes: Arc<Mutex<Vec<Vec<u8>>>>,
    fail: bool,
}

impl Write for Out {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.fail {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.writes.lock().unwrap().push(b.to_vec());
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Out {
    fn text(&self) -> String {
        String::from_utf8(self.writes.lock().unwrap().concat()).unwrap()
    }
}

struct Running {
    done: std::thread::JoinHandle<(u8, String)>,
    tid: usize,
}

fn start(env: Env, o: WatchOpts, out: &Out) -> Running {
    let mut out = out.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let done = std::thread::spawn(move || {
        tx.send(unsafe { libc::pthread_self() } as usize).unwrap();
        let mut err = Vec::new();
        let code = watch::run(&env, &o, &mut out, &mut err);
        (code, String::from_utf8(err).unwrap())
    });
    Running {
        done,
        tid: rx.recv().unwrap(),
    }
}

/// Joins within `secs`.
fn finish(r: Running, secs: u64) -> (u8, String) {
    let until = Instant::now() + Duration::from_secs(secs);
    while !r.done.is_finished() {
        assert!(Instant::now() < until, "watch did not exit");
        std::thread::sleep(Duration::from_millis(10));
    }
    r.done.join().unwrap()
}

fn wait_for(what: &str, f: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn idents(ack: &Value) -> Vec<String> {
    ack["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["key"].as_str().unwrap().to_owned())
        .collect()
}

/// R2-F14: an event kind, actor and detail variant this CLI does not know (a newer daemon) prints
/// generically and is acked like any other, so it does not replay on every arm.
#[test]
fn unknown_event_variants_print_generically_and_ack() {
    let _g = serial();
    let data = format!(
        r#"{{"id":{{"item":"{IT}","key":"k_new","group":0}},"pos":1,"boot":7,"at":1,"actor":{{"robot":{{"name":"r2"}}}},"channel":"future-channel","kind":"future-kind","summary":"news","detail":{{"future":{{"a":[1,{{"b":2}}]}}}},"thread":null}}"#
    );
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![
                hello(1),
                Act::Frame(format!("event: ev\ndata: {data}\n\n")),
                ev("k_a", "one"),
                Act::Pause(300),
                replaced(),
            ]]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 10);
    assert_eq!(code, 6, "{err}");
    assert!(err.is_empty(), "{err}");
    assert!(
        out.text().starts_with(&format!(
            "{IT} future-kind k_new/0 by=robot news\n{}",
            line("k_a", "one")
        )),
        "{}",
        out.text()
    );
    let acked: Vec<String> = stub.acks().iter().flat_map(idents).collect();
    assert_eq!(acked, ["k_new", "k_a"]);
}

#[test]
fn burst_coalesces_into_one_write_then_acks() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![
                hello(0xab),
                keepalive(),
                ev("k_a", "one"),
                ev("k_b", "two\ttab"),
                Act::Pause(300),
                replaced(),
            ]]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 10);
    assert_eq!(code, 6, "{err}");
    let writes = out.writes.lock().unwrap().clone();
    assert_eq!(writes.len(), 2, "{writes:?}");
    assert_eq!(
        String::from_utf8(writes[0].clone()).unwrap(),
        format!("{}{}", line("k_a", "one"), line("k_b", "two tab"))
    );
    assert_eq!(writes[1], b"pernix: replaced by another watch\n");
    let acks = stub.acks();
    assert_eq!(
        acks.len(),
        1,
        "the replaced line carries no identity: {acks:?}"
    );
    assert_eq!(acks[0]["watch"], "00000000000000ab");
    assert_eq!(idents(&acks[0]), ["k_a", "k_b"]);
    assert_eq!(acks[0]["caughtUp"], false);
    let log = stub.log();
    assert_eq!(log[0], "GET /healthz");
    assert_eq!(log[1], format!("GET /api/events?item={IT}"));
}

#[test]
fn lost_ack_is_resent_before_rearm_and_replay_is_deduped() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([
                vec![
                    hello(1),
                    ev("k_a", "a"),
                    ev("k_b", "b"),
                    Act::Pause(200),
                    Act::Close,
                ],
                vec![
                    hello(2),
                    ev("k_a", "a"),
                    ev("k_b", "b"),
                    ev("k_c", "c"),
                    Act::Pause(200),
                    replaced(),
                ],
            ]),
            acks: VecDeque::from([500]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 15);
    assert_eq!(code, 6, "{err}");
    assert_eq!(
        out.text(),
        format!(
            "{}{}pernix: daemon unavailable: stream closed\npernix: daemon ok\n{}\
             pernix: replaced by another watch\n",
            line("k_a", "a"),
            line("k_b", "b"),
            line("k_c", "c")
        )
    );
    let log = stub.log();
    let second_arm = log
        .iter()
        .rposition(|l| l.starts_with("GET /api/events"))
        .unwrap();
    let acks: Vec<(usize, Value)> = log
        .iter()
        .enumerate()
        .filter_map(|(i, l)| Some((i, serde_json::from_str(l.strip_prefix("ACK ")?).unwrap())))
        .collect();
    assert_eq!(acks.len(), 3, "{log:?}");
    // Failed, resent before the re-arm with the old stream id, then the replay acked again.
    assert_eq!(idents(&acks[0].1), ["k_a", "k_b"]);
    assert_eq!(idents(&acks[1].1), ["k_a", "k_b"]);
    assert_eq!(acks[1].1["watch"], "0000000000000001");
    assert!(acks[1].0 < second_arm, "{log:?}");
    assert_eq!(idents(&acks[2].1), ["k_a", "k_b", "k_c"]);
    assert_eq!(acks[2].1["watch"], "0000000000000002");
}

#[test]
fn outage_and_ok_lines_print_once() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![hello(1), ev("k_a", "a"), Act::Pause(200), replaced()]]),
            ..Script::default()
        },
    );
    let out = Out::default();
    let r = start(stub.env(), stub.opts(), &out);
    // Attempts at 0 s and 2 s fail (no socket); the next (6 s) finds the stub.
    std::thread::sleep(Duration::from_millis(3000));
    stub.serve();
    let (code, err) = finish(r, 15);
    assert_eq!(code, 6, "{err}");
    let text = out.text();
    assert_eq!(text.matches("daemon unavailable").count(), 1, "{text}");
    assert!(
        text.starts_with("pernix: daemon unavailable: entity not found\npernix: daemon ok\n"),
        "{text}"
    );
    assert!(text.ends_with(&format!(
        "{}pernix: replaced by another watch\n",
        line("k_a", "a")
    )));
}

#[test]
fn protocol_mismatch_exits_4() {
    let _g = serial();
    let stub = Stub::new(99, Script::default());
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 10);
    assert_eq!(code, 4, "{err}");
    assert_eq!(
        out.text(),
        format!(
            "pernix: protocol mismatch: daemon 99, cli {}\n",
            pernix_api::PROTOCOL
        )
    );
    assert_eq!(stub.log(), ["GET /healthz"]);
}

fn drain_opts(stub: &Stub) -> WatchOpts {
    WatchOpts {
        drain: 1,
        ..stub.opts()
    }
}

/// Doorbell R5.5: no daemon -> one `daemon unavailable` line, exit 3, no backoff.
#[test]
fn drain_unreachable_exits_3() {
    let _g = serial();
    let stub = Stub::new(pernix_api::PROTOCOL, Script::default());
    let out = Out::default();
    let t = Instant::now();
    let (code, err) = finish(start(stub.env(), drain_opts(&stub), &out), 5);
    assert_eq!(code, 3, "{err}");
    assert!(t.elapsed() < Duration::from_secs(2), "no backoff");
    assert_eq!(out.text(), "pernix: daemon unavailable: entity not found\n");
}

/// Doorbell R5.5: the stream closes before `caught-up` -> lines written and acked, one
/// `stream closed` line, exit 3, no reconnect.
#[test]
fn drain_eof_before_marker_exits_3() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![hello(1), ev("k_a", "a"), Act::Pause(200), Act::Close]]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), drain_opts(&stub), &out), 10);
    assert_eq!(code, 3, "{err}");
    assert_eq!(
        out.text(),
        format!(
            "{}pernix: daemon unavailable: stream closed\n",
            line("k_a", "a")
        )
    );
    let acks = stub.acks();
    assert_eq!(acks.len(), 1, "{acks:?}");
    assert_eq!(idents(&acks[0]), ["k_a"]);
    assert_eq!(acks[0]["caughtUp"], false);
    let arms = stub
        .log()
        .iter()
        .filter(|l| l.starts_with("GET /api/events"))
        .count();
    assert_eq!(arms, 1, "no reconnect");
    assert_eq!(stub.log()[1], format!("GET /api/events?item={IT}&drain=1"));
}

/// Doorbell addition (c): a new CLI against an old daemon (protocol 2) exits 4.
#[test]
fn drain_protocol_mismatch_exits_4() {
    let _g = serial();
    let stub = Stub::new(2, Script::default());
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), drain_opts(&stub), &out), 10);
    assert_eq!(code, 4, "{err}");
    assert_eq!(
        out.text(),
        format!(
            "pernix: protocol mismatch: daemon 2, cli {}\n",
            pernix_api::PROTOCOL
        )
    );
    assert_eq!(stub.log(), ["GET /healthz"]);
}

#[test]
fn sigterm_sends_pending_acks_and_exits_143() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![hello(5), ev("k_a", "a")]]),
            acks: VecDeque::from([500]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let r = start(stub.env(), stub.opts(), &out);
    wait_for("the failed ack", || stub.acks().len() == 1);
    std::thread::sleep(Duration::from_millis(100)); // back in the blocking read
    let rc = unsafe { libc::pthread_kill(r.tid as libc::pthread_t, libc::SIGTERM) };
    assert_eq!(rc, 0);
    let (code, err) = finish(r, 5);
    assert_eq!(code, 143, "{err}");
    let acks = stub.acks();
    assert_eq!(acks.len(), 2, "{acks:?}");
    assert_eq!(idents(&acks[1]), ["k_a"]);
    assert_eq!(
        out.text(),
        format!("{}pernix: stopped by SIGTERM\n", line("k_a", "a"))
    );
}

#[test]
fn sigterm_during_healthz_prints_only_stopped_by() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            hang_healthz: true,
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let r = start(stub.env(), stub.opts(), &out);
    wait_for("the healthz request", || !stub.log().is_empty());
    std::thread::sleep(Duration::from_millis(100)); // blocked on the answer
    let rc = unsafe { libc::pthread_kill(r.tid as libc::pthread_t, libc::SIGTERM) };
    assert_eq!(rc, 0);
    let (code, err) = finish(r, 10);
    assert_eq!(code, 143, "{err}");
    assert_eq!(out.text(), "pernix: stopped by SIGTERM\n");
}

#[test]
fn closed_stdout_exits_1_without_ack() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![hello(1), ev("k_a", "a")]]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out {
        fail: true,
        ..Out::default()
    };
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 10);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("stdout closed"), "{err}");
    assert!(stub.acks().is_empty());
}

fn fake_agy(dir: &Path, exit: u8) {
    common::fakes(dir, &["agy"]);
    std::fs::write(
        dir.join("agy.script"),
        format!("agentapi send-message\t{exit}\t\n"),
    )
    .unwrap();
}

fn calls(dir: &Path) -> Vec<Value> {
    common::calls(dir)
}

#[test]
fn agy_sends_each_line_then_acks() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![
                hello(1),
                ev("k_a", "a"),
                ev("k_b", "b"),
                Act::Pause(300),
                replaced(),
            ]]),
            ..Script::default()
        },
    );
    stub.serve();
    let fakes = stub.home.join("fakes");
    fake_agy(&fakes, 0);
    let env = Env {
        path: Some(fakes.clone().into()),
        antigravity_conversation_id: Some(OsString::from("conv-1")),
        ..stub.env()
    };
    let o = WatchOpts {
        agy: 1,
        ..stub.opts()
    };
    let out = Out::default();
    let (code, err) = finish(start(env, o, &out), 20);
    assert_eq!(code, 6, "{err}");
    let args: Vec<Value> = calls(&fakes).iter().map(|c| c["args"].clone()).collect();
    let want = |l: &str| serde_json::json!(["agentapi", "send-message", "conv-1", l]);
    assert_eq!(
        args,
        [
            want(line("k_a", "a").trim_end()),
            want(line("k_b", "b").trim_end()),
            want("pernix: replaced by another watch"),
        ]
    );
    assert_eq!(idents(&stub.acks()[0]), ["k_a", "k_b"]);
    // stdout still gets every line.
    assert!(out.text().contains(&line("k_b", "b")));
}

#[test]
fn failed_agy_send_retries_twice_then_acks() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![hello(1), ev("k_a", "a")]]),
            ..Script::default()
        },
    );
    stub.serve();
    let fakes = stub.home.join("fakes");
    fake_agy(&fakes, 1);
    let env = Env {
        path: Some(fakes.clone().into()),
        antigravity_conversation_id: Some(OsString::from("conv-1")),
        ..stub.env()
    };
    let o = WatchOpts {
        agy: 1,
        ..stub.opts()
    };
    let out = Out::default();
    let r = start(env, o, &out);
    wait_for("the ack", || stub.acks().len() == 1);
    assert_eq!(idents(&stub.acks()[0]), ["k_a"]);
    assert_eq!(calls(&fakes).len(), 3, "first try + 2 retries");
    assert_eq!(out.text(), line("k_a", "a"));
    let rc = unsafe { libc::pthread_kill(r.tid as libc::pthread_t, libc::SIGTERM) };
    assert_eq!(rc, 0);
    let (code, err) = finish(r, 15);
    assert_eq!(code, 143, "{err}");
    assert!(
        err.starts_with(&"pernix watch: agy send-message failed: exit 1\n".repeat(3)),
        "{err}"
    );
}

#[test]
fn bad_conversation_id_exits_2_before_connecting() {
    let _g = serial();
    let stub = Stub::new(pernix_api::PROTOCOL, Script::default());
    stub.serve();
    let env = Env {
        antigravity_conversation_id: Some(OsString::from("not ok!")),
        ..stub.env()
    };
    let o = WatchOpts {
        agy: 1,
        ..stub.opts()
    };
    let out = Out::default();
    let (code, err) = finish(start(env, o, &out), 5);
    assert_eq!(code, 2);
    assert!(err.starts_with("--agy:"), "{err}");
    assert!(out.text().is_empty());
    assert!(stub.log().is_empty());
}

/// F27 (R5.7 bound): at most 256 lines per write, each write acked before the next.
#[test]
fn replay_of_1000_events_writes_bursts_of_at_most_256_each_acked() {
    let _g = serial();
    let mut acts = vec![hello(1)];
    acts.extend((0..1000).map(|i| ev(&format!("k_{i:04}"), "r")));
    acts.extend([Act::Pause(300), replaced()]);
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([acts]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 20);
    assert_eq!(code, 6, "{err}");
    let writes = out.writes.lock().unwrap().clone();
    let sizes: Vec<usize> = writes[..writes.len() - 1]
        .iter()
        .map(|w| w.iter().filter(|&&b| b == b'\n').count())
        .collect();
    assert!(sizes.iter().all(|&n| n <= 256), "{sizes:?}");
    assert_eq!(sizes.iter().sum::<usize>(), 1000);
    let acked: Vec<usize> = stub.acks().iter().map(|a| idents(a).len()).collect();
    assert_eq!(acked, sizes, "one ack per written burst, same identities");
}

/// F4: a 400 or 413 batch is logged once and dropped, never resent.
#[test]
fn refused_ack_batch_is_dropped_not_resent() {
    let _g = serial();
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([vec![
                hello(1),
                ev("k_a", "a"),
                Act::Pause(300),
                ev("k_b", "b"),
                Act::Pause(300),
                ev("k_c", "c"),
                Act::Pause(300),
                replaced(),
            ]]),
            acks: VecDeque::from([400, 413]),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 10);
    assert_eq!(code, 6, "{err}");
    let acks: Vec<Vec<String>> = stub.acks().iter().map(idents).collect();
    assert_eq!(acks, [["k_a"], ["k_b"], ["k_c"]]);
    assert_eq!(err.lines().count(), 2, "{err}");
    assert!(
        err.contains("HTTP 400") && err.contains("HTTP 413"),
        "{err}"
    );
}

/// F4: pending acks past the 1 MiB request cap go out in several requests, each under it.
#[test]
fn pending_acks_over_one_mib_split_into_batches() {
    let _g = serial();
    const N: usize = 18_000;
    const FAILS: usize = 60; // 60 bursts of 256 kept pending: about 1.1 MiB of identities
    let key = |i: usize| format!("k{i:030}");
    let mut acts = vec![hello(1)];
    acts.extend((0..N).map(|i| ev(&key(i), "s")));
    acts.extend([Act::Pause(500), replaced()]);
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([acts]),
            acks: std::iter::repeat_n(500, FAILS).collect(),
            ..Script::default()
        },
    );
    stub.serve();
    let out = Out::default();
    let (code, err) = finish(start(stub.env(), stub.opts(), &out), 60);
    assert_eq!(code, 6, "{err}");
    let bodies: Vec<usize> = stub
        .log()
        .iter()
        .filter_map(|l| l.strip_prefix("ACK "))
        .map(str::len)
        .collect();
    assert!(bodies.iter().all(|&n| n <= 1 << 20), "{bodies:?}");
    assert!(bodies.iter().any(|&n| n > 1 << 19), "{bodies:?}");
    let mut done: Vec<String> = stub.acks()[FAILS..].iter().flat_map(idents).collect();
    done.sort();
    done.dedup();
    assert_eq!(done, (0..N).map(key).collect::<Vec<_>>());
}

/// F9: a stop signal during an `--agy` flush stops sending, acks what was sent, exits 143.
#[test]
fn sigterm_during_agy_flush_exits_143_within_3_s() {
    let _g = serial();
    let mut acts = vec![hello(1)];
    acts.extend((0..5).map(|i| ev(&format!("k_{i}"), "a")));
    let stub = Stub::new(
        pernix_api::PROTOCOL,
        Script {
            arms: VecDeque::from([acts]),
            ..Script::default()
        },
    );
    stub.serve();
    let fakes = stub.home.join("fakes");
    common::fakes(&fakes, &["agy"]);
    std::fs::write(
        fakes.join("agy.script"),
        "agentapi send-message\t0\t\t1000\n",
    )
    .unwrap();
    let env = Env {
        path: Some(fakes.clone().into()),
        antigravity_conversation_id: Some(OsString::from("conv-1")),
        ..stub.env()
    };
    let o = WatchOpts {
        agy: 1,
        ..stub.opts()
    };
    let out = Out::default();
    let r = start(env, o, &out);
    wait_for("the first agy call", || !calls(&fakes).is_empty());
    let t = Instant::now();
    let rc = unsafe { libc::pthread_kill(r.tid as libc::pthread_t, libc::SIGTERM) };
    assert_eq!(rc, 0);
    let (code, err) = finish(r, 5);
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert_eq!(code, 143, "{err}");
    let sent = calls(&fakes).len();
    assert!(sent < 5);
    // R2-F2: only the lines whose send finished are acked; the rest replay (R5.3).
    let acked: Vec<String> = stub.acks().iter().flat_map(idents).collect();
    assert_eq!(
        acked,
        (0..sent).map(|i| format!("k_{i}")).collect::<Vec<_>>()
    );
    assert!(out.text().ends_with("pernix: stopped by SIGTERM\n"));
}
