//! `item.md` frontmatter: flat YAML subset reader (borrowed slices) and writer (R2).
//! Implemented by task 3.

/// What is wrong with a frontmatter block (`Corruption::Frontmatter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FmError {
    /// No opening `---` line.
    NoOpen,
    /// No closing `---` line, or the block exceeds 64 KiB.
    NoClose,
    /// CR, BOM or tab.
    BadByte,
    /// Not `key: value`, or indented.
    BadLine,
    UnknownKey,
    DuplicateKey,
    /// Key out of the fixed order.
    KeyOrder,
    MissingKey,
    /// Bad quoting, escape or list syntax.
    BadScalar,
}
