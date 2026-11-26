//! R14 in-memory index through `Repo`: fields, unreadable items, duplicates, refresh, put,
//! and a P5-style `Board` adapter (D14).

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::{
    Assignee, Dependency, Item, ItemId, ItemType, Millis, RepoKey, SealCheck, Skips, Stage, Status,
    Until,
};
use pernix_rules::matrix::Matrix;
use pernix_rules::{Board, Summary, counts_toward_cap};
use pernix_store::testing::{load_dir, save_dir};
use pernix_store::{
    Entry, GitEnv, Index, PushPolicy, RemoteInfo, Repo, RepoOpts, SealState, StoreError, Who,
};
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

fn item(n: u8, status: Status) -> Item {
    let mut i = rules::fixture(ItemType::OneOff, status);
    i.id = rules::id(n);
    i.title = format!("item {n}").into();
    i
}

fn scan(repos: &[&Repo]) -> Index {
    let (ix, errs) = Index::scan(repos);
    assert!(errs.is_empty(), "{errs:?}");
    ix
}

fn entry(ix: &Index, id: ItemId) -> &Entry {
    ix.get(ix.index(id).unwrap())
}

#[test]
fn entry_holds_every_r14_2_field() {
    let s = Scratch::new();
    let mut repo = open(&s, &s.repo("r"));
    let mut a = item(1, Status::InProgress);
    a.deps = vec![Dependency {
        target: rules::id(2),
        until: Until::Merge,
        added_at: Millis(7),
    }];
    a.skips = Skips::NONE.with(Stage::Qa);
    a.status_since = Millis(123);
    repo.create(&a, Millis(40)).unwrap();
    let b = item(2, Status::Abandoned);
    repo.create(&b, Millis(40)).unwrap();

    let mut ix = scan(&[&repo]);
    assert_eq!(ix.len(), 2);
    let e = entry(&ix, a.id);
    assert_eq!(e.id, a.id);
    assert_eq!(ix.name(u32::from(e.login)), "alice");
    assert_eq!(ix.repo_key(e), &a.repo);
    assert_eq!(ix.project(e), &a.project);
    assert_eq!(
        (e.ty, e.status, e.status_since),
        (a.ty, a.status, Millis(123))
    );
    assert_eq!(&*e.title, "item 1");
    assert_eq!(&*e.deps, &a.deps[..]);
    assert_eq!(e.skips, a.skips);
    let Who::Agent(h) = e.assignee else {
        panic!("{:?}", e.assignee)
    };
    assert_eq!(ix.name(h), rules::as_agent().handle.as_str());
    assert_eq!(ix.name(e.agent.unwrap().into()), "claude");
    assert_eq!(ix.name(e.model.unwrap().into()), "opus-5.5");
    assert_eq!((e.wrote, e.rev), (Millis(40), 1));
    assert_eq!(e.seal, SealState::Open);
    assert_eq!(e.error, None);
    assert_eq!(entry(&ix, b.id).seal, SealState::Unchecked);

    ix.verify_seals(&[&repo], Millis(50));
    assert_eq!(
        entry(&ix, b.id).seal,
        SealState::Checked(SealCheck::Match, Millis(50))
    );
    assert_eq!(entry(&ix, a.id).seal, SealState::Open);
    fs::write(repo.item_dir(b.id).unwrap().join("extra.txt"), "x").unwrap();
    ix.verify_seals(&[&repo], Millis(60));
    assert_eq!(
        entry(&ix, b.id).seal,
        SealState::Checked(SealCheck::Mismatch, Millis(60))
    );
}

#[test]
fn unreadable_item_is_listed_with_corrupt() {
    let s = Scratch::new();
    let mut repo = open(&s, &s.repo("r"));
    let (a, b) = (item(1, Status::Planned), item(2, Status::Planned));
    repo.create(&a, Millis(1)).unwrap();
    repo.create(&b, Millis(1)).unwrap();
    let md = repo.item_dir(a.id).unwrap().join("item.md");
    fs::write(&md, "---\nid: nonsense\n---\n").unwrap();

    let ix = scan(&[&repo]);
    assert_eq!(ix.len(), 2);
    let e = entry(&ix, a.id);
    assert!(
        matches!(e.error.as_deref(), Some(StoreError::Corrupt { path, .. }) if *path == md),
        "{:?}",
        e.error
    );
    assert_eq!(ix.repo_key(e).as_str(), "");
    assert_eq!(entry(&ix, b.id).error, None);
    assert_eq!(fs::read(&md).unwrap(), b"---\nid: nonsense\n---\n");
}

#[test]
fn duplicate_id_in_two_clones_keeps_the_first() {
    let s = Scratch::new();
    let mut one = open(&s, &s.repo("one"));
    let mut two = open(&s, &s.repo("two"));
    let a = item(1, Status::Planned);
    one.create(&a, Millis(1)).unwrap();
    let mut copy = a.clone();
    copy.title = "second clone".into();
    two.create(&copy, Millis(1)).unwrap();
    two.create(&item(2, Status::Planned), Millis(1)).unwrap();

    let (ix, errs) = Index::scan(&[&one, &two]);
    assert_eq!(
        errs,
        vec![StoreError::DuplicateItem {
            id: a.id,
            repos: Box::new([0, 1]),
        }]
    );
    assert_eq!(ix.len(), 2);
    assert_eq!(&*entry(&ix, a.id).title, "item 1");

    // R14.5: a put or refresh from the second clone leaves the first repo's entry.
    let (mut ix, _) = Index::scan(&[&one, &two]);
    copy.title = "second saved".into();
    ix.put(&two, &copy);
    ix.refresh(&two, &[a.id]);
    assert_eq!(&*entry(&ix, a.id).title, "item 1");
}

#[test]
fn refresh_touches_only_listed_ids() {
    let s = Scratch::new();
    let mut repo = open(&s, &s.repo("r"));
    let (mut a, mut b, c) = (
        item(1, Status::Planned),
        item(2, Status::Planned),
        item(3, Status::Planned),
    );
    for it in [&a, &b, &c] {
        repo.create(it, Millis(1)).unwrap();
    }
    let mut ix = scan(&[&repo]);

    // After a save.
    a.title = "a saved".into();
    b.title = "b saved".into();
    repo.save(&a, Millis(2)).unwrap();
    repo.save(&b, Millis(2)).unwrap();
    ix.refresh(&repo, &[a.id]);
    assert_eq!(&*entry(&ix, a.id).title, "a saved");
    assert_eq!(
        (entry(&ix, a.id).rev, entry(&ix, a.id).wrote),
        (2, Millis(2))
    );
    assert_eq!(&*entry(&ix, b.id).title, "item 2");

    // After a merge: files land without `Repo::save` (merge apply writes them).
    let dir = repo.item_dir(b.id).unwrap();
    let mut buf = Vec::new();
    let (mut merged, mut p) = load_dir(&dir, &mut buf).unwrap();
    merged.title = "b merged".into();
    merged.status = Status::Specifying;
    let staging = s.root.join("staging");
    fs::create_dir_all(&staging).unwrap();
    save_dir(&dir, &merged, &mut p, &staging, Millis(3), &mut buf, None).unwrap();
    let gone: PathBuf = repo.item_dir(c.id).unwrap();
    fs::remove_dir_all(&gone).unwrap();
    ix.refresh(&repo, &[b.id]);
    let e = entry(&ix, b.id);
    assert_eq!((&*e.title, e.status), ("b merged", Status::Specifying));
    assert!(ix.index(c.id).is_some(), "c not listed: untouched");

    // A merge that deleted c.
    ix.refresh(&repo, &[c.id]);
    assert_eq!(ix.index(c.id), None);
    assert_eq!(ix.len(), 2);
    for id in [a.id, b.id] {
        assert_eq!(ix.get(ix.index(id).unwrap()).id, id);
    }
}

#[test]
fn put_needs_no_disk_read() {
    let s = Scratch::new();
    let mut repo = open(&s, &s.repo("r"));
    let mut a = item(1, Status::Planned);
    repo.create(&a, Millis(1)).unwrap();
    let mut ix = scan(&[&repo]);
    // Without the dir, any read would fail.
    fs::remove_dir_all(repo.item_dir(a.id).unwrap()).unwrap();
    a.title = "put".into();
    a.status = Status::InProgress;
    a.assignee = Assignee::Human;
    ix.put(&repo, &a);
    let e = entry(&ix, a.id);
    assert_eq!(
        (&*e.title, e.status, e.assignee),
        ("put", Status::InProgress, Who::Human)
    );
    assert_eq!((e.rev, e.wrote), (1, Millis(1)));

    let new = item(9, Status::Done);
    ix.put(&repo, &new);
    let e = entry(&ix, new.id);
    assert_eq!(
        (ix.name(u32::from(e.login)), e.seal),
        ("alice", SealState::Unchecked)
    );
    assert_eq!(ix.len(), 2);
}

/// P5's adapter (D14): `Board` over `Index` without a store -> rules edge.
struct IndexBoard<'a>(&'a Index, Matrix);

impl Board for IndexBoard<'_> {
    fn len(&self) -> u32 {
        self.0.len()
    }
    fn index(&self, id: ItemId) -> Option<u32> {
        self.0.index(id)
    }
    fn summary(&self, ix: u32) -> Summary {
        let e = self.0.get(ix);
        Summary {
            id: e.id,
            ty: e.ty,
            status: e.status,
            repo: *self.0.repo_key(e),
            counts_toward_cap: e.status.is_active()
                && !e.skips.is_all()
                && e.assignee != Who::Human,
        }
    }
    fn deps(&self, ix: u32) -> &[Dependency] {
        &self.0.get(ix).deps
    }
    fn running(&self, repo: &RepoKey) -> u16 {
        let n = (0..self.len())
            .filter(|&i| {
                let s = self.summary(i);
                s.repo == *repo && s.counts_toward_cap
            })
            .count();
        u16::try_from(n).unwrap()
    }
    fn matrix(&self) -> &Matrix {
        &self.1
    }
}

#[test]
fn board_adapter_matches_rules() {
    let s = Scratch::new();
    let mut repo = open(&s, &s.repo("r"));
    let mut items = Vec::new();
    for (n, st) in Status::ALL.into_iter().enumerate() {
        for v in 0..3u8 {
            let mut it = item(u8::try_from(n).unwrap() * 3 + v, st);
            match v {
                1 => it.assignee = Assignee::Human,
                2 => it.skips = Skips::ALL,
                _ => {}
            }
            if v == 0 && n > 0 {
                it.deps = vec![Dependency {
                    target: rules::id(0),
                    until: Until::Start,
                    added_at: Millis(1),
                }];
            }
            repo.create(&it, Millis(1)).unwrap();
            items.push(it);
        }
    }
    let ix = scan(&[&repo]);
    let board = IndexBoard(&ix, Matrix::placeholder());
    assert_eq!(board.len() as usize, items.len());
    let mut running = 0;
    for it in &items {
        let loaded = repo.load(it.id).unwrap();
        let i = board.index(it.id).unwrap();
        let sum = board.summary(i);
        assert_eq!(
            sum.counts_toward_cap,
            counts_toward_cap(&loaded),
            "{:?}",
            it.status
        );
        assert_eq!(
            (sum.id, sum.ty, sum.status, sum.repo),
            (loaded.id, loaded.ty, loaded.status, loaded.repo)
        );
        assert_eq!(board.deps(i), &loaded.deps[..]);
        running += u16::from(counts_toward_cap(&loaded));
    }
    assert!(running > 0);
    assert_eq!(board.running(&rules::repo()), running);
}
