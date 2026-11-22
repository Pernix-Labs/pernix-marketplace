//! Heap allocation budget of the index cold scan and an empty commit (NFR Performance, K18).
// Test-only counting global allocator needs `unsafe impl GlobalAlloc`.
#![allow(unsafe_code)]

#[allow(dead_code)]
mod support;

/// The rules crate's test fixtures (dev-dependency, D18).
#[allow(dead_code, clippy::all)]
#[path = "../../pernix-rules/tests/support/mod.rs"]
mod rules;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;
use std::path::Path;

use pernix_model::{
    ActorRef, Attachment, AttachmentId, AttachmentKind, Dependency, ItemId, ItemType, MediaType,
    Millis, Origin, Status, Until,
};
use pernix_store::{GitEnv, Index, PushPolicy, RemoteInfo, Repo, RepoOpts};
use support::testutil::Scratch;

struct CountingAlloc;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

fn bump() {
    // `try_with`: the allocator also runs during thread-local teardown.
    let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
}

// SAFETY: forwards every call unchanged to `System`, only counting on this thread.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

/// Allocations made on this thread while running `f`.
fn allocs<R>(f: impl FnOnce() -> R) -> usize {
    let start = ALLOCS.with(Cell::get);
    black_box(f());
    ALLOCS.with(Cell::get) - start
}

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
fn cold_scan_allocates_at_most_four_per_item() {
    const N: usize = 300;
    let s = Scratch::new();
    let mut full = open(&s, &s.repo("full"));
    fill(&mut full, N);
    let empty = open(&s, &s.repo("empty"));
    let scan = |r: &Repo| {
        let (ix, errs) = Index::scan(&[r]);
        assert!(errs.is_empty(), "{errs:?}");
        ix
    };
    assert_eq!(scan(&full).len(), N as u32);
    let (zero, all) = (allocs(|| scan(&empty)), allocs(|| scan(&full)));
    let per = (all - zero) as f64 / N as f64;
    println!("cold scan: {per:.2} allocations per item ({all} - {zero} over {N})");
    assert!(per <= 4.0, "{per}");
}

#[test]
fn empty_commit_allocates_nothing() {
    let s = Scratch::new();
    let mut repo = open(&s, &s.repo("r"));
    fill(&mut repo, 2);
    assert_eq!(allocs(|| repo.commit(Millis(20)).unwrap()), 0);
}
