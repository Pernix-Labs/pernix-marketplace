//! R4 store side: seal source, tampered paths, show changes and restore (DS6-DS9).

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

use pernix_model::wire::{SealChange, SealPathView};
use pernix_model::{Item, ItemType, Millis, SealCheck, Status};
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts, StoreError};
use support::testutil::Scratch;

struct Never;
impl PushPolicy for Never {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        false
    }
}

fn open(s: &Scratch, path: &Path, now: i64) -> Repo {
    let (clear, set) = s.env();
    let o = RepoOpts {
        path,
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
    Repo::open(&o, Millis(now)).unwrap().0
}

fn item(n: u8, status: Status) -> Item {
    let mut i = rules::fixture(ItemType::OneOff, status);
    i.id = rules::id(n);
    i
}

/// A clone with sealed item 1 and open item 2, committed; the repo is closed so raw git may
/// commit on the data branch. Returns (scratch, main checkout, data dir, item 1 rel dir).
fn setup() -> (Scratch, PathBuf, PathBuf, String) {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut a = open(&s, &main, 0);
    a.create(&item(1, Status::Done), Millis(1)).unwrap();
    a.create(&item(2, Status::Planned), Millis(1)).unwrap();
    a.commit(Millis(2)).unwrap();
    assert_eq!(
        a.seal_check(rules::id(1), Millis(3)).unwrap().0,
        SealCheck::Match
    );
    let data = a.data_dir().to_path_buf();
    let rel = format!("alice/items/{}", rules::id(1));
    (s, main, data, rel)
}

/// Every file of the data worktree as (path, bytes), `.git` excluded.
fn files(data: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p == root.join(".git") {
                continue;
            }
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
    walk(data, data, &mut out);
    out.sort();
    out
}

/// A foreign commit on the data branch: `item.md` changed, `state.json` removed,
/// `notes.txt` added. Returns its sha.
fn tamper(s: &Scratch, data: &Path, rel: &str) -> String {
    let dir = data.join(rel);
    let mut md = fs::read(dir.join("item.md")).unwrap();
    md.extend_from_slice(b"\nhand\n");
    fs::write(dir.join("item.md"), md).unwrap();
    fs::remove_file(dir.join("state.json")).unwrap();
    fs::write(dir.join("notes.txt"), "note\n").unwrap();
    commit_all(s, data, rel, "tamper")
}

fn commit_all(s: &Scratch, data: &Path, rel: &str, msg: &str) -> String {
    s.ok(data, &["add", "-A", "--", rel]);
    s.ok(data, &["commit", "-q", "-m", msg]);
    s.ok(data, &["rev-parse", "HEAD"]).trim().to_owned()
}

fn view(path: &str, change: SealChange) -> SealPathView<'static> {
    SealPathView {
        path: path.to_owned().into(),
        change,
    }
}

#[test]
fn paths_and_diff_table() {
    let (s, main, data, rel) = setup();
    let dir = data.join(&rel);
    tamper(&s, &data, &rel);
    fs::write(dir.join("bin.dat"), b"a\0b").unwrap();
    fs::write(dir.join("big.txt"), "x".repeat(70 * 1024)).unwrap();
    // Quoted by git under the default core.quotePath (R4.2).
    fs::write(dir.join("na\u{ef}ve.txt"), "caf\u{e9}\n").unwrap();
    // 9 text files of ~60 KiB: their diffs pass the 512 KiB total.
    let line = format!("{}\n", "y".repeat(63));
    for n in 0..9 {
        fs::write(dir.join(format!("zz_{n}.txt")), line.repeat(960)).unwrap();
    }
    commit_all(&s, &data, &rel, "more");
    fs::write(dir.join("loose.txt"), "a\nb\n").unwrap(); // untracked
    let a = open(&s, &main, 10);
    let id = rules::id(1);
    assert_eq!(a.seal_check(id, Millis(11)).unwrap().0, SealCheck::Mismatch);

    let mut want = vec![
        view("big.txt", SealChange::Added),
        view("bin.dat", SealChange::Added),
        view("item.md", SealChange::Changed),
        view("loose.txt", SealChange::Added),
        view("na\u{ef}ve.txt", SealChange::Added),
        view("notes.txt", SealChange::Added),
        view("state.json", SealChange::Removed),
    ];
    want.extend((0..9).map(|n| view(&format!("zz_{n}.txt"), SealChange::Added)));
    assert_eq!(a.seal_paths(id).unwrap(), want);

    let ch = a.seal_changes(id).unwrap();
    assert_eq!(ch.item, id);
    let names: Vec<&str> = ch.paths.iter().map(|p| &*p.path).collect();
    assert_eq!(names, want.iter().map(|w| &*w.path).collect::<Vec<_>>());
    let by = |n: &str| ch.paths.iter().find(|p| &*p.path == n).unwrap();

    let big = by("big.txt");
    assert_eq!((big.text.as_deref(), big.sealed.as_ref()), (None, None));
    assert_eq!(big.current.as_ref().unwrap().size, 70 * 1024);
    let bin = by("bin.dat");
    assert_eq!(bin.text, None);
    assert_eq!(bin.current.as_ref().unwrap().size, 3);
    let hist = by("state.json");
    let t = hist.text.as_deref().unwrap();
    assert!(
        t.starts_with("diff --git a/state.json b/state.json\n"),
        "{t}"
    );
    assert!(t.contains("deleted file") && t.contains("\n-"), "{t}");
    assert!(hist.sealed.is_some() && hist.current.is_none());
    let md = by("item.md").text.as_deref().unwrap();
    assert!(md.contains("\n+hand\n") && !md.contains(&rel), "{md}");
    assert_eq!(
        by("loose.txt").text.as_deref(),
        Some("--- /dev/null\n+++ b/loose.txt\n@@ -0,0 +1,2 @@\n+a\n+b\n")
    );
    let uni = by("na\u{ef}ve.txt").text.as_deref().unwrap();
    assert!(
        uni.starts_with("diff --git a/na\u{ef}ve.txt b/na\u{ef}ve.txt\n")
            && uni.contains("+caf\u{e9}\n"),
        "{uni}"
    );
    let notes = by("notes.txt").text.as_deref().unwrap();
    assert!(
        notes.contains("new file mode") && notes.contains("+note\n"),
        "{notes}"
    );
    // Total cap: early paths keep text, the rest are truncated without text.
    assert!(by("zz_0.txt").text.is_some() && !by("zz_0.txt").truncated);
    let last = by("zz_8.txt");
    assert!(last.truncated && last.text.is_none());
    let cut = ch.paths.iter().position(|p| p.truncated).unwrap();
    assert!(
        ch.paths[cut..]
            .iter()
            .all(|p| p.truncated && p.text.is_none())
    );
    let total: usize = ch
        .paths
        .iter()
        .filter_map(|p| p.text.as_ref())
        .map(String::len)
        .sum();
    assert!(total <= 512 * 1024, "{total}");
}

#[test]
fn restore_refusals() {
    let id = rules::id(1);
    let unclean = |paths: &[&str]| StoreError::Unclean {
        item: id,
        paths: paths.iter().map(PathBuf::from).collect(),
    };

    // Sealed and matching; unsealed open item.
    let (s, main, _, _) = setup();
    let mut a = open(&s, &main, 10);
    assert_eq!(
        a.restore_sealed(id, Millis(11)),
        Err(StoreError::NotTampered { item: id })
    );
    assert_eq!(
        a.restore_sealed(rules::id(2), Millis(11)),
        Err(StoreError::NotTampered { item: rules::id(2) })
    );
    assert_eq!(
        StoreError::NotTampered { item: id }.to_string(),
        "this item matches its seal; nothing to restore"
    );

    // Not own: the sealed dir moved under another login.
    let (s, main, data, rel) = setup();
    fs::create_dir_all(data.join("carol/items")).unwrap();
    s.ok(&data, &["mv", &rel, &format!("carol/items/{id}")]);
    s.ok(&data, &["commit", "-q", "-m", "move"]);
    let mut a = open(&s, &main, 10);
    assert_eq!(
        a.restore_sealed(id, Millis(11)),
        Err(StoreError::NotOwnItem {
            login: "carol".into()
        })
    );

    // Unclean worktree and unclean untracked, on top of a committed tamper.
    let (s, main, data, rel) = setup();
    tamper(&s, &data, &rel);
    let dir = data.join(&rel);
    let mut a = open(&s, &main, 10);
    fs::write(dir.join("item.md"), "hand edit\n").unwrap();
    let before = files(&data);
    let e = a.restore_sealed(id, Millis(11)).unwrap_err();
    assert_eq!(e, unclean(&["item.md"]));
    assert_eq!(files(&data), before);
    s.ok(&data, &["checkout", "--", "."]);
    fs::write(dir.join("x.txt"), "x").unwrap();
    let e = a.restore_sealed(id, Millis(12)).unwrap_err();
    assert_eq!(e, unclean(&["x.txt"]));
    assert_eq!(
        e.to_string(),
        "1 local edit(s) in this item: x.txt. Commit or discard the local edit, then restore."
    );

    // Dirty set: the sealing write is still pending when the dir is edited.
    let s = Scratch::new();
    let main = s.repo("r");
    let mut a = open(&s, &main, 0);
    a.create(&item(1, Status::Done), Millis(1)).unwrap();
    let dir = a.item_dir(id).unwrap();
    fs::write(dir.join("item.md"), "hand edit\n").unwrap();
    assert!(matches!(
        a.restore_sealed(id, Millis(2)),
        Err(StoreError::Unclean { item, .. }) if item == id
    ));

    // No source: history rewritten, the seal now added by a commit without the store trailer.
    let (s, main, data, rel) = setup();
    tamper(&s, &data, &rel);
    let tree = s.ok(&data, &["rev-parse", "HEAD^{tree}"]);
    let root = s.ok(&data, &["commit-tree", "-m", "rewritten", tree.trim()]);
    s.ok(&data, &["update-ref", "refs/heads/pernix", root.trim()]);
    let mut a = open(&s, &main, 10);
    let missing = Err(StoreError::SealSourceMissing { item: id });
    assert_eq!(a.seal_paths(id).map(|_| ()), missing);
    assert_eq!(a.seal_changes(id).map(|_| ()), missing);
    let before = files(&data);
    assert_eq!(a.restore_sealed(id, Millis(11)).map(|_| ()), missing);
    assert_eq!(files(&data), before);
    assert_eq!(
        StoreError::SealSourceMissing { item: id }.to_string(),
        "the commit that sealed this item is not in the pernix branch history; nothing changed"
    );

    // Foreign seal commit: the seal removed and re-added outside the store.
    let (s, main, data, rel) = setup();
    let seal = fs::read(data.join(&rel).join("seal")).unwrap();
    s.ok(&data, &["rm", "-q", &format!("{rel}/seal")]);
    s.ok(&data, &["commit", "-q", "-m", "unseal"]);
    fs::write(data.join(&rel).join("seal"), seal).unwrap();
    tamper(&s, &data, &rel);
    let mut a = open(&s, &main, 10);
    assert_eq!(a.restore_sealed(id, Millis(11)).map(|_| ()), missing);
}

#[test]
fn restore_success_touches_only_the_item_dir() {
    let (s, main, data, rel) = setup();
    let sealed = s.ok(&data, &["rev-parse", "HEAD"]).trim().to_owned();
    let dir = data.join(&rel);
    let sealed_files = files(&dir);
    let tampered_sha = tamper(&s, &data, &rel);
    let tampered_md = fs::read(dir.join("item.md")).unwrap();
    let mut a = open(&s, &main, 10);
    let id = rules::id(1);
    let outside = |all: Vec<(String, Vec<u8>)>| -> Vec<(String, Vec<u8>)> {
        all.into_iter()
            .filter(|(p, _)| !p.starts_with(&format!("{rel}/")))
            .collect()
    };
    let before = outside(files(&data));

    let got = a.restore_sealed(id, Millis(11)).unwrap();
    assert_eq!(
        got,
        vec![
            view("item.md", SealChange::Changed),
            view("notes.txt", SealChange::Added),
            view("state.json", SealChange::Removed),
        ]
    );
    assert_eq!(a.seal_check(id, Millis(12)).unwrap().0, SealCheck::Match);
    assert_eq!(files(&dir), sealed_files);
    assert_eq!(
        outside(files(&data)),
        before,
        "R4.8: path outside the item dir changed"
    );
    assert_eq!(a.seal_paths(id).unwrap(), vec![]);

    // Committed by the normal due; the tampered bytes stay in history (R4.4).
    assert!(a.due().commit.is_some());
    a.commit(Millis(2_011)).unwrap();
    assert_eq!(
        s.ok(&data, &["status", "--porcelain", "--untracked-files=all"]),
        ""
    );
    assert_eq!(
        s.ok(&data, &["rev-parse", &format!("pernix:{rel}")]),
        s.ok(&data, &["rev-parse", &format!("{sealed}:{rel}")])
    );
    let kept = s.git(&data, &["show", &format!("{tampered_sha}:{rel}/item.md")]);
    assert_eq!(kept.stdout, tampered_md);
    s.ok(
        &data,
        &["merge-base", "--is-ancestor", &tampered_sha, "pernix"],
    );
    assert_eq!(
        a.restore_sealed(id, Millis(2_012)),
        Err(StoreError::NotTampered { item: id })
    );
}
