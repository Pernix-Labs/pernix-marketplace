//! Daemon settings in `<data>/settings.json` (FD10, auto-merge-default D7):
//! `{"inProgressLimit":n,"cardsPerColumn":n,"cardsPerColumnChanges":[..],"autoMergeDefault":{..},"autoApproveDefault":{..},"listenAddrs":[..],"roleAgents":[..],"projectPauses":[..],"upgradeNews":{..},"experts":[..],"localExperts":[..],"aiHelp":[..],"helpChats":[..],"ownModels":{..},"modelNames":[..]}`,
//! machine-local, never committed.
//! Keys parse independently; save overwrites the keys this daemon owns and keeps every other
//! key as read (an unreadable `autoMergeDefault`, a newer daemon's key).

use std::collections::BTreeMap;
use std::fs;
use std::io;

use pernix_model::text::parse_model_name;
use pernix_model::wire::{
    AutoApproveDefault, AutoMergeDefault, CardsPerColumnSet, ListenAddr, ProjectPauseChange,
};
use pernix_model::{AiHelpSet, Millis, RoleAgent, RoleAgentSet, RuleError};
use pernix_model::{ProjectEvent, ProjectKey, TextError, TextField, models, own_model};
use serde_json::{Map, Value};

use crate::core::DataDir;
use crate::listen;
use crate::roots::write_atomic;

const FILE: &str = "settings.json";

/// Project key of every global expert event (global experts D1). Folded alone, so a real project
/// with this key never mixes with them.
pub const GLOBAL: &str = "global";

/// [`GLOBAL`] as a key.
pub fn global_key() -> ProjectKey {
    ProjectKey::new(GLOBAL).unwrap_or_else(|| unreachable!("ASCII, short"))
}

/// Values `set_limit` accepts and `load` keeps (R13.2).
pub const LIMIT_RANGE: std::ops::RangeInclusive<u16> = 1..=99;

/// Cards shown per board column before "Show n more" when unset or damaged (cards-per-column C1).
pub const DEFAULT_CARDS_PER_COLUMN: u16 = 7;
/// Values `set_cards_per_column` accepts and `load` keeps.
pub const CARDS_RANGE: std::ops::RangeInclusive<u16> = 1..=99;

/// Stored values; `None` = key absent or unreadable (daemon default applies).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub in_progress: Option<u16>,
    pub cards_per_column: Option<u16>,
    /// `cardsPerColumnChanges`: every change with a quote, oldest first (foreman-messages C10).
    /// Never read for the value.
    pub cards_changes: Vec<CardsPerColumnSet>,
    pub auto_merge: Option<AutoMergeDefault>,
    pub auto_approve: Option<AutoApproveDefault>,
    /// `autoApproveDefault` present but unreadable: the effective default is off (D8, R2.5).
    pub auto_approve_bad: bool,
    /// Effective `listenAddrs` (listen-addresses C2): bad entries dropped; `None` = key absent
    /// or not an array (never a wider bind, R2.5).
    pub listen: Option<Vec<ListenAddr>>,
    /// `roleAgents`: every global change, oldest first (it_59e90fcbf6); the last one of a role
    /// counts. Unreadable entries are dropped, so the role's earlier change counts.
    pub role_agents: Vec<RoleAgentSet>,
    /// `projectPauses`: every pause and resume, oldest first; the last change of a project counts
    /// (pause-agents C1). Unreadable entries are dropped.
    pub pauses: Vec<ProjectPauseChange>,
    /// `upgradeNews`: time of the first start with each row of `UPGRADE_NEWS`. Unreadable reads
    /// as empty: the next start writes it anew, and the watch journal still repeats no line.
    pub upgrade_news: BTreeMap<u32, Millis>,
    /// `experts`: global expert events, oldest first (global experts D1). Unreadable entries are
    /// left out here and stay in `file`; `save` never writes this list, `push_expert` appends (D2).
    pub experts: Vec<ProjectEvent>,
    /// `experts` present but not an array: no global experts, writes refused, value stays (D2).
    pub experts_bad: bool,
    /// `localExperts`: local expert copies, oldest first (one expert in several projects D3).
    /// Unreadable entries are left out here and stay in `file`; `push_local` appends.
    pub local_experts: Vec<ProjectEvent>,
    /// `localExperts` present but not an array: no local copies, writes refused, value stays (D3).
    pub local_experts_bad: bool,
    /// `aiHelp`: every change, oldest first (assist-agent D5). Unreadable entries are left out
    /// here and stay in `file`; `save` never writes this list, `push_ai_help` appends.
    pub ai_help: Vec<AiHelpSet>,
    /// The newest `aiHelp` entry is unreadable: the default applies, an older change does not (R1.7).
    pub ai_help_last_bad: bool,
    /// `aiHelp` present but not an array: default, writes refused, value stays (D5).
    pub ai_help_bad: bool,
    /// `helpChats`: every change, oldest first, read and written as `aiHelp` (Help chats 1, R12.1).
    pub help_chats: Vec<AiHelpSet>,
    /// The newest `helpChats` entry is unreadable: the default applies, an older change does not.
    pub help_chats_last_bad: bool,
    /// `helpChats` present but not an array: default, writes refused, value stays.
    pub help_chats_bad: bool,
    /// `ownModels`: names as typed per agent, order of adding (custom-models D7). A name that
    /// fails its agent's check is left out. Never a stored token.
    pub own_models: BTreeMap<String, Vec<String>>,
    /// `modelNames`: every wide name a global entry or `ownModels` used. Never shrinks (D7).
    pub model_names: Vec<String>,
    /// `settings.json` exists but the read at start failed: `save` refuses, so the file and the
    /// global experts it alone holds stay until a restart reads it.
    pub unread: bool,
    /// The file's object as read; `save` writes it back with the stored keys overwritten.
    pub file: Map<String, Value>,
}

impl Settings {
    /// The projects paused now: those whose last change pauses them (pause-agents C1), by key.
    pub fn paused(&self) -> impl Iterator<Item = (&str, &ProjectPauseChange)> {
        let last: BTreeMap<&str, &ProjectPauseChange> = self
            .pauses
            .iter()
            .map(|c| (c.project.as_str(), c))
            .collect();
        last.into_iter().filter(|(_, c)| c.paused)
    }

    /// Whether a start leaves the file as it is: `autoApproveDefault` is unreadable
    /// (auto-approve-default R2.5) or `listenAddrs` holds an invalid entry (listen-addresses R2.5).
    pub(crate) fn keep_file(&self) -> bool {
        let kept = self.listen.as_ref().map(Vec::len);
        self.auto_approve_bad
            || self
                .file
                .get("listenAddrs")
                .is_some_and(|v| v.as_array().is_none_or(|a| Some(a.len()) != kept))
    }

    /// The Form help entry the last change set; `None` = default (assist-agent R1.2, R1.5, R1.7).
    pub fn ai_help_set(&self) -> Option<&RoleAgent> {
        last_entry(&self.ai_help, self.ai_help_last_bad)
    }

    /// The Help chats entry the last change set; `None` = default.
    pub fn help_chats_set(&self) -> Option<&RoleAgent> {
        last_entry(&self.help_chats, self.help_chats_last_bad)
    }
}

fn last_entry(changes: &[AiHelpSet], last_bad: bool) -> Option<&RoleAgent> {
    if last_bad {
        return None;
    }
    changes.last()?.entry.as_ref()
}

/// The stored settings. A file that is not a JSON object is copied to `.bad-<ms>` (daemon log
/// line) and overwritten with the Auto Approve Off marker; a file that cannot be read stays as
/// it is. Either way Auto Approve reads off. A bad `inProgressLimit` or `autoMergeDefault`
/// reads as absent (daemon default), with a log line, and the file stays (R2.5, DQ1, G10).
pub fn load(data: &DataDir, now: Millis) -> Settings {
    let path = data.0.join(FILE);
    // R2.5, DF9: until the Off marker is on disk the bad file stays, so a restart reads off.
    let bad_off = Settings {
        auto_approve_bad: true,
        ..Settings::default()
    };
    let bytes = match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Settings::default(),
        Err(e) => {
            eprintln!("pernixd: {}: {e}", path.display());
            return Settings {
                unread: true,
                ..bad_off
            };
        }
        Ok(b) => b,
    };
    if let Some(s) = parse(&bytes) {
        return s;
    }
    let bad = format!("{FILE}.bad-{}", now.0);
    if let Err(e) = fs::write(data.0.join(&bad), &bytes) {
        eprintln!("pernixd: {}: {e}", data.0.join(&bad).display());
        return bad_off;
    }
    eprintln!("pernixd: {} malformed, copied {bad}", path.display());
    let s = Settings {
        auto_approve: Some(AutoApproveDefault {
            on: false,
            changed_at: None,
            changed_by: None,
        }),
        ..Settings::default()
    };
    match save(data, &s) {
        Ok(()) => s,
        Err(e) => {
            eprintln!("pernixd: {}: {e}", path.display());
            bad_off
        }
    }
}

/// `None` = not a JSON object.
fn parse(b: &[u8]) -> Option<Settings> {
    let Value::Object(m) = serde_json::from_slice(b).ok()? else {
        return None;
    };
    let in_progress = m.get("inProgressLimit").and_then(|n| {
        let n = n.as_u64().and_then(|n| u16::try_from(n).ok());
        let n = n.filter(|n| LIMIT_RANGE.contains(n));
        if n.is_none() {
            eprintln!("pernixd: settings.json inProgressLimit unreadable, using --cap");
        }
        n
    });
    let cards_per_column = m.get("cardsPerColumn").and_then(|n| {
        let n = n.as_u64().and_then(|n| u16::try_from(n).ok());
        let n = n.filter(|n| CARDS_RANGE.contains(n));
        if n.is_none() {
            eprintln!(
                "pernixd: settings.json cardsPerColumn unreadable, using {DEFAULT_CARDS_PER_COLUMN}"
            );
        }
        n
    });
    let auto_merge = m.get("autoMergeDefault").and_then(|d| {
        serde_json::from_value(d.clone())
            .inspect_err(|_| {
                eprintln!("pernixd: settings.json autoMergeDefault unreadable, using off");
            })
            .ok()
    });
    let approve = m
        .get("autoApproveDefault")
        .map(|d| serde_json::from_value(d.clone()).ok());
    if approve == Some(None) {
        eprintln!("pernixd: settings.json autoApproveDefault unreadable, using off");
    }
    let listen = m.get("listenAddrs").and_then(|v| {
        let Value::Array(entries) = v else {
            eprintln!("pernixd: settings.json listenAddrs unreadable, using none");
            return None;
        };
        let mut out = Vec::new();
        for e in entries {
            // Each entry passes the add check against the ones kept before it (R2.5). The stored
            // permission is the rule: without it, range-only (an absent Tailscale address
            // survives restarts, RL4); with it, kept as stored.
            let ok = serde_json::from_value::<ListenAddr>(e.clone())
                .ok()
                .and_then(|a| {
                    let (text, allow) = (a.addr.to_string(), a.allow_unencrypted);
                    listen::check_add(&text, allow, !allow, &out).ok()
                });
            match ok {
                Some(a) => out.push(a),
                None => eprintln!("pernixd: settings.json listenAddrs entry {e} dropped"),
            }
        }
        Some(out)
    });
    let (experts, experts_bad) = experts(&m);
    let (local_experts, local_experts_bad) = local_experts(&m);
    let (ai_help, ai_help_last_bad, ai_help_bad) = agent_changes(&m, "aiHelp");
    let (help_chats, help_chats_last_bad, help_chats_bad) = agent_changes(&m, "helpChats");
    let own_models = own_models(&m);
    let model_names = model_names(&m);
    let upgrade_news = m.get("upgradeNews").and_then(|v| {
        serde_json::from_value(v.clone())
            .inspect_err(|_| eprintln!("pernixd: settings.json upgradeNews unreadable, using none"))
            .ok()
    });
    Some(Settings {
        upgrade_news: upgrade_news.unwrap_or_default(),
        experts,
        experts_bad,
        local_experts,
        local_experts_bad,
        ai_help,
        ai_help_last_bad,
        ai_help_bad,
        help_chats,
        help_chats_last_bad,
        help_chats_bad,
        own_models,
        model_names,
        unread: false,
        role_agents: list(&m, "roleAgents", "built-in", serde_json::from_value),
        pauses: list(&m, "projectPauses", "none", serde_json::from_value),
        cards_changes: list(&m, "cardsPerColumnChanges", "none", serde_json::from_value),
        in_progress,
        cards_per_column,
        auto_merge,
        auto_approve: approve.flatten(),
        auto_approve_bad: approve == Some(None),
        listen,
        file: m,
    })
}

/// The readable entries of the list `key`; `instead` is what the log names for an unreadable list.
fn list<T>(
    m: &Map<String, Value>,
    key: &str,
    instead: &str,
    parse: fn(Value) -> serde_json::Result<T>,
) -> Vec<T> {
    match m.get(key) {
        None => Vec::new(),
        Some(Value::Array(v)) => v
            .iter()
            .filter_map(|e| {
                parse(e.clone())
                    .inspect_err(|_| eprintln!("pernixd: settings.json {key} entry {e} dropped"))
                    .ok()
            })
            .collect(),
        Some(_) => {
            eprintln!("pernixd: settings.json {key} unreadable, using {instead}");
            Vec::new()
        }
    }
}

/// Readable global expert events of `experts`, and whether the key is there but no array (D2).
/// An entry of another project is unreadable too. The log names the index and the reason, never
/// the entry: its instructions are for the human and the foreman only (experts D7a).
fn experts(m: &Map<String, Value>) -> (Vec<ProjectEvent>, bool) {
    match m.get("experts") {
        None => (Vec::new(), false),
        Some(Value::Array(v)) => {
            let ok = v.iter().enumerate().filter_map(|(i, e)| {
                pernix_store::expert_from_json(e)
                    .and_then(|ev| match ev.project.as_str() {
                        GLOBAL => Ok(ev),
                        _ => Err(pernix_store::Corruption::Schema),
                    })
                    .inspect_err(|c| {
                        eprintln!(
                            "pernixd: settings.json experts entry {i} unreadable ({c:?}), kept"
                        )
                    })
                    .ok()
            });
            (ok.collect(), false)
        }
        Some(_) => {
            eprintln!("pernixd: settings.json experts unreadable, no experts for all projects");
            (Vec::new(), true)
        }
    }
}

/// Readable local expert events of `localExperts`, and whether the key is there but no array (D3).
/// Any project but `global`. The log names the index and the reason, never the entry.
fn local_experts(m: &Map<String, Value>) -> (Vec<ProjectEvent>, bool) {
    match m.get("localExperts") {
        None => (Vec::new(), false),
        Some(Value::Array(v)) => {
            let ok = v.iter().enumerate().filter_map(|(i, e)| {
                pernix_store::expert_from_json(e)
                    .and_then(|ev| match ev.project.as_str() {
                        GLOBAL => Err(pernix_store::Corruption::Schema),
                        _ => Ok(ev),
                    })
                    .inspect_err(|c| {
                        eprintln!(
                            "pernixd: settings.json localExperts entry {i} unreadable ({c:?}), kept"
                        )
                    })
                    .ok()
            });
            (ok.collect(), false)
        }
        Some(_) => {
            eprintln!("pernixd: settings.json localExperts unreadable, no local copies");
            (Vec::new(), true)
        }
    }
}

/// Readable changes of `key` (`aiHelp` or `helpChats`), whether the newest raw entry is unreadable,
/// and whether the key is there but no array (assist-agent D5). Unreadable entries stay in the file.
fn agent_changes(m: &Map<String, Value>, key: &str) -> (Vec<AiHelpSet>, bool, bool) {
    match m.get(key) {
        None => (Vec::new(), false, false),
        Some(Value::Array(v)) => {
            let mut kept = Vec::new();
            let mut last_bad = false;
            for (i, e) in v.iter().enumerate() {
                last_bad = match serde_json::from_value::<AiHelpSet>(e.clone()) {
                    Ok(c) => {
                        kept.push(c);
                        false
                    }
                    Err(_) => {
                        eprintln!("pernixd: settings.json {key} entry {i} unreadable, dropped");
                        true
                    }
                };
            }
            if last_bad {
                eprintln!("pernixd: settings.json {key} last change unreadable, using default");
            }
            (kept, last_bad, false)
        }
        Some(_) => {
            eprintln!("pernixd: settings.json {key} unreadable, using default");
            (Vec::new(), false, true)
        }
    }
}

/// `ownModels` as read, per agent: each name that passes its agent's check once, in order. A wide
/// name is interned here, so the tokens of the stored lists resolve to it.
fn own_models(m: &Map<String, Value>) -> BTreeMap<String, Vec<String>> {
    let Some(v) = m.get("ownModels") else {
        return BTreeMap::new();
    };
    let Value::Object(agents) = v else {
        eprintln!("pernixd: settings.json ownModels unreadable, no own models");
        return BTreeMap::new();
    };
    agents
        .iter()
        .map(|(agent, names)| {
            let mut kept: Vec<String> = Vec::new();
            for n in names
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let ok = parse_model_name(n)
                    .is_ok_and(|model| own_model::check(agent, Some(&model), None).is_ok());
                if !ok {
                    eprintln!("pernixd: settings.json ownModels {agent} entry dropped");
                } else if !kept.iter().any(|k| k == n) {
                    kept.push(n.to_owned());
                }
            }
            (agent.clone(), kept)
        })
        .collect()
}

/// `modelNames` as read, each wide name once; interned as `own_models` is.
fn model_names(m: &Map<String, Value>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for n in m
        .get("modelNames")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if parse_model_name(n).is_ok() && !kept.iter().any(|k| k == n) {
            kept.push(n.to_owned());
        }
    }
    kept
}

/// Saves `name` for the own-model `agent` (custom-models R2.2, R2.3). Refused as `own_model::check`
/// refuses it, and for an agent without a pattern row. A name already saved stays once.
pub fn add_own_model(s: &mut Settings, agent: &str, name: &str) -> Result<(), RuleError> {
    if own_model::of(agent).is_none() {
        return Err(RuleError::Text(TextError::Shape {
            field: TextField::ModelName,
        }));
    }
    let model = parse_model_name(name)?;
    own_model::check(agent, Some(&model), None).map_err(RuleError::OwnModel)?;
    let names = s.own_models.entry(agent.to_owned()).or_default();
    if !names.iter().any(|n| n == name) {
        names.push(name.to_owned());
    }
    Ok(())
}

/// Forgets `name` for `agent` (custom-models R2.4). Only `ownModels` changes: entries that use the
/// name keep it, and `modelNames` never shrinks. `false`: the name was not saved.
pub fn remove_own_model(s: &mut Settings, agent: &str, name: &str) -> bool {
    let Some(names) = s.own_models.get_mut(agent) else {
        return false;
    };
    let before = names.len();
    names.retain(|n| n != name);
    let removed = names.len() < before;
    if names.is_empty() {
        s.own_models.remove(agent);
    }
    removed
}

/// Appends `set` to the raw `aiHelp` array of `s.file` and to `s.ai_help` (D5). `None`: `aiHelp`
/// is no array; `s` is unchanged.
pub fn push_ai_help(s: &mut Settings, set: AiHelpSet) -> Option<()> {
    push_change(
        &mut s.file,
        "aiHelp",
        &mut s.ai_help,
        &mut s.ai_help_last_bad,
        set,
    )
}

/// Appends `set` to the raw `helpChats` array of `s.file` and to `s.help_chats`. `None`: no array.
pub fn push_help_chats(s: &mut Settings, set: AiHelpSet) -> Option<()> {
    push_change(
        &mut s.file,
        "helpChats",
        &mut s.help_chats,
        &mut s.help_chats_last_bad,
        set,
    )
}

fn push_change(
    file: &mut Map<String, Value>,
    key: &str,
    list: &mut Vec<AiHelpSet>,
    last_bad: &mut bool,
    set: AiHelpSet,
) -> Option<()> {
    let v = models::stored(|| serde_json::to_value(&set)).ok()?;
    let Value::Array(raw) = file.entry(key).or_insert_with(|| Value::Array(Vec::new())) else {
        return None;
    };
    raw.push(v);
    list.push(set);
    *last_bad = false;
    Some(())
}

/// Appends `evs` to the raw `localExperts` array of `s.file` and to `s.local_experts`, all or none
/// (D3). `None`: `localExperts` is no array, an event is of `global` or is no expert event; `s` is
/// unchanged.
pub fn push_local(s: &mut Settings, evs: Vec<ProjectEvent>) -> Option<()> {
    if s.local_experts_bad || evs.iter().any(|ev| ev.project.as_str() == GLOBAL) {
        return None;
    }
    let vals = evs
        .iter()
        .map(|ev| models::stored(|| pernix_store::expert_to_json(ev)).ok())
        .collect::<Option<Vec<_>>>()?;
    let list = s
        .file
        .entry("localExperts")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Value::Array(list) = list else {
        return None;
    };
    list.extend(vals);
    s.local_experts.extend(evs);
    Some(())
}

/// Appends `ev` to the raw `experts` array of `s.file` and to `s.experts`; unreadable entries
/// stay (D2). `None`: `experts` is no array, or `ev` no expert event; `s` is unchanged.
pub fn push_expert(s: &mut Settings, ev: ProjectEvent) -> Option<()> {
    if s.experts_bad {
        return None;
    }
    let v = models::stored(|| pernix_store::expert_to_json(&ev)).ok()?;
    let list = s
        .file
        .entry("experts")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Value::Array(list) = list else {
        return None;
    };
    list.push(v);
    s.experts.push(ev);
    Some(())
}

/// Atomic write of the file as read, stored keys overwritten. Written in stored form, so a wide
/// model name of a global entry is its token. `modelNames` holds `kept_names`; `remember_names`
/// puts the same list in memory.
pub fn save(data: &DataDir, s: &Settings) -> io::Result<()> {
    if s.unread {
        return Err(io::Error::other(
            "settings.json could not be read at start, not overwritten",
        ));
    }
    models::stored(|| write(data, s))
}

/// Writes only `upgradeNews` into the file on disk. Not `save`: that drops unreadable entries of
/// other keys, and no person asked for this write.
pub(crate) fn save_news(data: &DataDir, news: &BTreeMap<u32, Millis>) -> io::Result<()> {
    let mut m: Map<String, Value> = match fs::read(data.0.join(FILE)) {
        Ok(b) => serde_json::from_slice(&b).map_err(io::Error::other)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e),
    };
    m.insert(
        "upgradeNews".into(),
        serde_json::to_value(news).map_err(io::Error::other)?,
    );
    write_atomic(data, FILE, &Value::Object(m).to_string())
}

/// Sets `s.model_names` to the names a write of `s` would keep (D7). Core calls it before each
/// save, so the list in memory never loses a name.
pub fn remember_names(s: &mut Settings) {
    if let Ok(m) = models::stored(|| held(s)) {
        s.model_names = kept_names(s, &m);
    }
}

fn write(data: &DataDir, s: &Settings) -> io::Result<()> {
    let mut m = held(s)?;
    let names = kept_names(s, &m);
    if !names.is_empty() {
        m.insert(
            "modelNames".into(),
            serde_json::to_value(&names).map_err(io::Error::other)?,
        );
    }
    write_atomic(data, FILE, &Value::Object(m).to_string())
}

/// `s.file` with the keys this daemon owns overwritten, as `save` writes it.
fn held(s: &Settings) -> io::Result<Map<String, Value>> {
    let mut m = s.file.clone();
    if let Some(n) = s.in_progress {
        m.insert("inProgressLimit".into(), n.into());
    }
    if let Some(n) = s.cards_per_column {
        m.insert("cardsPerColumn".into(), n.into());
    }
    if !s.cards_changes.is_empty() {
        m.insert(
            "cardsPerColumnChanges".into(),
            serde_json::to_value(&s.cards_changes).map_err(io::Error::other)?,
        );
    }
    if let Some(d) = &s.auto_merge {
        m.insert(
            "autoMergeDefault".into(),
            serde_json::to_value(d).map_err(io::Error::other)?,
        );
    }
    if let Some(d) = &s.auto_approve {
        m.insert(
            "autoApproveDefault".into(),
            serde_json::to_value(d).map_err(io::Error::other)?,
        );
    }
    if let Some(l) = &s.listen {
        m.insert(
            "listenAddrs".into(),
            serde_json::to_value(l).map_err(io::Error::other)?,
        );
    }
    if !s.role_agents.is_empty() {
        m.insert(
            "roleAgents".into(),
            serde_json::to_value(&s.role_agents).map_err(io::Error::other)?,
        );
    }
    if !s.pauses.is_empty() {
        m.insert(
            "projectPauses".into(),
            serde_json::to_value(&s.pauses).map_err(io::Error::other)?,
        );
    }
    if !s.upgrade_news.is_empty() {
        m.insert(
            "upgradeNews".into(),
            serde_json::to_value(&s.upgrade_news).map_err(io::Error::other)?,
        );
    }
    // Names as typed, never tokens: an older daemon skips the key.
    if s.own_models.is_empty() {
        if m.get("ownModels").is_some_and(Value::is_object) {
            m.remove("ownModels");
        }
    } else {
        m.insert(
            "ownModels".into(),
            serde_json::to_value(&s.own_models).map_err(io::Error::other)?,
        );
    }
    Ok(m)
}

/// The names `modelNames` keeps: `s.model_names`, the wide names the stored lists of `m` hold, and
/// the names of `ownModels`.
fn kept_names(s: &Settings, m: &Map<String, Value>) -> Vec<String> {
    let mut names = s.model_names.clone();
    let text = Value::Object(m.clone()).to_string();
    for n in models::tokens_in(text.as_bytes())
        .into_iter()
        .chain(s.own_models.values().flatten().map(String::as_str))
    {
        if !names.iter().any(|k| k == n) {
            names.push(n.to_owned());
        }
    }
    names
}
