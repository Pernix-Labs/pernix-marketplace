//! Heap allocation budget of queries and payload-free commands (NFR Performance, design D7, D10).
// Test-only counting global allocator needs `unsafe impl GlobalAlloc` (requirements NFR Security).
#![allow(unsafe_code)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

use pernix_model::*;
use pernix_rules::{apply, counts_toward_cap, flags, merge_ready, moves, turn};
use support::*;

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

/// Spec item in PR with an open thread, and a board of edges.
fn full() -> (Item, VecBoard) {
    let mut item = fixture(ItemType::Spec, Status::Pr);
    item.pr.as_mut().unwrap().merged = None;
    item.deps.push(Dependency {
        target: id(2),
        until: Until::Merge,
        added_at: Millis(1),
    });
    let mut b = VecBoard::of(&[&item]);
    b.add(2, Status::Done);
    b.add(3, Status::InProgress);
    let open = CommandKind::OpenThread(NewPost {
        body: "question".into(),
        needs_reply: true,
        images: Box::new([]),
        cites: Box::new([]),
        title: None,
    });
    apply(&mut item, cmd("t1", open), &fm(), &ctx(&b)).unwrap();
    (item, b)
}

#[test]
fn queries_allocate_nothing() {
    let (item, b) = full();
    let obs = Observations {
        last_heartbeat: Some(Millis(20)),
        ..Observations::default()
    };
    let actor = H;
    let thread = &item.threads[0];
    assert_eq!(allocs(|| Box::new(1u8)), 1, "counter is live");
    assert_eq!(allocs(|| moves(&item, &actor, &b, CAP)), 0, "moves");
    assert_eq!(allocs(|| flags(&item, &b, &obs, CAP, NOW)), 0, "flags");
    assert_eq!(allocs(|| merge_ready(&item, &b)), 0, "merge_ready");
    assert_eq!(allocs(|| counts_toward_cap(&item)), 0, "counts_toward_cap");
    assert_eq!(allocs(|| turn(thread)), 0, "turn");
}

/// Allocations of one `apply`, with history and edge capacity reserved and the command built up front.
fn apply_allocs(mut item: Item, kind: CommandKind, actor: &Actor, b: &VecBoard) -> usize {
    item.history.reserve(4);
    item.deps.reserve(1);
    let c = cmd("a1", kind);
    let cx = ctx(b);
    allocs(|| apply(&mut item, c, actor, &cx))
}

/// PR item not yet merged, permission not granted.
fn pr_item() -> Item {
    let mut it = fixture(ItemType::OneOff, Status::Pr);
    let pr = it.pr.as_mut().unwrap();
    (pr.merged, pr.permission) = (None, None);
    it
}

#[test]
fn payload_free_commands_allocate_nothing() {
    let it = pr_item();
    let b = VecBoard::of(&[&it]);
    let ci = CommandKind::RecordCi {
        head: sha(3),
        ci: Ci::Pending,
        checks: None,
        run_url: None,
    };
    assert_eq!(apply_allocs(it.clone(), ci, &SYS, &b), 0, "RecordCi");
    assert_eq!(
        apply_allocs(it, CommandKind::GrantMerge, &H, &b),
        0,
        "GrantMerge"
    );

    let mut cr = fixture(ItemType::OneOff, Status::CodeReview);
    changes_requested(&mut cr);
    let b = VecBoard::of(&[&cr]);
    let t8 = CommandKind::Move(MoveArgs {
        to: Status::InProgress,
        reason: None,
        quote: None,
        superseded_by: None,
        pr: None,
    });
    let before = cr.history.len();
    let mut moved = cr.clone();
    apply(&mut moved, cmd("a1", t8.clone()), &rv(), &ctx(&b)).unwrap();
    assert!(moved.history.len() > before, "T8 accepted");
    assert_eq!(moved.status, Status::InProgress);
    assert_eq!(apply_allocs(cr, t8, &rv(), &b), 0, "T8 move");
}

#[test]
fn rejected_command_allocates_nothing() {
    let it = pr_item();
    let b = VecBoard::of(&[&it]);
    let mut probe = it.clone();
    let r = apply(
        &mut probe,
        cmd("a1", CommandKind::GrantMerge),
        &as_(),
        &ctx(&b),
    );
    assert!(matches!(r, Err(RuleError::HumanOnly { .. })), "{r:?}");
    assert_eq!(apply_allocs(it, CommandKind::GrantMerge, &as_(), &b), 0);
}

#[test]
fn add_dependency_cycle_check_allocates_at_most_once() {
    // Chain 2 -> 3 -> ... -> 12 on the board; item 1 adds 1 -> 2 (no cycle, full walk).
    // Actor H (holds FM): an agent FM would add a first-time actor intern allocation.
    let item = fixture(ItemType::OneOff, Status::Draft);
    let mut b = VecBoard::of(&[&item]);
    for n in 2..=12u8 {
        let mut it = fixture(ItemType::OneOff, Status::Draft);
        it.id = id(n);
        if n < 12 {
            it.deps.push(Dependency {
                target: id(n + 1),
                until: Until::Start,
                added_at: Millis(1),
            });
        }
        b.put(&it);
    }
    let add = CommandKind::AddDependency {
        target: id(2),
        until: Until::Start,
    };
    let mut probe = item.clone();
    apply(&mut probe, cmd("a1", add.clone()), &H, &ctx(&b)).unwrap();
    assert_eq!(probe.deps.len(), 1);
    let n = apply_allocs(item, add, &H, &b);
    assert!(n <= 1, "AddDependency allocated {n} times");
}

#[test]
fn rejected_cycle_allocates_scratch_and_path_only() {
    // Chain 2 -> 3 -> ... -> 12 -> 1 on the board; item 1 adds 1 -> 2, closing a 12-item cycle.
    let item = fixture(ItemType::OneOff, Status::Draft);
    let mut b = VecBoard::of(&[&item]);
    for n in 2..=12u8 {
        let mut it = fixture(ItemType::OneOff, Status::Draft);
        it.id = id(n);
        it.deps.push(Dependency {
            target: id(if n < 12 { n + 1 } else { 1 }),
            until: Until::Start,
            added_at: Millis(1),
        });
        b.put(&it);
    }
    let add = CommandKind::AddDependency {
        target: id(2),
        until: Until::Start,
    };
    let mut probe = item.clone();
    let r = apply(&mut probe, cmd("a1", add.clone()), &H, &ctx(&b));
    let path: Vec<_> = [1].into_iter().chain(2..=12).chain([1]).map(id).collect();
    assert_eq!(
        r,
        Err(RuleError::DependencyCycle {
            path: path.into_boxed_slice()
        })
    );
    let n = apply_allocs(item, add, &H, &b);
    assert!(n <= 2, "rejected cycle allocated {n} times");
}
