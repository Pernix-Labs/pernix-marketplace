//! The daemon's Orca socket writes: `terminal.focus` (p110 RL4) and `terminal.close` (experts
//! D16). Outside the read-only `Method` table; the handle is validated `term_` + UUID before
//! anything is sent.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::Config;
use crate::client::{Client, valid_handle};
use crate::discovery::{self, Os};
use crate::error::ErrorKind;

pub const FOCUS: &str = "terminal.focus";
pub const CLOSE: &str = "terminal.close";
const PARAMS: &[u8] = br#"{"navigation":"host"}"#;

pub struct Focus {
    client: Client,
    timeout: Duration,
}

/// The user-data dir is resolved as `Reader::new` does it; unresolved, every call fails discovery.
pub(crate) fn client(cfg: &Config) -> Client {
    let var = |k: &str| {
        cfg.cli_env
            .0
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
    };
    let dir = discovery::user_data_dir(cfg.user_data_dir.as_deref(), Os::CURRENT, &var)
        .unwrap_or_else(|_| PathBuf::new());
    Client::new(dir)
}

impl Focus {
    pub fn new(cfg: &Config) -> Focus {
        Focus {
            client: client(cfg),
            timeout: cfg.timeouts.socket,
        }
    }

    /// Any `ok:true` reply is success; `ok:false` is `Remote`.
    pub fn focus(&mut self, handle: &str) -> Result<(), ErrorKind> {
        self.write(FOCUS, PARAMS, handle)
    }

    /// Closes an expert's terminal (D16) or a help terminal (ADR 0001); the caller checks that
    /// `handle` is recorded: a `started` line of this machine, or an entry of `terminals.json`.
    pub fn close(&mut self, handle: &str) -> Result<(), ErrorKind> {
        self.write(CLOSE, b"{}", handle)
    }

    fn write(&mut self, name: &'static str, params: &[u8], handle: &str) -> Result<(), ErrorKind> {
        if !valid_handle(handle) {
            return Err(ErrorKind::NotAllowed);
        }
        let extra = Some((&b"terminal"[..], handle.as_bytes()));
        self.client
            .write(name, params, extra, Instant::now() + self.timeout)
            .map(|_| ())
    }
}

#[cfg(all(test, any(unix, all(windows, feature = "fake"))))]
mod tests {
    use super::*;
    use crate::client::tests::{
        T, TOKEN, UUID_HANDLE, ok_line, ok_reply, reply, req_id, serve, write_disc,
    };
    use std::sync::{Arc, Mutex};

    fn focus(dir: &std::path::Path) -> Focus {
        Focus::new(&Config {
            user_data_dir: Some(dir.to_path_buf()),
            ..Config::default()
        })
    }

    #[test]
    fn focus_request_line() {
        let s = serve(vec![ok_reply("{}")]);
        let mut f = focus(&s.dir);
        assert_eq!(f.timeout, T);
        f.focus(UUID_HANDLE).unwrap();
        s.thread.join().unwrap();
        assert_eq!(
            *s.requests.lock().unwrap(),
            [format!(
                r#"{{"id":"p1","authToken":"{TOKEN}","method":"terminal.focus","params":{{"navigation":"host","terminal":"{UUID_HANDLE}"}}}}"#
            )]
        );
    }

    #[test]
    fn close_request_line() {
        let s = serve(vec![ok_reply("{}")]);
        focus(&s.dir).close(UUID_HANDLE).unwrap();
        s.thread.join().unwrap();
        assert_eq!(
            *s.requests.lock().unwrap(),
            [format!(
                r#"{{"id":"p1","authToken":"{TOKEN}","method":"terminal.close","params":{{"terminal":"{UUID_HANDLE}"}}}}"#
            )]
        );
    }

    #[test]
    fn focus_invalid_handle_sends_nothing() {
        let s = serve(vec![]);
        let mut f = focus(&s.dir);
        for bad in [
            "term_bad",
            "term_0a1b2c3d-0000-4000-8000-00000000abc\"",
            "0a1b2c3d-0000-4000-8000-00000000abcd",
        ] {
            assert_eq!(f.focus(bad), Err(ErrorKind::NotAllowed), "{bad}");
            assert_eq!(f.close(bad), Err(ErrorKind::NotAllowed), "{bad}");
        }
        s.thread.join().unwrap();
        assert!(s.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn focus_remote_error_maps() {
        let s = serve(vec![reply(|req| {
            format!(
                r#"{{"id":"{}","ok":false,"error":{{"code":"terminal_not_found","message":"gone {TOKEN}"}}}}"#,
                req_id(req)
            )
            .into_bytes()
            .into_iter()
            .chain(*b"\n")
            .collect()
        })]);
        let mut f = focus(&s.dir);
        assert_eq!(
            f.focus(UUID_HANDLE),
            Err(ErrorKind::Remote {
                code: "terminal_not_found".into(),
                message: "gone <redacted>".into()
            })
        );
        s.thread.join().unwrap();
        assert_eq!(s.requests.lock().unwrap().len(), 1, "no retry");
    }

    #[test]
    fn focus_retry_on_runtime_change() {
        let shared = Arc::new(Mutex::new(None::<(PathBuf, String)>));
        let sh = Arc::clone(&shared);
        let s = serve(vec![
            reply(move |req| {
                // Orca restarted between discovery and the call.
                let (d, ep) = sh.lock().unwrap().clone().unwrap();
                write_disc(&d, &ep, "rt2", TOKEN);
                ok_line(&req_id(req), "rt2", "{}")
            }),
            reply(|req| ok_line(&req_id(req), "rt2", "{}")),
        ]);
        *shared.lock().unwrap() = Some((s.dir.clone(), s.endpoint_json.clone()));
        let mut f = focus(&s.dir);
        f.focus(UUID_HANDLE).unwrap();
        s.thread.join().unwrap();
        let reqs = s.requests.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        assert_eq!(
            reqs[0].replace("\"p1\"", "\"p2\""),
            reqs[1],
            "same request resent"
        );
    }
}
