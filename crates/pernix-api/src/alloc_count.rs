//! Thread-local allocation counter (C3, R1.9): `pernixd`'s global allocator, read around
//! unchanged ticks on the `pernix-orca` thread. No atomics: each thread counts only itself.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Forwards every call to `System`, counting `alloc`, `alloc_zeroed` and `realloc` per thread.
pub struct CountAlloc;

thread_local! {
    static N: Cell<u64> = const { Cell::new(0) };
}

fn bump() {
    // `try_with`: the allocator also runs during thread-local teardown.
    let _ = N.try_with(|n| n.set(n.get().wrapping_add(1)));
}

/// Allocations made on this thread so far (0 when `CountAlloc` is not the global allocator).
pub fn thread_allocs() -> u64 {
    N.try_with(Cell::get).unwrap_or(0)
}

// SAFETY: forwards every call unchanged to `System`; the counter itself never allocates.
#[allow(unsafe_code, reason = "GlobalAlloc is an unsafe trait")]
unsafe impl GlobalAlloc for CountAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump();
        // SAFETY: caller upholds `GlobalAlloc::alloc`'s contract, passed through.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump();
        // SAFETY: as `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump();
        // SAFETY: `ptr` came from `System` via this allocator, contract passed through.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: as `realloc`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[global_allocator]
    static A: CountAlloc = CountAlloc;

    #[test]
    fn counts_own_thread_only() {
        let a0 = thread_allocs();
        let b = std::hint::black_box(Box::new(0u8));
        assert_eq!(thread_allocs() - a0, 1);
        drop(b);
        let a1 = thread_allocs();
        std::thread::spawn(|| std::hint::black_box(vec![0u8; 64]))
            .join()
            .expect("join");
        // Spawning allocates here; the other thread's `vec!` must not be counted here.
        let spawn_cost = thread_allocs() - a1;
        let a2 = thread_allocs();
        std::thread::spawn(|| {
            for _ in 0..100 {
                std::hint::black_box(vec![0u8; 64]);
            }
        })
        .join()
        .expect("join");
        assert_eq!(thread_allocs() - a2, spawn_cost);
    }
}
