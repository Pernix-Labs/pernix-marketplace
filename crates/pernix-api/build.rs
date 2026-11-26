//! Embeds `web/dist` as `$OUT_DIR/web.rs` (`EMBEDDED`), or the placeholder page without it (embed-web C1).
//! Reads files and env only, spawns nothing. `PERNIX_WEB` is env, not a feature, so `--all-features` cannot set it.

#[path = "build/embed.rs"]
mod embed;

use std::path::Path;

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let manifest = Path::new(&manifest);
    let dist = manifest.join("../../web/dist");
    // Cargo reruns on every build while a watched path is missing, so without dist watch its parent (R6.8).
    let watch = if dist.exists() {
        "../../web/dist"
    } else {
        "../../web"
    };
    for p in [watch, "build.rs", "build/embed.rs", "src/placeholder.html"] {
        println!("cargo::rerun-if-changed={p}");
    }
    println!("cargo::rerun-if-env-changed=PERNIX_WEB");
    let src = match embed::plan(&dist, std::env::var("PERNIX_WEB").ok().as_deref()) {
        Ok(embed::Plan::App(files)) => embed::render(&files),
        Ok(embed::Plan::Placeholder { warning }) => {
            println!("cargo::warning={warning}");
            let page = manifest.join("src/placeholder.html");
            embed::render_placeholder(page.to_str().expect("placeholder.html path is not UTF-8"))
        }
        Err(text) => panic!("{text}"),
    };
    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("web.rs");
    std::fs::write(&out, src).expect("write OUT_DIR/web.rs");
}
