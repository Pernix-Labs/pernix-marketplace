//! pulldown-cmark renderer: raw HTML as text, link and image allowlist, line spans, LRU cache (DE11, R8).
#![allow(
    dead_code,
    unused_variables,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    reason = "stub: bodies land in task 5"
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pernix_model::ItemId;
use pulldown_cmark as _; // renderer (task 5)

/// HTML bytes the cache holds at most.
pub const CACHE_CAP: usize = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mode {
    /// `data-l="from-to"` per depth-0 block (markdown attachments only).
    pub lines: bool,
    /// Item whose attachments images may name.
    pub item: ItemId,
}

/// One render; same bytes for UI and CLI (R8.2).
pub fn render(src: &str, mode: Mode) -> Arc<str> {
    todo!()
}

/// LRU by `sha256(src) ‖ mode`, capped at `CACHE_CAP` bytes of HTML.
#[derive(Debug, Default)]
pub struct Cache {
    inner: Mutex<Lru>,
}

#[derive(Debug, Default)]
struct Lru {
    map: HashMap<([u8; 32], Mode), (Arc<str>, u64)>,
    bytes: usize,
    tick: u64,
}

impl Cache {
    pub fn get(&self, src: &str, mode: Mode) -> Arc<str> {
        todo!()
    }
}
