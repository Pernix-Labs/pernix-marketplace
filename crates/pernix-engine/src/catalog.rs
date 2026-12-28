//! Agent matrix from Orca's catalog rows and its last-good file (C14, D21, D22, FD5 O1).

use std::borrow::Cow;
use std::fmt::Write as _;
use std::fs;
use std::io;

use pernix_model::text::{parse_agent_name, parse_model_name};
use pernix_model::wire::{self, AgentEntryView, AgentMatrixView, ModelEntryView, OwnModelView};
use pernix_model::{EXPERT_AGENTS, Effort, Millis, own_model};
use pernix_orca::{Catalog, CatalogMiss};
use pernix_rules::matrix::{AgentEntry, Matrix, MatrixSource, ModelEntry, recommended};

use crate::core::DataDir;
use crate::roots::write_atomic;
use crate::settings::Settings;

pub const FILE: &str = "agents.json";

/// Matrix of a fresh catalog plus one log line per model with dropped efforts (R12.4, D21).
pub fn build(cat: &Catalog, read_at: Millis) -> (Matrix, Vec<String>) {
    let (mut log, mut why) = (Vec::new(), Vec::new());
    let agents = cat
        .agents
        .iter()
        .filter_map(|a| {
            let name = parse_agent_name(&a.id).ok()?;
            let got = cat.models.iter().find(|m| m.agent == a.id);
            let models = match got.filter(|g| g.miss.is_none()) {
                Some(g) => g
                    .models
                    .iter()
                    .filter_map(|m| {
                        let id = parse_model_name(&m.id).ok()?;
                        let efforts: Box<[Effort]> =
                            m.efforts.iter().filter_map(|e| Effort::parse(e)).collect();
                        let dropped = m.efforts.len() - efforts.len();
                        if dropped > 0 {
                            log.push(format!(
                                "catalog {}/{}: {dropped} effort values dropped",
                                a.id, m.id
                            ));
                        }
                        Some(ModelEntry {
                            label: m.label.clone().unwrap_or_else(|| m.id.clone()),
                            is_default: m.is_default,
                            recommended: recommended(&a.id, &m.id),
                            efforts,
                            id,
                        })
                    })
                    .collect(),
                None => {
                    let miss = got.and_then(|g| g.miss.as_ref());
                    why.push(miss_reason(
                        &a.id,
                        miss.unwrap_or(&CatalogMiss::Unreachable),
                    ));
                    Box::default()
                }
            };
            Some(AgentEntry {
                name,
                label: a.name.clone().unwrap_or_else(|| a.id.clone()),
                is_default: a.is_default,
                models,
            })
        })
        .collect();
    let m = Matrix {
        source: if why.is_empty() {
            MatrixSource::Orca
        } else {
            MatrixSource::AgentsOnly
        },
        read_at: Some(read_at),
        reason: (!why.is_empty()).then(|| why.join("; ").into()),
        agents,
    };
    (m, log)
}

fn miss_reason(agent: &str, m: &CatalogMiss) -> String {
    match m {
        CatalogMiss::Refused { code, message } => {
            format!("catalog refused by Orca for {agent}: {code} {message}")
        }
        CatalogMiss::Shape => format!("catalog shape unknown for {agent}"),
        CatalogMiss::Incomplete => format!("catalog incomplete for {agent}"),
        CatalogMiss::Unreachable => format!("catalog unreachable for {agent}"),
    }
}

pub fn stale(last: &Matrix, down_at: Millis) -> Matrix {
    let read = last.read_at.map_or_else(|| "-".into(), utc);
    Matrix {
        source: MatrixSource::Stale,
        reason: Some(
            format!(
                "orca unreachable since {}; last list read {read}",
                utc(down_at)
            )
            .into(),
        ),
        ..last.clone()
    }
}

pub fn source(s: MatrixSource) -> wire::MatrixSource {
    match s {
        MatrixSource::Orca => wire::MatrixSource::Orca,
        MatrixSource::AgentsOnly => wire::MatrixSource::AgentsOnly,
        MatrixSource::Stale => wire::MatrixSource::Stale,
        MatrixSource::Unavailable => wire::MatrixSource::Unavailable,
    }
}

/// The matrix as the agents file and the Orca list show it: no saved names.
pub fn view(m: &Matrix) -> AgentMatrixView<'_> {
    entries(m, None)
}

/// `view` with the names saved in `s` merged in at read time (custom-models R3.1, D15): per
/// own-model agent the saved names come first, each id once, and an Orca id that is saved shows
/// as the saved one.
pub fn view_saved<'a>(m: &'a Matrix, s: &'a Settings) -> AgentMatrixView<'a> {
    entries(m, Some(s))
}

fn entries<'a>(m: &'a Matrix, s: Option<&'a Settings>) -> AgentMatrixView<'a> {
    AgentMatrixView {
        source: source(m.source),
        read_at: m.read_at,
        reason: m.reason.as_deref().map(Cow::Borrowed),
        agents: m
            .agents
            .iter()
            .map(|a| {
                let row = own_model::of(a.name.as_str());
                let saved: &[String] = match (s, row) {
                    (Some(s), Some(_)) => {
                        s.own_models.get(a.name.as_str()).map_or(&[], Vec::as_slice)
                    }
                    _ => &[],
                };
                let efforts: Vec<Effort> = row
                    .map(|r| r.efforts.iter().filter_map(|e| Effort::parse(e)).collect())
                    .unwrap_or_default();
                let saved_models = saved.iter().map(|n| ModelEntryView {
                    id: n.as_str(),
                    label: Cow::Borrowed(n.as_str()),
                    is_default: false,
                    efforts: efforts.clone(),
                    recommended: false,
                    saved: true,
                });
                let listed = a
                    .models
                    .iter()
                    .filter(|x| !saved.iter().any(|n| n == x.id.as_str()))
                    .map(|x| ModelEntryView {
                        id: x.id.as_str(),
                        label: Cow::Borrowed(&x.label),
                        is_default: x.is_default,
                        efforts: x.efforts.to_vec(),
                        recommended: x.recommended,
                        saved: false,
                    });
                AgentEntryView {
                    name: a.name.as_str(),
                    label: Cow::Borrowed(&a.label),
                    is_default: a.is_default,
                    expert: EXPERT_AGENTS.contains(&a.name.as_str()),
                    own: row.map(|r| OwnModelView {
                        placeholder: r.placeholder.into(),
                        hint: r.hint.into(),
                        pattern: r.pattern.into(),
                        efforts: efforts.clone(),
                    }),
                    models: saved_models.chain(listed).collect(),
                }
            })
            .collect(),
    }
}

pub fn json(m: &Matrix) -> Vec<u8> {
    // shortcut: the view has no fallible serialize path; an error serves an empty body.
    serde_json::to_vec(&view(m)).unwrap_or_default()
}

/// The body `GET` serves: `json` with the saved names of `s` merged in.
pub fn json_saved(m: &Matrix, s: &Settings) -> Vec<u8> {
    // shortcut: the view has no fallible serialize path; an error serves an empty body.
    serde_json::to_vec(&view_saved(m, s)).unwrap_or_default()
}

pub fn save(data: &DataDir, m: &Matrix) -> io::Result<()> {
    write_atomic(data, FILE, &String::from_utf8_lossy(&json(m)))
}

/// Last-good file as `stale`; missing or malformed (moved to `.bad-<ms>`) -> `unavailable`.
pub fn load(data: &DataDir, now: Millis) -> Matrix {
    let path = data.0.join(FILE);
    let reason = match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            "nothing read from Orca and no last-good list".to_owned()
        }
        r => match r.ok().and_then(|b| parse(&b)) {
            Some(m) => return m,
            None => {
                let bad = format!("{FILE}.bad-{}", now.0);
                if let Err(e) = fs::rename(&path, data.0.join(&bad)) {
                    eprintln!("pernixd: agent matrix {}: {e}", path.display());
                }
                format!("last-good list malformed, renamed {bad}")
            }
        },
    };
    Matrix {
        reason: Some(reason.into()),
        ..Matrix::unavailable()
    }
}

fn parse(b: &[u8]) -> Option<Matrix> {
    let v: AgentMatrixView<'_> = serde_json::from_slice(b).ok()?;
    let agents = v
        .agents
        .iter()
        .map(|a| {
            Some(AgentEntry {
                name: parse_agent_name(a.name).ok()?,
                label: a.label.as_ref().into(),
                is_default: a.is_default,
                models: a
                    .models
                    .iter()
                    .map(|x| {
                        Some(ModelEntry {
                            id: parse_model_name(x.id).ok()?,
                            label: x.label.as_ref().into(),
                            is_default: x.is_default,
                            efforts: x.efforts.clone().into(),
                            recommended: x.recommended,
                        })
                    })
                    .collect::<Option<_>>()?,
            })
        })
        .collect::<Option<_>>()?;
    let from = v.read_at.map_or_else(|| "-".into(), utc);
    Some(Matrix {
        source: MatrixSource::Stale,
        read_at: v.read_at,
        reason: Some(format!("last-good list from {from}, no Orca read yet").into()),
        agents,
    })
}

pub fn utc(t: Millis) -> String {
    let secs = t.0.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let mut s = String::with_capacity(20);
    let _ = write!(
        s,
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    );
    s
}
