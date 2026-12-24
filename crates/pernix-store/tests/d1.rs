//! D1 proof (R17): conflict rarity, automatic resolution and nothing lost, end to end over
//! scratch clones and local bare remotes. Crash recovery (R17.6) lives in `tests/crash.rs`.

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::{
    Channel, CommandKind, Item, ItemId, ItemType, MediaType, Millis, NewAttachment, NewPost, Op,
    SealCheck, Status,
};
use pernix_rules::{Applied, Ctx};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::{Rng, SEEDS, Scratch};

struct Push;
impl PushPolicy for Push {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        true
    }
}

fn open_as(s: &Scratch, path: &Path, login: &str, own: &[&str], now: i64) -> Repo {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path,
        login: Some(login),
        own_logins: own,
        policy: &Push,
        git: GitEnv {
            clear,
            set,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    let (repo, reports) = Repo::open(&o, Millis(now)).unwrap();
    assert!(reports.is_empty(), "{reports:?}");
    repo
}

fn open(s: &Scratch, path: &Path, now: i64) -> Repo {
    open_as(s, path, "alice", &[], now)
}

fn item_id(side: u8, n: u16) -> ItemId {
    let [hi, lo] = n.to_be_bytes();
    ItemId::from_raw([side, 0, 0, hi, lo])
}

fn item(id: ItemId, ty: ItemType, status: Status) -> Item {
    let mut i = rules::fixture(ty, status);
    i.id = id;
    i
}

/// Applies `kind` by the human under key `k` with fresh entropy, so minted ids differ per clone.
fn apply(it: &mut Item, k: &str, kind: CommandKind, rng: &mut Rng, now: i64) -> Applied {
    let board = rules::VecBoard::of(&[&*it]);
    let entropy: Vec<u8> = (0..40).map(|_| rng.next_u64() as u8).collect();
    let ctx = Ctx {
        now: Millis(now),
        entropy: &entropy,
        board: &board,
        cap: rules::CAP,
        channel: Channel::Unknown,
    };
    pernix_rules::apply(it, rules::cmd(k, kind), &rules::H, &ctx).unwrap()
}

fn edit_title(it: &mut Item, k: &str, rng: &mut Rng, now: i64) {
    let title = format!("title {k}").into();
    apply(it, k, CommandKind::EditTitle { title }, rng, now);
}

/// Loads, edits the title under key `k`, saves; records `k` as expected.
fn edit(repo: &mut Repo, id: ItemId, k: &str, rng: &mut Rng, now: i64, exp: &mut Expected) {
    let mut it = repo.load(id).unwrap();
    edit_title(&mut it, k, rng, now);
    repo.save(&it, Millis(now)).unwrap();
    record(repo, id, exp);
}

fn tip(s: &Scratch, dir: &Path, r: &str) -> Option<String> {
    let out = s.git(dir, &["rev-parse", "-q", "--verify", r]);
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap().trim().to_owned())
}

/// Repo `name` whose `origin` is `bare`, with `main` pushed.
fn with_origin(s: &Scratch, name: &str, bare: &Path) -> PathBuf {
    let main = s.repo(name);
    s.ok(&main, &["remote", "add", "origin", bare.to_str().unwrap()]);
    s.ok(&main, &["push", "-q", "origin", "main"]);
    main
}

fn bare(s: &Scratch) -> PathBuf {
    let b = s.bare("remote.git");
    s.ok(&b, &["config", "core.logAllRefUpdates", "always"]);
    b
}

/// Every file under `dir` as sorted (relative path, bytes).
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_string_lossy();
                out.push((rel.replace('\\', "/"), fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn lww_count(it: &Item) -> usize {
    it.history
        .as_slice()
        .iter()
        .filter(|e| matches!(e.op, Op::Lww(_)))
        .count()
}

/// (key, index within the key's group, op) per event: the stable identity of D5/D17.
fn identities(it: &Item) -> Vec<(String, usize, Op)> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    it.history
        .as_slice()
        .iter()
        .map(|e| {
            let k = e.key.to_string();
            let n = seen.entry(k.clone()).or_default();
            *n += 1;
            (k, *n - 1, e.op.clone())
        })
        .collect()
}

/// (path in item dir, line) per JSONL line each item must hold (every store write of every side).
type Expected = BTreeMap<ItemId, BTreeSet<(String, Vec<u8>)>>;

/// Every JSONL line under the item dir `dir`, keyed by its relative path.
fn jsonl_lines(dir: &Path) -> BTreeSet<(String, Vec<u8>)> {
    let mut out = BTreeSet::new();
    for (path, bytes) in files(dir)
        .into_iter()
        .filter(|(p, _)| p.ends_with(".jsonl"))
    {
        for l in bytes.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
            out.insert((path.clone(), l.to_vec()));
        }
    }
    out
}

/// Records `id`'s JSONL lines on `repo` after its writes as expected on every clone.
fn record(repo: &Repo, id: ItemId, exp: &mut Expected) {
    let lines = jsonl_lines(&repo.item_dir(id).unwrap());
    exp.entry(id).or_default().extend(lines);
}

/// Merge commits on the data branch: proves a merge ran.
fn merges(s: &Scratch, repo: &Repo) -> u32 {
    s.ok(
        repo.data_dir(),
        &["rev-list", "--merges", "--count", "pernix"],
    )
    .trim()
    .parse()
    .unwrap()
}

/// Design "D1 proof": clean status except allowed sealed foreign paths, no merge or rebase state,
/// no unmerged entry, no conflict marker, every expected write present, only expected reports.
fn assert_converged(
    s: &Scratch,
    repos: &mut [&mut Repo],
    exp: &Expected,
    allowed: &[&str],
    reports: &[StoreError],
    ok: &dyn Fn(&StoreError) -> bool,
) {
    for r in reports {
        assert!(ok(r), "unexpected report {r:?}");
    }
    for repo in repos.iter_mut() {
        let data = repo.data_dir().to_path_buf();
        let status = s.ok(&data, &["status", "--porcelain", "--untracked-files=all"]);
        for line in status.lines() {
            assert!(
                allowed.iter().any(|a| line[3..].starts_with(a)),
                "{}: foreign status {line:?}",
                data.display()
            );
        }
        for which in ["--git-dir", "--git-common-dir"] {
            let g = PathBuf::from(
                s.ok(&data, &["rev-parse", "--path-format=absolute", which])
                    .trim(),
            );
            for state in [
                "MERGE_HEAD",
                "rebase-merge",
                "rebase-apply",
                "CHERRY_PICK_HEAD",
            ] {
                assert!(!g.join(state).exists(), "{} has {state}", g.display());
            }
        }
        assert_eq!(s.ok(&data, &["ls-files", "-u"]), "");
        for (path, bytes) in files(&data) {
            assert!(
                !bytes.windows(7).any(|w| w == b"<<<<<<<"),
                "conflict marker in {path}"
            );
            if path.ends_with(".jsonl") && !path.contains("quarantine") {
                let lines: Vec<&[u8]> = bytes
                    .split(|&b| b == b'\n')
                    .filter(|l| !l.is_empty())
                    .collect();
                let set: BTreeSet<&[u8]> = lines.iter().copied().collect();
                assert_eq!(set.len(), lines.len(), "duplicate line in {path}");
            }
        }
        for (id, want) in exp {
            let have = jsonl_lines(&repo.item_dir(*id).unwrap());
            let missing: Vec<_> = want
                .difference(&have)
                .map(|(p, l)| format!("{p}: {}", String::from_utf8_lossy(l)))
                .collect();
            assert!(missing.is_empty(), "{id} lost lines {missing:?}");
        }
    }
}

fn no_reports(_: &StoreError) -> bool {
    false
}

/// Syncs until every clone's tip equals the remote's.
fn settle(
    s: &Scratch,
    bare: &Path,
    repos: &mut [&mut Repo],
    now: i64,
    reports: &mut Vec<StoreError>,
) {
    for round in 0..3 {
        for r in repos.iter_mut() {
            reports.extend(r.sync(Millis(now + round)).unwrap().reports);
        }
    }
    let remote = tip(s, bare, "pernix").unwrap();
    for r in repos.iter() {
        assert_eq!(tip(s, r.data_dir(), "pernix").as_ref(), Some(&remote));
    }
}

/// Remote ref log holds only fast-forwards (no force push, R11.3).
fn assert_ff_only(s: &Scratch, bare: &Path) {
    let log = s.ok(
        bare,
        &["reflog", "show", "--format=%H", "refs/heads/pernix"],
    );
    let shas: Vec<&str> = log.lines().collect();
    for pair in shas.windows(2) {
        let ff = s.git(bare, &["merge-base", "--is-ancestor", pair[1], pair[0]]);
        assert!(
            ff.status.success(),
            "{} -> {} is not a fast-forward",
            pair[1],
            pair[0]
        );
    }
}

/// R17.1: two clones, disjoint items, 200 shuffled rounds per seed: zero LWW.
#[test]
fn s01_disjoint_items_never_lww() {
    let mut total_lww = 0;
    let seeds = if std::env::var("PERNIX_TEST_ONE_SEED").as_deref() == Ok("1") {
        &SEEDS[..1]
    } else {
        &SEEDS[..]
    };
    for &seed in seeds {
        let s = Scratch::new();
        let bare = bare(&s);
        let a_main = with_origin(&s, "a", &bare);
        let mut a = open(&s, &a_main, 0);
        let mut rng = Rng(seed);
        let mut exp = Expected::new();
        let mut owned: [Vec<ItemId>; 2] = [vec![item_id(1, 0)], Vec::new()];
        a.create(
            &item(item_id(1, 0), ItemType::Spec, Status::Planned),
            Millis(1),
        )
        .unwrap();
        a.sync(Millis(2)).unwrap();
        let b_main = s.clone(&bare, "b");
        let mut b = open(&s, &b_main, 3);
        let mut reports = Vec::new();
        let mut now = 10;
        for round in 0..200u16 {
            now += 1 + rng.below(3_000) as i64;
            let side = rng.below(2) as usize;
            let repo = if side == 0 { &mut a } else { &mut b };
            let mine = &mut owned[side];
            match rng.below(6) {
                0 => {
                    let id = item_id(side as u8 + 1, round + 1);
                    repo.create(&item(id, ItemType::Task, Status::Planned), Millis(now))
                        .unwrap();
                    mine.push(id);
                }
                1 | 2 if !mine.is_empty() => {
                    let id = mine[rng.below(mine.len() as u64) as usize];
                    edit(
                        repo,
                        id,
                        &format!("s{side}-{round}"),
                        &mut rng,
                        now,
                        &mut exp,
                    );
                }
                3 => reports.extend(repo.commit(Millis(now)).unwrap().reports),
                4 => {
                    if let Some(job) = repo.fetch_job() {
                        reports.extend(repo.merge_fetched(job.run(), Millis(now)).unwrap().reports);
                    }
                }
                _ => {
                    if let Some(job) = repo.push_job() {
                        match repo.record_push(job.run(), Millis(now)) {
                            Ok(o) => reports.extend(o.reports),
                            Err(StoreError::PushRaced { .. }) => {}
                            Err(e) => panic!("{e:?}"),
                        }
                    }
                }
            }
        }
        settle(&s, &bare, &mut [&mut a, &mut b], now + 10, &mut reports);
        assert!(merges(&s, &a) > 0, "seed {seed}: no merge ran");
        let lww = reports
            .iter()
            .filter(|r| matches!(r, StoreError::Lww { .. }))
            .count();
        total_lww += lww;
        for id in owned.iter().flatten() {
            let (x, y) = (a.load(*id).unwrap(), b.load(*id).unwrap());
            total_lww += lww_count(&x) + lww_count(&y);
            assert_eq!(
                files(&a.item_dir(*id).unwrap()),
                files(&b.item_dir(*id).unwrap())
            );
        }
        assert_converged(&s, &mut [&mut a, &mut b], &exp, &[], &reports, &no_reports);
        assert_ff_only(&s, &bare);
    }
    println!("scenario 1: total LWW events {total_lww}");
    assert_eq!(total_lww, 0);
}

fn stage_attachment(repo: &mut Repo, body: &str) -> NewAttachment {
    let st = repo.stage(body.as_bytes(), &MediaType::Markdown).unwrap();
    NewAttachment {
        name: "notes.md".into(),
        media: MediaType::Markdown,
        size: st.size,
        hash: st.hash,
        lines: st.lines,
    }
}

/// Two clones of one remote with items `ids` created on A and adopted by B.
fn pair(s: &Scratch, bare: &Path, ids: &[ItemId]) -> (Repo, Repo, PathBuf) {
    let a_main = with_origin(s, "a", bare);
    let mut a = open(s, &a_main, 0);
    for id in ids {
        a.create(&item(*id, ItemType::Spec, Status::Planned), Millis(1))
            .unwrap();
    }
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(bare, "b");
    let b = open(s, &b_main, 3);
    (a, b, a_main)
}

/// B's two commands on `id`: a title edit and an attachment (keys `b1`, `b2`).
fn b_writes(
    b: &mut Repo,
    id: ItemId,
    rng: &mut Rng,
    now: i64,
    exp: &mut Expected,
) -> (Item, CommandKind) {
    let mut it = b.load(id).unwrap();
    let k1 = CommandKind::EditTitle {
        title: "b title".into(),
    };
    apply(&mut it, "b1", k1.clone(), rng, now);
    let att = stage_attachment(b, "from b\n");
    apply(&mut it, "b2", CommandKind::AddAttachment(att), rng, now);
    b.save(&it, Millis(now)).unwrap();
    record(b, id, exp);
    (it, k1)
}

fn a_writes(a: &mut Repo, id: ItemId, rng: &mut Rng, now: i64, exp: &mut Expected) {
    let mut it = a.load(id).unwrap();
    // Both sides add an attachment: concurrent lines in a non-history union file.
    let att = stage_attachment(a, "from a\n");
    apply(&mut it, "a1", CommandKind::AddAttachment(att), rng, now);
    edit_title(&mut it, "a2", rng, now);
    a.save(&it, Millis(now)).unwrap();
    record(a, id, exp);
}

fn is_lww(r: &StoreError) -> bool {
    matches!(r, StoreError::Lww { .. })
}

/// R17.2: same item edited on both clones between syncs; then the fast-forward side (D5, D17).
#[test]
fn s02_same_item_both_sides_one_lww_and_fast_forward_converges() {
    let s = Scratch::new();
    let bare = bare(&s);
    let ids = [item_id(1, 1), item_id(1, 2)];
    let (mut a, mut b, _) = pair(&s, &bare, &ids);
    let mut rng = Rng(SEEDS[0]);
    let mut exp = Expected::new();
    let mut reports = Vec::new();
    let mut b_cmds = Vec::new();
    for id in ids {
        b_cmds.push(b_writes(&mut b, id, &mut rng, 100, &mut exp));
        a_writes(&mut a, id, &mut rng, 200, &mut exp); // later `wrote`: A's unit wins
    }
    // B pushes first; A is the merging clone.
    reports.extend(b.sync(Millis(300)).unwrap().reports);
    let before: Vec<Item> = ids.iter().map(|id| b.load(*id).unwrap()).collect();
    let out = a.sync(Millis(400)).unwrap();
    assert_eq!(
        out.reports.iter().filter(|r| is_lww(r)).count(),
        ids.len(),
        "{out:?}"
    );
    reports.extend(out.reports);
    // B fast-forwards to A's merge.
    let job = b.fetch_job().unwrap();
    let ff = b.merge_fetched(job.run(), Millis(500)).unwrap();
    assert!(ff.reports.is_empty(), "{ff:?}");
    assert_eq!(tip(&s, b.data_dir(), "pernix"), tip(&s, &bare, "pernix"));
    for (n, id) in ids.iter().enumerate() {
        assert_eq!(
            files(&a.item_dir(*id).unwrap()),
            files(&b.item_dir(*id).unwrap())
        );
        let (ia, mut ib) = (a.load(*id).unwrap(), b.load(*id).unwrap());
        assert_eq!(lww_count(&ia), 1);
        assert_eq!(lww_count(&ib), 1);
        assert_eq!(ib.title.as_ref(), "title a2");
        // D5: B's own events moved back by A's two new events; identities unchanged.
        let old = &before[n];
        for e in old
            .history
            .as_slice()
            .iter()
            .filter(|e| e.key.to_string().starts_with('b'))
        {
            let now = ib
                .history
                .as_slice()
                .iter()
                .find(|x| x.key == e.key && x.op == e.op)
                .unwrap();
            assert_eq!(now.seq, e.seq + 2, "{}", e.key);
        }
        let after = identities(&ib);
        for ident in identities(old) {
            assert!(after.contains(&ident), "identity {ident:?} changed");
        }
        // Replay of B's command by its idem key: no new event.
        let len = ib.history.len();
        let (_, k1) = b_cmds[n].clone();
        let r = apply(&mut ib, "b1", k1, &mut rng, 600);
        assert!(r.replayed);
        assert_eq!(ib.history.len(), len);
    }
    assert_converged(&s, &mut [&mut a, &mut b], &exp, &[], &reports, &is_lww);
}

/// R17.2 criss-cross: both clones merge before either pushes; one more round converges.
#[test]
fn s02_criss_cross_converges_byte_identical() {
    let s = Scratch::new();
    let bare = bare(&s);
    let side = s.bare("side.git");
    let id = item_id(1, 1);
    let (mut a, mut b, a_main) = pair(&s, &bare, &[id]);
    let mut rng = Rng(SEEDS[1]);
    let mut exp = Expected::new();
    let mut reports = Vec::new();
    b_writes(&mut b, id, &mut rng, 100, &mut exp);
    a_writes(&mut a, id, &mut rng, 200, &mut exp);
    a.commit(Millis(210)).unwrap();
    b.commit(Millis(210)).unwrap();
    // B's commit reaches A through a side remote; A's commit reaches B through origin.
    s.ok(
        b.data_dir(),
        &["push", "-q", side.to_str().unwrap(), "pernix:pernix"],
    );
    let push = a.push_job().unwrap();
    a.record_push(push.run(), Millis(220)).unwrap();
    s.ok(
        &a_main,
        &["remote", "set-url", "origin", side.to_str().unwrap()],
    );
    let job = a.fetch_job().unwrap();
    reports.extend(a.merge_fetched(job.run(), Millis(230)).unwrap().reports);
    s.ok(
        &a_main,
        &["remote", "set-url", "origin", bare.to_str().unwrap()],
    );
    let job = b.fetch_job().unwrap();
    reports.extend(b.merge_fetched(job.run(), Millis(240)).unwrap().reports);
    // Two merges with the same parents: criss-cross.
    let parents = |r: &Repo| s.ok(r.data_dir(), &["rev-list", "--parents", "-n1", "pernix"]);
    assert_eq!(parents(&a).split(' ').count(), 3);
    assert_eq!(parents(&b).split(' ').count(), 3);
    assert_ne!(
        tip(&s, a.data_dir(), "pernix"),
        tip(&s, b.data_dir(), "pernix")
    );
    settle(&s, &bare, &mut [&mut a, &mut b], 300, &mut reports);
    assert_eq!(
        files(&a.item_dir(id).unwrap()),
        files(&b.item_dir(id).unwrap())
    );
    assert_eq!(lww_count(&a.load(id).unwrap()), 1);
    assert_converged(&s, &mut [&mut a, &mut b], &exp, &[], &reports, &is_lww);
    assert_ff_only(&s, &bare);
}

/// R17.3: A finishes the item, B edits it concurrently: A's sealed dir wins byte for byte.
#[test]
fn s03_late_edits_for_sealed_item_go_to_quarantine() {
    let s = Scratch::new();
    let bare = bare(&s);
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, 0);
    let id = item_id(1, 1);
    a.create(&item(id, ItemType::Task, Status::InProgress), Millis(1))
        .unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open(&s, &b_main, 3);
    let mut rng = Rng(SEEDS[2]);

    let mut done = a.load(id).unwrap();
    done.status = Status::Done;
    done.status_since = Millis(100);
    a.save(&done, Millis(100)).unwrap();
    a.sync(Millis(110)).unwrap();
    let sealed = files(&a.item_dir(id).unwrap());

    let mut it = b.load(id).unwrap();
    edit_title(&mut it, "late-title", &mut rng, 120);
    let post = NewPost {
        body: "late post".into(),
        needs_reply: false,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    };
    apply(
        &mut it,
        "late-post",
        CommandKind::OpenThread(post),
        &mut rng,
        120,
    );
    let att = stage_attachment(&mut b, "late attachment\n");
    apply(
        &mut it,
        "late-att",
        CommandKind::AddAttachment(att),
        &mut rng,
        120,
    );
    it.assignments[0].last_pushed = Some(rules::sha(9));
    b.save(&it, Millis(120)).unwrap();

    let mut reports = Vec::new();
    let out = b.sync(Millis(130)).unwrap();
    assert!(
        out.reports
            .iter()
            .any(|r| matches!(r, StoreError::LateForSealed { item, .. } if *item == id)),
        "{out:?}"
    );
    reports.extend(out.reports);
    settle(&s, &bare, &mut [&mut a, &mut b], 200, &mut reports);
    for r in [&a, &b] {
        assert_eq!(files(&r.item_dir(id).unwrap()), sealed);
        assert_eq!(r.seal_check(id, Millis(300)).unwrap().0, SealCheck::Match);
        // B's bytes are kept in quarantine on both clones.
        let q = r.data_dir().join("alice").join("quarantine");
        let kept: Vec<u8> = files(&q).into_iter().flat_map(|(_, b)| b).collect();
        let pushed = rules::sha(9).to_string();
        for k in ["late-title", "late-post", "late-att", pushed.as_str()] {
            assert!(
                kept.windows(k.len()).any(|w| w == k.as_bytes()),
                "{k} not quarantined"
            );
        }
        let manifest = fs::read_to_string(r.data_dir().join("alice/quarantine.jsonl")).unwrap();
        assert!(manifest.contains("late-for-sealed") && manifest.contains(&id.to_string()));
    }
    let late = |e: &StoreError| matches!(e, StoreError::LateForSealed { .. });
    assert_converged(
        &s,
        &mut [&mut a, &mut b],
        &Expected::new(),
        &[],
        &reports,
        &late,
    );
    assert_eq!(
        b.save(&it, Millis(400)),
        Err(StoreError::Sealed { item: id })
    );
}

/// R17.4: two independent bootstraps of one remote, then sync.
#[test]
fn s04_independent_bootstraps_merge() {
    let s = Scratch::new();
    let bare = bare(&s);
    let a_main = with_origin(&s, "a", &bare);
    let b_main = s.repo("b");
    s.ok(
        &b_main,
        &["remote", "add", "origin", bare.to_str().unwrap()],
    );
    let mut a = open(&s, &a_main, 0);
    let mut b = open(&s, &b_main, 0); // own data branch, nothing fetched yet
    let (x, y) = (item_id(1, 1), item_id(2, 1));
    a.create(&item(x, ItemType::Spec, Status::Planned), Millis(1))
        .unwrap();
    b.create(&item(y, ItemType::Task, Status::Planned), Millis(1))
        .unwrap();
    let mut reports = Vec::new();
    reports.extend(a.sync(Millis(10)).unwrap().reports);
    reports.extend(b.sync(Millis(20)).unwrap().reports);
    settle(&s, &bare, &mut [&mut a, &mut b], 30, &mut reports);
    let exp = Expected::new(); // whole items compared below
    for r in [&mut a, &mut b] {
        assert_eq!(r.load(x).unwrap(), item(x, ItemType::Spec, Status::Planned));
        assert_eq!(r.load(y).unwrap(), item(y, ItemType::Task, Status::Planned));
    }
    assert_eq!(files(a.data_dir()), files(b.data_dir()));
    assert_converged(&s, &mut [&mut a, &mut b], &exp, &[], &reports, &no_reports);
    assert_ff_only(&s, &bare);
}

/// R17.5: main + 8 linked worktrees with feature branches and everyday git around the store.
#[test]
fn s05_linked_worktrees_and_everyday_git() {
    let s = Scratch::new();
    let main = s.repo("m");
    let mut trees = vec![main.clone()];
    for i in 0..8 {
        let w = s.root.join(format!("w{i}"));
        s.ok(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                &format!("f{i}"),
                w.to_str().unwrap(),
            ],
        );
        trees.push(w);
    }
    let mut repo = open(&s, &trees[3], 0);
    let id = item_id(1, 1);
    repo.create(&item(id, ItemType::Spec, Status::Planned), Millis(1))
        .unwrap();
    repo.commit(Millis(1)).unwrap();
    let mut rng = Rng(SEEDS[0]);
    let mut exp = Expected::new();
    let mut reports = Vec::new();
    let mut extra = Vec::new();
    let mut now = 10;
    for round in 0..60 {
        now += 100;
        let t = trees[rng.below(trees.len() as u64) as usize].clone();
        match rng.below(9) {
            0 => {
                fs::write(t.join(format!("f{round}.txt")), "x\n").unwrap();
                s.ok(&t, &["add", "-A"]);
                s.ok(&t, &["commit", "-q", "-m", "work"]);
            }
            1 if t != main => {
                s.ok(&t, &["checkout", "-q", "-b", &format!("b{round}")]);
            }
            2 => {
                let w = s.root.join(format!("x{round}"));
                s.ok(
                    &main,
                    &[
                        "worktree",
                        "add",
                        "-q",
                        "-b",
                        &format!("x{round}"),
                        w.to_str().unwrap(),
                    ],
                );
                extra.push(w);
            }
            3 if !extra.is_empty() => {
                let w = extra.remove(0);
                s.ok(
                    &main,
                    &["worktree", "remove", "--force", w.to_str().unwrap()],
                );
            }
            4 => {
                s.ok(&t, &["worktree", "prune"]);
                s.ok(&t, &["status", "--porcelain"]);
            }
            5 => {
                fs::write(t.join("untracked.txt"), "u\n").unwrap();
                s.ok(&t, &["stash", "push", "-q", "-u"]);
                s.ok(&t, &["stash", "drop", "-q"]);
            }
            6 => {
                fs::write(t.join("junk.txt"), "j\n").unwrap();
                s.ok(&t, &["clean", "-q", "-fdx"]);
            }
            _ => {
                edit(&mut repo, id, &format!("k{round}"), &mut rng, now, &mut exp);
                reports.extend(repo.commit(Millis(now)).unwrap().reports);
            }
        }
    }
    // A ref lock held by another git: the store reports busy, then succeeds.
    let lock = main.join(".git/refs/heads/pernix.lock");
    fs::write(&lock, "").unwrap();
    edit(&mut repo, id, "locked", &mut rng, now + 1, &mut exp);
    match repo.commit(Millis(now + 1)) {
        Ok(o) => reports.extend(o.reports),
        Err(StoreError::GitBusy { .. }) => {}
        Err(e) => panic!("{e:?}"),
    }
    fs::remove_file(&lock).unwrap();
    reports.extend(repo.commit(Millis(now + 2)).unwrap().reports);
    assert_eq!(repo.due().commit, None);
    let refs = s.ok(
        &main,
        &["for-each-ref", "--format=%(refname)", "refs/heads"],
    );
    for r in refs.lines().filter(|r| *r != "refs/heads/pernix") {
        let tracked = s.ok(&main, &["ls-tree", "-r", "--name-only", r]);
        assert!(
            !tracked.lines().any(|p| p.starts_with(".pernix")),
            "{r} tracks .pernix"
        );
    }
    assert_converged(&s, &mut [&mut repo], &exp, &[], &reports, &no_reports);
}

/// R17.7: remote ahead, diverged, one injected race; no force push.
#[test]
fn s07_remote_ahead_diverged_and_race() {
    let s = Scratch::new();
    let bare = bare(&s);
    let (x, y, z) = (item_id(1, 1), item_id(2, 1), item_id(1, 2));
    let (mut a, mut b, _) = pair(&s, &bare, &[x]);
    let mut rng = Rng(SEEDS[1]);
    let mut exp = Expected::new();
    let mut reports = Vec::new();
    // Remote ahead: B pushes, A has nothing local.
    b.create(&item(y, ItemType::Task, Status::Planned), Millis(10))
        .unwrap();
    b.sync(Millis(20)).unwrap();
    let out = a.sync(Millis(30)).unwrap();
    assert_eq!(out.changed, vec![y]);
    assert_eq!(tip(&s, a.data_dir(), "pernix"), tip(&s, &bare, "pernix"));
    // Diverged: both write, B pushes first.
    edit(&mut a, x, "a-x", &mut rng, 40, &mut exp);
    edit(&mut b, y, "b-y", &mut rng, 40, &mut exp);
    reports.extend(b.sync(Millis(50)).unwrap().reports);
    reports.extend(a.sync(Millis(60)).unwrap().reports);
    // Race: B pushes between A's fetch and A's push.
    a.create(&item(z, ItemType::Task, Status::Planned), Millis(70))
        .unwrap();
    edit(&mut b, y, "b-y2", &mut rng, 70, &mut exp);
    a.commit(Millis(80)).unwrap();
    let job = a.fetch_job().unwrap();
    reports.extend(a.merge_fetched(job.run(), Millis(80)).unwrap().reports);
    reports.extend(b.sync(Millis(85)).unwrap().reports);
    let push = a.push_job().unwrap();
    assert_eq!(
        a.record_push(push.run(), Millis(90)),
        Err(StoreError::PushRaced { tries: 1 })
    );
    settle(&s, &bare, &mut [&mut a, &mut b], 100, &mut reports);
    assert_converged(&s, &mut [&mut a, &mut b], &exp, &[], &reports, &no_reports);
    assert_ff_only(&s, &bare);
}

fn hash_object(s: &Scratch, dir: &Path, bytes: &[u8]) -> String {
    let tmp = s.root.join("hash-me");
    fs::write(&tmp, bytes).unwrap();
    s.ok(dir, &["hash-object", tmp.to_str().unwrap()])
        .trim()
        .to_owned()
}

/// Item `id` with one markdown attachment, committed and pushed.
fn with_attachment(a: &mut Repo, id: ItemId, rng: &mut Rng) {
    a.create(&item(id, ItemType::Spec, Status::Planned), Millis(1))
        .unwrap();
    let mut it = a.load(id).unwrap();
    let att = stage_attachment(a, "attached\n");
    apply(&mut it, "att", CommandKind::AddAttachment(att), rng, 2);
    a.save(&it, Millis(2)).unwrap();
    a.sync(Millis(3)).unwrap();
}

/// The item's `.md` attachment path.
fn attachment_path(dir: &Path) -> PathBuf {
    fs::read_dir(dir.join("attachments"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
}

/// R17.8: hand edits, truncation and garbage, locally and through a foreign commit.
#[test]
fn s08_hand_edits_and_foreign_commits_lose_nothing() {
    let s = Scratch::new();
    let bare = bare(&s);
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open(&s, &a_main, 0);
    let mut rng = Rng(SEEDS[2]);
    let (x, y) = (item_id(1, 1), item_id(1, 2));
    with_attachment(&mut a, x, &mut rng);
    a.create(&item(y, ItemType::Task, Status::Planned), Millis(4))
        .unwrap();
    a.sync(Millis(5)).unwrap();
    let good = a.load(x).unwrap();
    let dir = a.item_dir(x).unwrap();
    let mut reports = Vec::new();

    // Locally: garbage item.md, truncated history, garbage attachment.
    let hist = fs::read(dir.join("history.jsonl")).unwrap();
    let edits: [(PathBuf, Vec<u8>); 3] = [
        (dir.join("item.md"), b"garbage\x00\xff".to_vec()),
        (dir.join("history.jsonl"), hist[..hist.len() - 7].to_vec()),
        (attachment_path(&dir), b"not the attachment".to_vec()),
    ];
    let mut oids = Vec::new();
    for (p, bytes) in &edits {
        fs::write(p, bytes).unwrap();
        oids.push(hash_object(&s, a.data_dir(), bytes));
    }
    let mut exp = Expected::new();
    edit(&mut a, y, "y1", &mut rng, 10, &mut exp);
    let out = a.commit(Millis(10)).unwrap();
    let local = out
        .reports
        .iter()
        .filter(|r| matches!(r, StoreError::ForeignEdit { item: Some(i), paths, .. } if *i == x && paths.len() == 3))
        .count();
    assert_eq!(local, 1, "{out:?}");
    reports.extend(out.reports);
    assert_eq!(a.load(x).unwrap(), good);
    a.sync(Millis(20)).unwrap();

    // Through the remote: a plain git clone commits garbage without the store trailer.
    let f = s.clone(&bare, "f");
    s.ok(&f, &["checkout", "-q", "pernix"]);
    let rel = dir
        .strip_prefix(a.data_dir())
        .unwrap()
        .to_str()
        .unwrap()
        .replace('\\', "/");
    let fdir = f.join(&rel);
    let fhist = fs::read(fdir.join("history.jsonl")).unwrap();
    fs::write(fdir.join("item.md"), "---\ntitle: [\n").unwrap();
    fs::write(fdir.join("history.jsonl"), &fhist[..fhist.len() - 3]).unwrap();
    fs::write(attachment_path(&fdir), "foreign bytes").unwrap();
    oids.push(hash_object(&s, a.data_dir(), b"foreign bytes"));
    s.ok(&f, &["commit", "-q", "-am", "hand edit"]);
    s.ok(&f, &["push", "-q", "origin", "pernix"]);
    let sha = s.ok(&f, &["rev-parse", "HEAD"]).trim().to_owned();
    for p in ["item.md", "history.jsonl"] {
        oids.push(
            s.ok(&f, &["rev-parse", &format!("HEAD:{rel}/{p}")])
                .trim()
                .to_owned(),
        );
    }
    let out = a.sync(Millis(30)).unwrap();
    assert!(
        out.reports
            .iter()
            .any(|r| matches!(r, StoreError::ForeignCommit { sha: c, .. } if c.to_string() == sha)),
        "{out:?}"
    );
    reports.extend(out.reports);
    assert!(matches!(a.load(x), Err(StoreError::Corrupt { .. })));
    // Every version stays reachable.
    for oid in &oids {
        assert!(
            s.git(a.data_dir(), &["cat-file", "-e", oid])
                .status
                .success(),
            "{oid} lost"
        );
    }
    let ok = |r: &StoreError| {
        matches!(
            r,
            StoreError::ForeignEdit { .. } | StoreError::ForeignCommit { .. }
        )
    };
    assert_converged(&s, &mut [&mut a], &exp, &[], &reports, &ok);
}

/// R17.9: tampering with a sealed item is `Mismatch` and the dir is left as found.
#[test]
fn s09_sealed_item_tamper_is_mismatch_and_untouched() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut a = open(&s, &main, 0);
    let (x, y) = (item_id(1, 1), item_id(1, 2));
    let mut rng = Rng(SEEDS[0]);
    let mut done = item(x, ItemType::Task, Status::Planned);
    edit_title(&mut done, "before-seal", &mut rng, 1);
    done.status = Status::Done;
    a.create(&done, Millis(1)).unwrap();
    a.create(&item(y, ItemType::Task, Status::Planned), Millis(1))
        .unwrap();
    a.commit(Millis(2)).unwrap();
    assert_eq!(a.seal_check(x, Millis(3)).unwrap().0, SealCheck::Match);
    let dir = a.item_dir(x).unwrap();
    let rel = dir
        .strip_prefix(a.data_dir())
        .unwrap()
        .to_str()
        .unwrap()
        .replace('\\', "/");
    let mut h = fs::read(dir.join("history.jsonl")).unwrap();
    h.extend_from_slice(b"{\"hand\":1}\n");
    fs::write(dir.join("history.jsonl"), h).unwrap();
    fs::write(dir.join("extra.txt"), "added").unwrap();
    let gone = files(&dir)
        .into_iter()
        .map(|(p, _)| p)
        .find(|p| !["seal", "item.md", "history.jsonl", "extra.txt"].contains(&p.as_str()))
        .unwrap();
    fs::remove_file(dir.join(gone)).unwrap();
    let tampered = files(&dir);
    assert_eq!(a.seal_check(x, Millis(4)).unwrap().0, SealCheck::Mismatch);
    let mut exp = Expected::new();
    edit(&mut a, y, "y1", &mut rng, 5, &mut exp);
    let out = a.commit(Millis(5)).unwrap();
    assert_eq!(out.reports, vec![StoreError::Tampered { item: x }]);
    assert_eq!(files(&dir), tampered);
    assert_eq!(a.seal_check(x, Millis(6)).unwrap().0, SealCheck::Mismatch);
    let mut it = item(x, ItemType::Task, Status::Done);
    it.title = "rewrite".into();
    assert_eq!(a.save(&it, Millis(7)), Err(StoreError::Sealed { item: x }));
    let ok = |r: &StoreError| matches!(r, StoreError::Tampered { .. });
    assert_converged(&s, &mut [&mut a], &exp, &[&rel], &out.reports, &ok);
}

/// R17.10: two logins on one remote never LWW.
#[test]
fn s10_two_logins_one_remote_never_lww() {
    let s = Scratch::new();
    let bare = bare(&s);
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open_as(&s, &a_main, "alice", &[], 0);
    a.create(
        &item(item_id(1, 0), ItemType::Spec, Status::Planned),
        Millis(1),
    )
    .unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open_as(&s, &b_main, "bob", &[], 3);
    let mut rng = Rng(SEEDS[1]);
    let mut exp = Expected::new();
    let mut reports = Vec::new();
    let mut owned: [Vec<ItemId>; 2] = [vec![item_id(1, 0)], Vec::new()];
    for round in 0..40u16 {
        let now = 10 + i64::from(round) * 100;
        let side = rng.below(2) as usize;
        let repo = if side == 0 { &mut a } else { &mut b };
        if owned[side].is_empty() || rng.below(3) == 0 {
            let id = item_id(side as u8 + 1, round + 1);
            repo.create(&item(id, ItemType::Task, Status::Planned), Millis(now))
                .unwrap();
            owned[side].push(id);
        } else {
            let id = owned[side][rng.below(owned[side].len() as u64) as usize];
            edit(
                repo,
                id,
                &format!("l{side}-{round}"),
                &mut rng,
                now,
                &mut exp,
            );
        }
        if rng.below(2) == 0 {
            match repo.sync(Millis(now + 50)) {
                Ok(o) => reports.extend(o.reports),
                Err(StoreError::PushRaced { .. }) => {}
                Err(e) => panic!("{e:?}"),
            }
        }
    }
    settle(&s, &bare, &mut [&mut a, &mut b], 10_000, &mut reports);
    assert!(merges(&s, &a) > 0, "no merge ran");
    for (side, login) in [(0, "alice"), (1, "bob")] {
        for id in &owned[side] {
            for r in [&mut a, &mut b] {
                assert!(
                    r.item_dir(*id)
                        .unwrap()
                        .starts_with(r.data_dir().join(login))
                );
                assert_eq!(lww_count(&r.load(*id).unwrap()), 0);
            }
        }
    }
    assert_converged(&s, &mut [&mut a, &mut b], &exp, &[], &reports, &no_reports);
}

/// R17.11: two own logins edit one item: it stays in the creator's dir, one LWW; an outside
/// login is `NotOwnItem`.
#[test]
fn s11_own_logins_share_items_outside_login_read_only() {
    let s = Scratch::new();
    let bare = bare(&s);
    let own = ["alice", "al2"];
    let a_main = with_origin(&s, "a", &bare);
    let mut a = open_as(&s, &a_main, "alice", &own, 0);
    let id = item_id(1, 1);
    a.create(&item(id, ItemType::Spec, Status::Planned), Millis(1))
        .unwrap();
    a.sync(Millis(2)).unwrap();
    let b_main = s.clone(&bare, "b");
    let mut b = open_as(&s, &b_main, "al2", &own, 3);
    let mut rng = Rng(SEEDS[2]);
    let mut exp = Expected::new();
    let mut reports = Vec::new();
    edit(&mut b, id, "al2-edit", &mut rng, 10, &mut exp);
    edit(&mut a, id, "alice-edit", &mut rng, 20, &mut exp);
    reports.extend(b.sync(Millis(30)).unwrap().reports);
    reports.extend(a.sync(Millis(40)).unwrap().reports);
    settle(&s, &bare, &mut [&mut a, &mut b], 50, &mut reports);
    assert_eq!(reports.iter().filter(|r| is_lww(r)).count(), 1);
    for r in [&mut a, &mut b] {
        assert!(
            r.item_dir(id)
                .unwrap()
                .starts_with(r.data_dir().join("alice"))
        );
        assert!(!r.data_dir().join("al2/items").join(id.to_string()).exists());
        assert_eq!(lww_count(&r.load(id).unwrap()), 1);
    }
    assert_converged(&s, &mut [&mut a, &mut b], &exp, &[], &reports, &is_lww);

    let c_main = s.clone(&bare, "c");
    let mut c = open_as(&s, &c_main, "carol", &[], 60);
    c.sync(Millis(61)).unwrap();
    let mut it = c.load(id).unwrap();
    it.title = "carol".into();
    assert_eq!(
        c.save(&it, Millis(62)),
        Err(StoreError::NotOwnItem {
            login: "alice".into()
        })
    );
}

/// F2: a hand edit of a JSONL file is quarantined and the store lines restored before an append.
#[test]
fn hand_edit_of_jsonl_before_append_is_quarantined() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&s, &main, 0);
    let mut rng = Rng(SEEDS[0]);
    let id = item_id(1, 1);
    repo.create(&item(id, ItemType::Spec, Status::Planned), Millis(1))
        .unwrap();
    let mut it = repo.load(id).unwrap();
    edit_title(&mut it, "k1", &mut rng, 10);
    repo.save(&it, Millis(10)).unwrap();
    repo.commit(Millis(20)).unwrap();
    let hist = repo.item_dir(id).unwrap().join("history.jsonl");
    let store = fs::read_to_string(&hist).unwrap();
    let mut lines: Vec<&str> = store.lines().collect();
    lines.pop();
    let hand = format!("{}\n{{\"foreign\":1}}\n", lines.join("\n"));
    fs::write(&hist, &hand).unwrap();
    edit_title(&mut it, "k2", &mut rng, 30);
    repo.save(&it, Millis(30)).unwrap();
    let out = repo.commit(Millis(40)).unwrap();
    assert!(
        out.reports.iter().any(|r| matches!(r, StoreError::ForeignEdit { item: Some(i), paths, .. } if *i == id && paths.iter().any(|p| p.ends_with("history.jsonl")))),
        "{:?}",
        out.reports
    );
    let committed = fs::read_to_string(&hist).unwrap();
    assert!(committed.starts_with(&store), "store lines kept");
    assert!(!committed.contains("foreign"));
    assert_eq!(repo.load(id).unwrap(), it);
    let manifest = fs::read_to_string(repo.data_dir().join("alice/quarantine.jsonl")).unwrap();
    assert!(manifest.contains("history.jsonl"));
}
