//! TOML values written into command lines (assist-agent D3, expert-agents D2).

use std::fmt::Write;

/// A TOML basic string of `s`. Quote, backslash and control characters are escaped the way
/// serde_json writes them; DEL is escaped too, since TOML forbids it raw. Written by hand:
/// pernix-model has serde_json as a dev-dependency only.
pub fn toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' || c == '\u{7f}' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::toml_string;

    #[test]
    fn toml_string_escapes() {
        assert_eq!(
            toml_string("\"\\\n\t\u{1}\u{7f}é"),
            "\"\\\"\\\\\\n\\t\\u0001\\u007fé\""
        );
    }
}
