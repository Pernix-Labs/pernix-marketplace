//! One shell word for a value a start puts on a command line (custom-models D11, R9).

/// A value no shell word can hold on this platform: Windows has no quoting here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShellRefused;

/// `s` as one shell word. Plain when every char is `[A-Za-z0-9._:/-]`; otherwise single quotes,
/// with `'` and `\` escaped outside them: fish reads a backslash inside single quotes, the POSIX
/// shells do not.
pub fn shell_word(s: &str, windows: bool) -> Result<String, ShellRefused> {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "._:/-".contains(c))
    {
        return Ok(s.to_owned());
    }
    if windows {
        return Err(ShellRefused);
    }
    let mut q = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => q.push_str(r"'\''"),
            '\\' => q.push_str(r"'\\'"),
            _ => q.push(c),
        }
    }
    q.push('\'');
    Ok(q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn word_round_trips_through_sh() {
        for name in [
            "gpt-6-luna",
            "it's a name",
            "a $(echo x) b",
            "`echo y`",
            r"back\slash",
        ] {
            let word = shell_word(name, false).expect("posix quoting");
            let out = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(format!("printf %s {word}"))
                .output()
                .expect("/bin/sh");
            assert_eq!(String::from_utf8_lossy(&out.stdout), name, "{word}");
        }
    }

    #[test]
    fn windows_refuses_a_word_with_a_space() {
        assert_eq!(shell_word("a b", true), Err(ShellRefused));
    }
}
