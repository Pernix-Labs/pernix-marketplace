//! `--json` passthrough and human text (design "Human output").

use std::io::{self, Write};

use crate::exit::Local;

/// Response type to format in human mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Board,
    Item,
    Applied,
    Notes,
    Staged,
    System,
    Health,
    /// `html` field bytes (`render`).
    Html,
    Other,
}

/// `--json`: body unchanged + LF.
pub fn json(out: &mut dyn Write, body: &[u8]) -> io::Result<()> {
    out.write_all(body)?;
    out.write_all(b"\n")
}

pub fn human(out: &mut dyn Write, shape: Shape, body: &[u8]) -> Result<(), Local> {
    let _ = (out, shape, body);
    todo!("task 7")
}

/// `wire::Error` body -> `<kind>: <message>` plus detail lines.
pub fn error(err: &mut dyn Write, body: &[u8]) -> Result<(), Local> {
    let _ = (err, body);
    todo!("task 7")
}
