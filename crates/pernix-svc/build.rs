//! DS1 tripwire: real service managers compile only when `PERNIX_LIVE_SVC=1`.
//! A cargo feature would be switched on by `--all-features`, so this is a build-time cfg.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=PERNIX_LIVE_SVC");
    println!("cargo::rustc-check-cfg=cfg(pernix_live_svc)");
    if std::env::var_os("PERNIX_LIVE_SVC").is_some_and(|v| v == "1") {
        println!("cargo::rustc-cfg=pernix_live_svc");
    }
}
