//! Fixture sanitizer: stable placeholders, one mapping table per run (R10.6). Task 9 fills it.
#![allow(dead_code, unused_variables)] // stub: task 9 implements

use serde_json::Value;

/// Mapping tables of one recording run, so joins hold across files.
#[derive(Debug, Default)]
pub struct Sanitizer {
    /// Every real value mapped, for the salted-hash denylist.
    pub seen: Vec<String>,
}

impl Sanitizer {
    /// Replaces identifying values in `value` in place.
    pub fn sanitize(&mut self, value: &mut Value) {
        todo!()
    }

    /// Hex `sha256(salt + value)` of every mapped value.
    pub fn denylist(&self, salt: &[u8]) -> Vec<String> {
        todo!()
    }
}
