//! Tests for criteria the task 12 coverage audit found without one: R4.4, R4.6, R16.5.

#[allow(dead_code)]
mod support;

#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;

use pernix_model::{
    AttachmentId, Channel, CommandKind, DocKind, Item, ItemId, ItemType, MediaType, Millis,
    NewAttachment, Status,
};
use pernix_rules::Ctx;
use pernix_store::{GitEnv, PushPolicy, RemoteInfo, Repo, RepoOpts};
use support::testutil::{Rng, Scratch};

struct Never;
impl PushPolicy for Never {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        false
    }
}

fn open(main: &Path, env: (bool, Vec<(OsString, OsString)>)) -> Repo {
    let o = RepoOpts {
        path: main,
        login: Some("alice"),
        own_logins: &[],
        policy: &Never,
        git: GitEnv {
            clear: env.0,
            set: env.1,
            remove: Vec::new(),
            credential_filter: false,
        },
        crash_at: None,
    };
    Repo::open(&o, Millis(0)).unwrap().0
}

fn apply(it: &mut Item, k: &str, kind: CommandKind, rng: &mut Rng) {
    let board = rules::VecBoard::of(&[&*it]);
    let entropy: Vec<u8> = (0..40).map(|_| rng.next_u64() as u8).collect();
    let ctx = Ctx {
        now: Millis(10),
        entropy: &entropy,
        board: &board,
        cap: rules::CAP,
        channel: Channel::Unknown,
    };
    pernix_rules::apply(it, rules::cmd(k, kind), &rules::H, &ctx).unwrap();
}

fn upload(repo: &mut Repo, it: &mut Item, k: &str, body: &[u8], rng: &mut Rng) -> AttachmentId {
    let st = repo.stage(body, &MediaType::Markdown).unwrap();
    let file = NewAttachment {
        name: "requirements.md".into(),
        media: MediaType::Markdown,
        size: st.size,
        hash: st.hash,
        lines: st.lines,
    };
    let doc = DocKind::Requirements;
    let cases = None;
    apply(it, k, CommandKind::UploadDoc { doc, file, cases }, rng);
    it.attachments.last().unwrap().id
}

fn read_all(repo: &Repo, id: ItemId, at: AttachmentId) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut f = repo.open_attachment(id, at).unwrap();
    f.read_to_end(&mut bytes).unwrap();
    bytes
}

fn spec_item() -> Item {
    let mut it = rules::fixture(ItemType::Spec, Status::Planned);
    it.id = ItemId::from_raw([1, 0, 0, 0, 1]);
    it
}

/// R4.4, R4.6: a new Spec doc version is a new attachment; the earlier version's bytes
/// stay readable, streamed from disk through `open_attachment`.
#[test]
fn earlier_doc_version_stays_readable_through_open_attachment() {
    let s = Scratch::new();
    let main = s.repo("r");
    let mut repo = open(&main, s.env());
    let mut rng = Rng(1);
    let mut it = spec_item();
    repo.create(&it, Millis(1)).unwrap();

    let v1 = "# Requirements v1\n".repeat(20_000).into_bytes();
    let v2 = b"# Requirements v2\n".to_vec();
    let a1 = upload(&mut repo, &mut it, "u1", &v1, &mut rng);
    repo.save(&it, Millis(2)).unwrap();
    let a2 = upload(&mut repo, &mut it, "u2", &v2, &mut rng);
    repo.save(&it, Millis(3)).unwrap();
    repo.commit(Millis(4)).unwrap();

    assert_ne!(a1, a2);
    let docs = repo.load(it.id).unwrap().docs.unwrap();
    assert_eq!(docs[0].current, Some(a2));
    assert_eq!(read_all(&repo, it.id, a1), v1);
    assert_eq!(read_all(&repo, it.id, a2), v2);
}

/// R16.5: item reads (`load`, `Index::scan`, `open_attachment`) run no git. A logging `git`
/// wrapper on `PATH` (also reported as `--exec-path`, so the store resolves to it) counts calls.
#[cfg(unix)]
#[test]
fn reads_spawn_no_git() {
    use pernix_store::Index;
    use std::os::unix::fs::PermissionsExt;

    let s = Scratch::new();
    let main = s.repo("r");
    let real = s.ok(&main, &["--exec-path"]);
    let real = Path::new(real.trim()).join("git");
    let wrap = s.root.join("wrap");
    std::fs::create_dir_all(&wrap).unwrap();
    let log = s.root.join("git.log");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\nif [ \"$1\" = --exec-path ]; then echo '{}'; exit 0; fi\nexec '{}' \"$@\"\n",
        log.display(),
        wrap.display(),
        real.display()
    );
    let bin = wrap.join("git");
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (clear, mut set) = s.env();
    for (k, v) in &mut set {
        if k == "PATH" {
            let mut p = OsString::from(&wrap);
            p.push(":");
            p.push(&*v);
            *v = p;
        }
    }
    let mut repo = open(&main, (clear, set));
    let mut rng = Rng(1);
    let mut it = spec_item();
    repo.create(&it, Millis(1)).unwrap();
    let at = upload(&mut repo, &mut it, "u1", b"# R\n", &mut rng);
    repo.save(&it, Millis(2)).unwrap();
    repo.commit(Millis(3)).unwrap();

    let calls = || std::fs::read_to_string(&log).unwrap().lines().count();
    let before = calls();
    assert!(before > 0, "wrapper not used");
    assert_eq!(repo.load(it.id).unwrap(), it);
    let (index, reports) = Index::scan(&[&repo]);
    assert!(reports.is_empty(), "{reports:?}");
    assert_eq!(index.len(), 1);
    assert_eq!(read_all(&repo, it.id, at), b"# R\n");
    assert_eq!(calls(), before);
}
