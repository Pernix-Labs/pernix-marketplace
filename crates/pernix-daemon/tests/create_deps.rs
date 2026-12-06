//! Create with deps and skips over HTTP (R13): one history group `created`, `dependency-added`
//! per dep in input order, `skips` with the reason; a refused dep or skip set creates nothing;
//! replay returns the same item; item files use only keys the two-step path writes (R13.6).

mod support;

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};
use support::Daemon;
use support::world::*;

/// History op names (`Op` is externally tagged).
fn ops(view: &Value) -> Vec<String> {
    view["history"]
        .as_array()
        .expect("history")
        .iter()
        .map(|e| match &e["op"] {
            Value::String(s) => s.clone(),
            Value::Object(m) => m.keys().next().expect("op tag").clone(),
            v => panic!("op {v}"),
        })
        .collect()
}

fn gated(deps: Value, skips: Value, reason: Value) -> Value {
    let mut b = new_item("task", "Gated");
    b["deps"] = deps;
    b["skips"] = skips;
    b["skipsReason"] = reason;
    b
}

/// Every JSON key path in `v`, prefixed by `at`.
fn json_keys(at: &str, v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = format!("{at}.{k}");
                out.insert(p.clone());
                json_keys(&p, x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| json_keys(at, x, out)),
        _ => {}
    }
}

/// File names, `item.md` top-level frontmatter keys and JSON key paths of an item dir.
fn file_keys(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for e in std::fs::read_dir(dir).expect("item dir") {
        let p = e.expect("entry").path();
        let name = p.file_name().expect("name").to_string_lossy().into_owned();
        out.insert(name.clone());
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        if name == "item.md" {
            let front = text.split("\n---").next().unwrap_or_default();
            for line in front.lines().filter(|l| !l.starts_with([' ', '-'])) {
                if let Some((k, _)) = line.split_once(':') {
                    out.insert(format!("item.md:{k}"));
                }
            }
        } else {
            for line in text.lines() {
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    json_keys(&name, &v, &mut out);
                }
            }
        }
    }
    out
}

#[tokio::test(flavor = "current_thread")]
async fn create_with_deps_and_skips_is_one_group_or_nothing() {
    let mut d = Daemon::new("create-deps");
    let main = one_repo(&d, "alice", &[]);
    let session = seed_session(&d);
    d.start();
    let h = human(&d, &session);
    let y = create(&h, "cy", "task", "Target y").await;
    let z = create(&h, "cz", "task", "Target z").await;

    // Refused dep or skip set: nothing created, board unchanged (R13.2).
    let board = ok(&h.get("/api/board").await)["entries"].clone();
    for (key, body, status) in [
        (
            "r1",
            gated(
                json!([{"target": "it_ffffffffff", "until": "start"}]),
                json!(null),
                json!(null),
            ),
            404,
        ),
        (
            "r2",
            gated(
                json!([{"target": y, "until": "start"}]),
                json!(["code-review"]),
                json!(null),
            ),
            422,
        ),
    ] {
        let r = idem(&h, key).post_json("/api/items", &body).await;
        err(&r, status);
        assert_eq!(ok(&h.get("/api/board").await)["entries"], board, "{key}");
    }

    // One group: created, dependency-added per dep in input order, skips with reason (R13.1).
    let body = gated(
        json!([{"target": z, "until": "merge"}, {"target": y, "until": "start"}]),
        json!(["code-review", "pr"]),
        json!("small fix"),
    );
    let a = ok(&idem(&h, "c1").post_json("/api/items", &body).await);
    let id = a["item"].as_str().expect("item id").to_owned();
    let v = item(&h, &id).await;
    assert_eq!(
        ops(&v),
        [
            "created",
            "qa-declared",
            "dependency-added",
            "dependency-added",
            "skips"
        ],
        "{v}"
    );
    let targets: Vec<&Value> = v["deps"]
        .as_array()
        .expect("deps")
        .iter()
        .map(|d| &d["target"])
        .collect();
    assert_eq!(targets, [&json!(z), &json!(y)]);
    assert_eq!(v["skips"], json!(["code-review", "pr"]));
    let last = &v["history"][4]["op"]["skips"];
    assert_eq!(
        (&last["from"], &last["to"], &last["reason"]),
        (
            &json!([]),
            &json!(["code-review", "pr"]),
            &json!("small fix")
        ),
        "{v}"
    );

    // Replay with the same key: same item, nothing new (R13.4); a changed dep set conflicts.
    let again = ok(&idem(&h, "c1").post_json("/api/items", &body).await);
    assert_eq!(
        (again["item"].as_str(), &again["replayed"]),
        (Some(id.as_str()), &json!(true))
    );
    assert_eq!(item(&h, &id).await["history"], v["history"]);
    let other = gated(
        json!([{"target": z, "until": "merge"}]),
        json!(["code-review", "pr"]),
        json!("small fix"),
    );
    let e = err(&idem(&h, "c1").post_json("/api/items", &other).await, 409);
    assert_eq!(e["detail"]["rule"], "idempotency-conflict", "{e}");

    // Same item built in two steps writes the same files and keys (R13.6).
    let two = create(&h, "t1", "task", "Gated").await;
    for (k, c) in [
        (
            "t2",
            json!({"kind": "add-dependency", "target": z, "until": "merge"}),
        ),
        (
            "t3",
            json!({"kind": "add-dependency", "target": y, "until": "start"}),
        ),
        (
            "t4",
            json!({"kind": "set-skips", "skips": ["code-review", "pr"], "reason": "small fix"}),
        ),
    ] {
        ok(&cmd(&h, &two, k, &c).await);
    }
    let dir = |id: &str| find_dir(&main, id).expect("item dir");
    let keys = file_keys(&dir(&id));
    assert!(keys.contains("item.md:blockedBy"), "{keys:?}");
    assert_eq!(keys, file_keys(&dir(&two)));
    d.stop();
}
