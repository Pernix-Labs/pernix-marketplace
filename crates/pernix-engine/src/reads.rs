//! Human read marks `<data>/reads.json` (design DS4-DS7): the last read post per thread and the
//! upgrade baseline. Load never fails: a damaged file is moved aside and reported.

use std::collections::HashMap;
use std::fs;
use std::io;

use pernix_model::{ActorRef, ItemId, Millis, Post, PostId, ThreadId};
use serde_json::Value;

use crate::core::DataDir;
use crate::journal::Damage;
use crate::roots::write_atomic;

pub const FILE: &str = "reads.json";

#[derive(Debug)]
pub struct Reads {
    /// Posts at or before this are read (R2.11).
    pub baseline: Millis,
    marks: HashMap<(ItemId, ThreadId), PostId>,
    damage: Option<Damage>,
}

impl Reads {
    /// Deletes a leftover tmp, then reads the file. Missing or damaged: `baseline = now`, written.
    pub fn load(data: &DataDir, now: Millis) -> Reads {
        let path = data.0.join(FILE);
        let _ = fs::remove_file(data.0.join(format!("{FILE}.tmp")));
        let fresh = |damage| Reads {
            baseline: now,
            marks: HashMap::new(),
            damage,
        };
        let r = match fs::read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => fresh(None),
            Ok(b) => match parse(&b) {
                Some((baseline, marks)) => {
                    return Reads {
                        baseline,
                        marks,
                        damage: None,
                    };
                }
                None => fresh(Some(Damage {
                    at: now,
                    bytes: b.len() as u64,
                })),
            },
            Err(_) => fresh(Some(Damage {
                at: now,
                bytes: fs::metadata(&path).map_or(0, |m| m.len()),
            })),
        };
        if r.damage.is_some() {
            let bad = data.0.join(format!("{FILE}.bad-{}", now.0));
            if let Err(e) = fs::rename(&path, bad) {
                eprintln!("pernix: read marks {}: {e}", path.display());
            }
        }
        if let Err(e) = r.save(data) {
            eprintln!("pernix: read marks {}: {e}", path.display());
        }
        r
    }

    /// Damage found at load (system status).
    pub fn damage(&self) -> Option<Damage> {
        self.damage
    }

    pub fn mark(&self, item: ItemId, thread: ThreadId) -> Option<PostId> {
        self.marks.get(&(item, thread)).copied()
    }

    /// Index of the marked post in `posts`; `None` when unmarked or the post is gone.
    pub fn mark_ix(&self, item: ItemId, thread: ThreadId, posts: &[Post]) -> Option<usize> {
        let m = self.mark(item, thread)?;
        posts.iter().position(|p| p.id == m)
    }

    /// DS5: post `ix` is unread iff another actor wrote it after the baseline and past the mark.
    pub fn unread(&self, mark: Option<usize>, ix: usize, post: &Post) -> bool {
        post.author != ActorRef::Human && post.at > self.baseline && mark.is_none_or(|m| ix > m)
    }

    /// Moves the mark to `posts[ix]` only when that is later than the current mark (R2.15).
    pub fn advance(&mut self, item: ItemId, thread: ThreadId, posts: &[Post], ix: usize) -> bool {
        let Some(p) = posts.get(ix) else { return false };
        if self.mark_ix(item, thread, posts).is_some_and(|m| ix <= m) {
            return false;
        }
        self.marks.insert((item, thread), p.id);
        true
    }

    /// Puts back `prev` after a failed save.
    pub fn revert(&mut self, item: ItemId, thread: ThreadId, prev: Option<PostId>) {
        match prev {
            Some(p) => self.marks.insert((item, thread), p),
            None => self.marks.remove(&(item, thread)),
        };
    }

    /// One JSON line, marks sorted by `(item, thread)`, tmp + fsync + rename (R2.9).
    pub fn save(&self, data: &DataDir) -> io::Result<()> {
        let mut marks: Vec<(ItemId, ThreadId, PostId)> =
            self.marks.iter().map(|(&(i, t), &p)| (i, t, p)).collect();
        marks.sort_unstable_by_key(|&(i, t, _)| (i, t));
        // Serialized directly (no `Value` tree): allocations constant in the mark count.
        let cap = 40 + marks.len() * 50;
        let mut text = Vec::with_capacity(cap);
        text.extend_from_slice(b"{\"baseline\":");
        serde_json::to_writer(&mut text, &self.baseline)?;
        text.extend_from_slice(b",\"marks\":");
        serde_json::to_writer(&mut text, &marks)?;
        text.extend_from_slice(b"}\n");
        debug_assert!(
            text.len() <= cap,
            "reads.json buffer grew: {} > {cap}",
            text.len()
        );
        write_atomic(
            data,
            FILE,
            std::str::from_utf8(&text).map_err(io::Error::other)?,
        )
    }
}

type Marks = HashMap<(ItemId, ThreadId), PostId>;

fn parse(b: &[u8]) -> Option<(Millis, Marks)> {
    let mut v: Value = serde_json::from_slice(b).ok()?;
    let baseline = Millis(v.get("baseline")?.as_i64()?);
    let marks: Vec<(ItemId, ThreadId, PostId)> =
        serde_json::from_value(v.get_mut("marks")?.take()).ok()?;
    Some((
        baseline,
        marks.into_iter().map(|(i, t, p)| ((i, t), p)).collect(),
    ))
}
