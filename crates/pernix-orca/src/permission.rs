//! The human's permission choice for an agent, from Orca's agent-launch settings. Read once per
//! call, never polled. Only the permission fields are decoded: the rest can hold secrets.

use crate::Config;
use crate::client::Param;
use crate::focus::client;
use crate::json::{Scanner, Token};
use crate::method::Method;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// The agent's own settings decide: no flag.
    Own,
    Ask,
    AcceptEdits,
    Auto,
    FullAccess,
}

/// The choice for Orca agent id `agent`: its override, else the default for all agents. `None`:
/// Orca is not reachable, does not know the method, or answers without a choice known here.
pub fn agent_permission(cfg: &Config, agent: &str) -> Option<Permission> {
    let mut client = client(cfg);
    let reply = client
        .call(Method::AgentLaunch, Param::None, cfg.timeouts.socket)
        .ok()?;
    let choices = field(field(reply.result, b"settings")?, b"agentPermission")?;
    // An override of an unknown value is not replaced by the default, which can allow more.
    let choice = field(choices, b"overrides")
        .and_then(|o| field(o, agent.as_bytes()))
        .or_else(|| field(choices, b"default"))?;
    Some(match choice {
        b"\"own\"" => Permission::Own,
        b"\"ask\"" => Permission::Ask,
        b"\"accept-edits\"" => Permission::AcceptEdits,
        b"\"auto\"" => Permission::Auto,
        b"\"full-access\"" => Permission::FullAccess,
        _ => return None,
    })
}

/// Raw value of `key` in the JSON object `obj`; every other value is skipped unread.
fn field<'a>(obj: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut sc = Scanner::new(obj).ok()?;
    if sc.next_token().ok()? != Some(Token::ObjStart) {
        return None;
    }
    while let Some(k) = sc.next_key().ok()? {
        let v = sc.skip_value().ok()?;
        if k.bytes(obj) == key {
            return Some(v.bytes(obj));
        }
    }
    None
}

#[cfg(test)]
#[cfg(any(unix, all(windows, feature = "fake")))]
mod tests {
    use super::*;
    use crate::client::tests::{TOKEN, ok_reply, reply, req_id, serve};

    #[test]
    fn override_then_default_and_unknown_is_none() {
        const FULL: &str = r#"{"settings":{"agentDefaultArgs":{"claude":"--x y"},"agentPermission":{"default":"full-access","overrides":{"claude":"ask","opencode":"plan"},"userArgs":{"claude":"--x y"}}}}"#;
        let refused = reply(|req| {
            format!(
                "{{\"id\":\"{}\",\"ok\":false,\"error\":{{\"code\":\"method_not_found\",\"message\":\"\"}}}}\n",
                req_id(req)
            )
            .into_bytes()
        });
        let s = serve(vec![
            ok_reply(FULL),
            ok_reply(FULL),
            ok_reply(FULL),
            // An Orca from before the permission setting leaves `agentPermission` out.
            ok_reply(r#"{"settings":{"permissionMode":"mixed"}}"#),
            refused,
        ]);
        let cfg = Config {
            user_data_dir: Some(s.dir.clone()),
            ..Config::default()
        };
        assert_eq!(agent_permission(&cfg, "claude"), Some(Permission::Ask));
        assert_eq!(
            agent_permission(&cfg, "antigravity"),
            Some(Permission::FullAccess)
        );
        assert_eq!(agent_permission(&cfg, "opencode"), None, "unknown choice");
        assert_eq!(agent_permission(&cfg, "claude"), None, "no such field");
        assert_eq!(agent_permission(&cfg, "claude"), None, "no such method");
        s.thread.join().unwrap();
        assert_eq!(
            s.requests.lock().unwrap()[0],
            format!(
                r#"{{"id":"p1","authToken":"{TOKEN}","method":"settings.getAgentLaunch","params":null}}"#
            )
        );
        // Orca closed.
        std::fs::remove_file(s.dir.join(crate::discovery::FILE)).unwrap();
        assert_eq!(agent_permission(&cfg, "claude"), None);
    }
}
