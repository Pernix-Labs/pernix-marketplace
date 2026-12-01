//! NFR Performance (K18): cold scan and seal verification of a 300-item fixture.
//! Release numbers: `cargo test --release -p pernix-store --test perf -- --nocapture`.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::path::Path;
use std::time::{Duration, Instant};

use pernix_model::{
    ActorRef, Attachment, AttachmentId, AttachmentKind, Dependency, ItemId, ItemType, MediaType,
    Millis, Origin, SealCheck, Status, Until,
};
use pernix_store::testing::{ms, report, reporting};
use pernix_store::{GitEnv, Index, PushPolicy, RemoteInfo, Repo, RepoOpts, SealState};
use support::testutil::Scratch;

struct Never;
impl PushPolicy for Never {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        false
    }
}

fn open(s: &Scratch, main: &Path) -> Repo {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path: main,
        login: Some("alice"),
        own_logins: &[],
        policy: &Never,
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

fn id(i: usize) -> ItemId {
    let [.., a, b] = (i as u64).to_be_bytes();
    ItemId::from_raw([1, 0, 0, a, b])
}

/// `n` items as in `tests/perf.rs`: 1-3 KB `item.md`, 0-3 deps, every tenth sealed with
/// 3 attachments. Committed.
fn fill(repo: &mut Repo, n: usize) {
    for i in 0..n {
        let sealed = i % 10 == 0;
        let status = if sealed {
            Status::Abandoned
        } else {
            Status::Planned
        };
        let mut it = rules::fixture(ItemType::OneOff, status);
        it.id = id(i);
        it.title = format!("Item {i}: index scan fixture").into();
        it.description = "lorem ipsum dolor sit amet ".repeat(25 + i % 70).into();
        it.deps = (0..i.min(i % 4))
            .map(|k| Dependency {
                target: id(i - 1 - k),
                until: Until::default(),
                added_at: Millis(5),
            })
            .collect();
        if sealed {
            for k in 0..3u8 {
                let bytes = format!("# attachment {i}.{k}\n").repeat(200);
                let st = repo.stage(bytes.as_bytes(), &MediaType::Markdown).unwrap();
                it.attachments.push(Attachment {
                    id: AttachmentId::from_raw([2, 0, (i >> 8) as u8, i as u8, k]),
                    name: format!("a{k}.md").into(),
                    media: MediaType::Markdown,
                    size: st.size,
                    hash: st.hash,
                    lines: st.lines,
                    kind: AttachmentKind::File,
                    origin: Origin::Item,
                    by: ActorRef::Human,
                    at: Millis(5),
                });
            }
        }
        repo.create(&it, Millis(10)).unwrap();
    }
    repo.commit(Millis(10)).unwrap();
}

#[test]
#[ignore = "perf: timing budget, run in release by .github/workflows/perf.yml and cargo xtask perf"]
fn cold_scan_and_seal_verify_within_budget() {
    const N: usize = 300;
    let release = cfg!(not(debug_assertions));
    let (scan_max, seal_max) = if release {
        (Duration::from_millis(200), Duration::from_millis(500))
    } else {
        (Duration::from_secs(2), Duration::from_secs(5))
    };
    let s = Scratch::new();
    let mut repo = open(&s, &s.repo("r"));
    fill(&mut repo, N);
    let _warm_cache = Index::scan(&[&repo]);

    let t = Instant::now();
    let (mut ix, errs) = Index::scan(&[&repo]);
    let scan = t.elapsed();
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(ix.len(), N as u32);

    let t = Instant::now();
    ix.verify_seals(&[&repo], Millis(99));
    let seal = t.elapsed();
    let checked = (0..ix.len())
        .filter(|&i| ix.get(i).seal == SealState::Checked(SealCheck::Match, Millis(99)))
        .count();
    assert_eq!(checked, N / 10);

    let profile = if release { "release" } else { "debug" };
    println!(
        "{profile}: cold scan {N} items {scan:?}, seal verify {} items {seal:?}",
        N / 10
    );
    report("store cold scan, 300 items", ms(scan), ms(scan_max), "ms");
    report("store seal verify, 30 items", ms(seal), ms(seal_max), "ms");
    assert!(
        scan < scan_max || reporting(),
        "cold scan {scan:?} >= {scan_max:?}"
    );
    assert!(
        seal < seal_max || reporting(),
        "seal verify {seal:?} >= {seal_max:?}"
    );
}
