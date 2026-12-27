//! custom-models D5, D6 (R8.1, R8.2): an own-model name the repo writes is its token in every
//! place of the storage table, the repo dictionary holds the name once, and a reopen gives it back.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::Path;

use pernix_model::models;
use pernix_model::text::{
    ModelName, parse_agent_name, parse_handle, parse_machine_name, parse_project_key,
};
use pernix_model::{
    Actor, ActorRef, AgentModelChange, AgentRole, Channel, ConsultId, ConsultLine, Effort,
    ExpertAssignLine, ExpertDef, ExpertName, ExpertRef, Item, ItemPart, ItemType, Millis, Op,
    ProjectEvent, ProjectEventId, ProjectOp, RoleAgent, RoleAgentChange, Status,
};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts};
use support::testutil::Scratch;

const NAME: &str = "openai/gpt-6-luna";
const LOGIN: &str = "alice";

struct NoPush;
impl PushPolicy for NoPush {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        false
    }
}

fn open(s: &Scratch, main: &Path) -> Repo {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
        login: Some(LOGIN),
        own_logins: &[],
        policy: &NoPush,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    Repo::open(&o, Millis(0)).unwrap().0
}

fn pe(n: u8) -> ProjectEventId {
    ProjectEventId::from_raw([0, 0, 0, 0xa0, n])
}

/// Every file under `dir`: path relative to `dir` with `/` separators, and its bytes.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The old model shape `[a-z0-9.-]{1,32}`.
fn old_shape(s: &[u8]) -> bool {
    (1..=32).contains(&s.len())
        && s.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.'))
}

/// One item and one line per place of the storage table, each naming `model`.
fn write_every_place(repo: &mut Repo, model: ModelName) -> Item {
    let agent = parse_agent_name("claude").unwrap();
    let role = RoleAgent {
        agent,
        model: Some(model),
        effort: Some(Effort::Medium),
    };
    let mut item = rules::fixture(ItemType::Spec, Status::InProgress);
    // item.md `model:`, actors.jsonl (the actor's model)
    item.model = Some(model);
    item.actors[0].model = Some(model);
    // history: `agent-model`, `start-requested`, `role-agent`
    let at = Millis(20);
    let ops = [
        Op::AgentModel(Box::new(AgentModelChange {
            from: (None, None),
            to: (Some(agent), Some(model)),
        })),
        Op::StartRequested {
            agent,
            model,
            restart: false,
        },
        Op::RoleAgent(Box::new(RoleAgentChange {
            role: AgentRole::Product,
            from: None,
            to: Some(role),
            quote: None,
            once: false,
        })),
    ];
    for (n, op) in ops.into_iter().enumerate() {
        let key = rules::key(&format!("hist-{n}"));
        item.history
            .append(at, ActorRef::Human, Channel::Ui, key, 0, op);
    }
    // state.json `dag`: DAG picks
    let mut dag = rules::dag(&[("1.1", true)]);
    dag.coords[0].pick.model = Some(model);
    item.dag = Some(Box::new(dag));
    repo.create(&item, Millis(10)).unwrap();

    // experts.jsonl: item experts
    let assign = ExpertAssignLine::Assigned {
        key: rules::key("ea-1"),
        at: Millis(30),
        by: Actor::Human,
        channel: Channel::Ui,
        expert: pe(1),
        name: "PostgreSQL DBA".into(),
        agent,
        model: Some(model),
        part: ItemPart::Design,
        computer: None,
        required: false,
    };
    repo.append_expert_assign(item.id, &assign, Millis(31))
        .unwrap();

    // consultations.jsonl: consultations (the expert's agent and model)
    let consult = ConsultLine::Started {
        id: ConsultId::from_raw([0x3f, 0x9a, 0x12, 0xbc, 0x04]),
        turn: 1,
        at: Millis(40),
        by: Actor::Human,
        expert: ExpertRef::Project(pe(1)),
        rev: Some(pe(1)),
        name: "PostgreSQL DBA".into(),
        agent: role,
        machine: parse_machine_name("mac-7f3a").unwrap(),
        terminal: parse_handle("term_a0").unwrap(),
        q: "Which index?".into(),
        files: Vec::new(),
    };
    repo.append_consult(item.id, &consult, Millis(41)).unwrap();

    // project/events.jsonl: project role agents; project/experts.jsonl: project experts
    let event = |n: u8, op: ProjectOp| ProjectEvent {
        id: pe(n),
        k: rules::key(&format!("pj-{n}")),
        at: Millis(50 + i64::from(n)),
        by: Actor::Human,
        project: parse_project_key("pernix").unwrap(),
        op,
        origin: None,
    };
    let evs = [
        event(
            2,
            ProjectOp::RoleAgent {
                role: AgentRole::Product,
                entry: Some(role),
                quote: None,
            },
        ),
        event(
            3,
            ProjectOp::Expert {
                expert: None,
                def: Some(ExpertDef {
                    name: ExpertName::parse("PostgreSQL DBA").unwrap(),
                    description: "Tunes queries".into(),
                    persona: "Terse".into(),
                    agent: role,
                    reason: None,
                }),
                reason: None,
            },
        ),
    ];
    repo.append_project(&evs, Millis(60)).unwrap();
    item
}

#[test]
fn every_place_stores_the_token_and_the_dictionary_gives_the_name_back() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main);
    let model = ModelName::new(NAME).unwrap();
    let item = write_every_place(&mut repo, model);
    let token = models::intern(NAME);
    let dict = format!("{LOGIN}/project/models.jsonl");
    let all = files(repo.data_dir());

    // No stored byte holds the name; every token in a file has the old model shape.
    for (rel, bytes) in all.iter().filter(|(rel, _)| *rel != dict) {
        assert!(!contains(bytes, NAME.as_bytes()), "{rel} holds the name");
        for (i, _) in bytes.windows(3).enumerate().filter(|(_, w)| *w == b"px-") {
            let tok = &bytes[i..(i + 32).min(bytes.len())];
            assert!(old_shape(tok), "{rel}: {}", String::from_utf8_lossy(tok));
        }
    }

    // Every place of the table holds the token in its file.
    let places = [
        format!("{LOGIN}/items/{}/item.md", item.id),
        format!("{LOGIN}/items/{}/actors.jsonl", item.id),
        format!("{LOGIN}/items/{}/history.jsonl", item.id),
        format!("{LOGIN}/items/{}/state.json", item.id),
        format!("{LOGIN}/items/{}/experts.jsonl", item.id),
        format!("{LOGIN}/items/{}/consultations.jsonl", item.id),
        format!("{LOGIN}/project/events.jsonl"),
        format!("{LOGIN}/project/experts.jsonl"),
    ];
    for place in &places {
        let (_, bytes) = all
            .iter()
            .find(|(rel, _)| rel == place)
            .unwrap_or_else(|| panic!("no {place}"));
        assert!(contains(bytes, token.as_bytes()), "{place} lacks the token");
    }

    // The dictionary holds the name once.
    let (_, bytes) = all
        .iter()
        .find(|(rel, _)| *rel == dict)
        .expect("dictionary");
    let lines: Vec<serde_json::Value> = bytes
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_slice(l).unwrap())
        .collect();
    assert_eq!(lines, [serde_json::json!({ "name": NAME })]);

    // A reopen gives the name back.
    drop(repo);
    let mut repo = open(&s, &main);
    let got = repo.load(item.id).unwrap();
    assert_eq!(got.model.as_ref().map(ModelName::as_str), Some(NAME));
    assert_eq!(
        got.actors[0].model.as_ref().map(ModelName::as_str),
        Some(NAME)
    );
    let pick = got.dag.as_ref().unwrap().coords[0].pick.model;
    assert_eq!(pick.as_ref().map(ModelName::as_str), Some(NAME));
    let consult = repo.consults(item.id).unwrap();
    assert!(matches!(
        &consult[..],
        [ConsultLine::Started { agent, .. }] if agent.model.as_ref().map(ModelName::as_str) == Some(NAME)
    ));
    let assigned = repo.expert_assigns(item.id).unwrap();
    assert!(matches!(
        &assigned[..],
        [ExpertAssignLine::Assigned { model, .. }] if model.as_ref().map(ModelName::as_str) == Some(NAME)
    ));
    let evs = repo.project_events().unwrap();
    let names: Vec<&str> = evs
        .iter()
        .filter_map(|e| match &e.op {
            ProjectOp::RoleAgent { entry: Some(r), .. } => r.model.as_ref().map(ModelName::as_str),
            ProjectOp::Expert { def: Some(d), .. } => d.agent.model.as_ref().map(ModelName::as_str),
            _ => None,
        })
        .collect();
    assert_eq!(names, [NAME, NAME]);
}
