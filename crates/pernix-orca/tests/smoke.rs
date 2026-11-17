//! The fake CLI is built for integration tests through the self dev-dependency (`required-features`).

mod support;

use std::path::Path;

#[test]
fn fake_orca_bin_is_built() {
    assert!(Path::new(env!("CARGO_BIN_EXE_fake-orca")).is_file());
}

#[test]
fn fake_cli_copies_bin_and_cfg() {
    let s = support::Scratch::new("smoke");
    let exe = support::fake_cli(s.path(), &["reject-full"]);
    assert!(exe.is_file());
    let cfg = std::fs::read_to_string(exe.with_file_name("fake-orca.cfg")).unwrap();
    assert_eq!(cfg, "reject-full\n");
}
