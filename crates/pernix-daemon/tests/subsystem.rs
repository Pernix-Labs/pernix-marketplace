//! R10.3: `pernixd.exe` is a GUI-subsystem exe; this fails if the attribute leaves line 1.

#[test]
fn first_line_is_windows_subsystem() {
    let src = include_str!("../src/main.rs");
    assert_eq!(
        src.lines().next(),
        Some(r#"#![cfg_attr(windows, windows_subsystem = "windows")]"#)
    );
}
