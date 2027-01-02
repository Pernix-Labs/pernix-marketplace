//! R5, C2: `pernix daemon uninstall [--purge]` over the fake; refusals happen before any change.
#![cfg(unix)]

mod support;

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use support::Svc;

fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

fn marker(s: &Svc) -> std::path::PathBuf {
    s.data.join("uninstalled")
}

fn marker_line(s: &Svc) -> String {
    format!(
        "marker: wrote {} (the plugin will not reinstall; run pernix daemon install to undo)",
        marker(s).display()
    )
}

fn kept_line(s: &Svc) -> String {
    let d = s.data.display();
    format!(
        "data: kept {d} with install.lock and uninstalled (the uninstall marker stops the plugin \
         reinstalling); to remove it run rm -rf {d}, or reinstall with pernix daemon install"
    )
}

/// DR14 line when `--purge` kept unknown entries: names only Pernix's two files.
fn kept_unknown_line(s: &Svc) -> String {
    let d = s.data.display();
    format!(
        "data: kept {d} with install.lock and uninstalled (the uninstall marker stops the plugin \
         reinstalling); to remove them run rm -f {d}/install.lock {d}/uninstalled, or reinstall \
         with pernix daemon install"
    )
}

/// Entry names of `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}

#[test]
fn full_uninstall_leaves_no_service_files() {
    let s = Svc::new("un-full");
    s.install();
    s.wait_instance(|_| true);
    let plist = s.def().file.expect("definition");
    let o = s.cli(&["daemon", "uninstall"]);
    assert_eq!(o.code, 0, "{o:?}");
    let first = o.out.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("stopped") && !first.contains("disabled"),
        "no disable on uninstall: {o:?}"
    );
    assert!(
        o.out.contains(&format!(
            "unregistered {} {}",
            s.def().kind.as_str(),
            s.def().name
        )),
        "{o:?}"
    );
    s.wait_down();
    for p in [
        plist,
        s.data.join("service.json"),
        s.data.join("install.lock.json"),
        s.data.join("logs"),
        s.data.join("run"),
        s.bin.join("pernixd"),
        s.bin.join("pernix"),
    ] {
        assert!(!exists(&p), "{} left", p.display());
    }
    assert!(s.bin.is_dir(), "~/.local/bin itself stays");
    assert!(
        s.data.join("install.lock").is_file(),
        "install.lock stays without --purge"
    );
    assert!(
        s.data.join("cli.token").is_file(),
        "tokens stay without --purge"
    );
    assert_eq!(s.fake_state()["registered"], serde_json::Value::Null);
    assert!(marker(&s).is_file(), "R11.1 marker written");
    assert!(o.out.ends_with(&format!("{}\n", marker_line(&s))), "{o:?}");
}

#[test]
fn nothing_installed_and_partial_leftovers() {
    let s = Svc::new("un-partial");
    let o = s.cli(&["daemon", "uninstall"]);
    assert_eq!(
        (o.code, o.out.clone()),
        (0, format!("nothing to uninstall\n{}\n", marker_line(&s))),
        "{o:?}"
    );
    assert!(marker(&s).is_file(), "data dir created for the marker");

    // Definition without binary registration, binary without definition.
    let plist = s.def().file.expect("definition");
    std::fs::create_dir_all(plist.parent().unwrap()).unwrap();
    std::fs::write(&plist, "<plist/>").unwrap();
    std::fs::create_dir_all(&s.bin).unwrap();
    std::fs::write(s.bin.join("pernixd"), "x").unwrap();
    std::fs::write(s.bin.join("pernixd.old"), "x").unwrap();
    let o = s.cli(&["daemon", "uninstall"]);
    assert_eq!(o.code, 0, "{o:?}");
    for p in [plist, s.bin.join("pernixd"), s.bin.join("pernixd.old")] {
        assert!(!exists(&p), "{} left", p.display());
        assert!(o.out.contains(&format!("removed {}", p.display())), "{o:?}");
    }
}

#[test]
fn purge_removes_known_and_keeps_unknown() {
    let s = Svc::new("un-purge");
    s.install();
    s.wait_instance(|_| true);
    std::fs::write(s.data.join("notes.txt"), "mine").unwrap();
    // The service writes it some time after its start; here it is there in every run.
    std::fs::write(s.data.join("settings.json"), "{}").unwrap();
    let o = s.cli(&["daemon", "uninstall", "--purge"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert!(
        o.out.ends_with(&format!(
            "kept 1 unknown entries in {}\n{}\n",
            s.data.display(),
            kept_unknown_line(&s)
        )),
        "{o:?}"
    );
    assert!(
        !o.out.contains("rm -rf"),
        "R3: never hint deleting kept entries: {o:?}"
    );
    // R11.2: install.lock and the marker stay; every other entry is gone.
    assert_eq!(names(&s.data), ["install.lock", "notes.txt", "uninstalled"]);

    std::fs::remove_file(s.data.join("notes.txt")).unwrap();
    let o = s.cli(&["daemon", "uninstall", "--purge"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert_eq!(names(&s.data), ["install.lock", "uninstalled"]);
    assert_eq!(o.out.matches(&kept_line(&s)).count(), 1, "{o:?}");
    assert!(!o.out.contains("marker: wrote"), "{o:?}");
}

/// Exact refusal line, exit 5, and the marker file still there.
fn refused(s: &Svc, data: &Path, purge: bool, reason: &str) {
    let d = data.to_string_lossy().into_owned();
    let mut args = vec!["--data-dir", &d, "daemon", "uninstall"];
    if purge {
        args.push("--purge");
    }
    let o = s.cli(&args);
    assert_eq!(o.code, 5, "{o:?}");
    assert_eq!(o.err, format!("refusing to remove {d}: {reason}\n"));
    assert!(s.calls().is_empty(), "no manager op before the refusal");
    assert!(!exists(&data.join("uninstalled")), "refused: no marker");
}

#[test]
fn purge_refusals() {
    let s = Svc::new("un-refuse");
    let real = s.scratch.root.join("real-data");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("service.json"), "{}").unwrap();
    let link = s.scratch.root.join("link-data");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    refused(&s, &link, true, "symlink");
    // The owner check runs first: `/` passes it only when the runner owns `/` too (root).
    let root_reason = if std::fs::metadata("/").unwrap().uid()
        == std::fs::metadata(&s.scratch.root).unwrap().uid()
    {
        "filesystem-root"
    } else {
        "not-owned"
    };
    refused(&s, Path::new("/"), true, root_reason);
    refused(&s, &s.home, true, "home");
    refused(&s, &s.scratch.root, true, "home");
    let repo = s.scratch.root.join("repo-data");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join("service.json"), "{}").unwrap();
    refused(&s, &repo, true, "repo");
    assert!(real.join("service.json").is_file());
    assert!(repo.join("service.json").is_file());
}

#[test]
fn uninstall_refuses_same_checks() {
    let s = Svc::new("un-same");
    let real = s.scratch.root.join("real-data");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("service.json"), "{}").unwrap();
    let link = s.scratch.root.join("link-data");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    refused(&s, &link, false, "symlink");
    refused(&s, &s.home, false, "home");
    let repo = s.scratch.root.join("repo-data");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join("service.json"), "{}").unwrap();
    refused(&s, &repo, false, "repo");
    assert!(real.join("service.json").is_file());
    assert!(repo.join("service.json").is_file());
}

#[test]
fn repo_dir_untouched_by_bytes_and_mtime() {
    let s = Svc::new("un-repo");
    let repo = s.scratch.root.join("work");
    s.scratch.ok(&s.scratch.root, &["init", "-q", "work"]);
    std::fs::create_dir_all(repo.join(".pernix")).unwrap();
    std::fs::write(repo.join(".pernix").join("item.md"), "item").unwrap();
    std::fs::write(repo.join("file.txt"), "user file").unwrap();
    let watched = [
        repo.join("file.txt"),
        repo.join(".pernix").join("item.md"),
        repo.join(".git").join("config"),
    ];
    let snap = |p: &Path| {
        let m = std::fs::metadata(p).unwrap();
        (std::fs::read(p).unwrap(), m.modified().unwrap())
    };
    let before: Vec<_> = watched.iter().map(|p| snap(p)).collect();
    let dir_mtime = std::fs::metadata(&repo).unwrap().modified().unwrap();
    s.install();
    s.wait_instance(|_| true);
    std::fs::write(s.data.join("repos"), format!("{}\n", repo.display())).unwrap();
    let o = s.cli(&["daemon", "uninstall", "--purge"]);
    assert_eq!(o.code, 0, "{o:?}");
    let after: Vec<_> = watched.iter().map(|p| snap(p)).collect();
    assert_eq!(after, before);
    assert_eq!(
        std::fs::metadata(&repo).unwrap().modified().unwrap(),
        dir_mtime
    );
    assert_eq!(names(&s.data), ["install.lock", "uninstalled"]);
}

/// Round 2: an owned dir with no pernix marker is refused before any change, plain and
/// `--purge`; a dir inside a checkout (monorepo subdir) is refused as `repo`.
#[test]
fn non_pernix_dir_refused() {
    let s = Svc::new("un-marker");
    std::fs::create_dir_all(&s.bin).unwrap();
    std::fs::write(s.bin.join("pernixd"), "x").unwrap();
    let own = s.scratch.root.join("own");
    let sub = s.scratch.root.join("mono").join("sub");
    std::fs::create_dir_all(s.scratch.root.join("mono").join(".git")).unwrap();
    for (d, reason) in [(&own, "not-a-pernix-dir"), (&sub, "repo")] {
        for n in ["logs", "run", "service"] {
            std::fs::create_dir_all(d.join(n)).unwrap();
        }
        std::fs::write(d.join("service.json.bak"), "{}").unwrap();
        refused(&s, d, false, reason);
        refused(&s, d, true, reason);
        for n in ["logs", "run", "service", "service.json.bak"] {
            assert!(exists(&d.join(n)), "{n} kept");
        }
    }
    assert!(s.bin.join("pernixd").is_file(), "nothing changed");
}

/// Ruling change: a home kept in git (dotfiles) still uninstalls `~/.pernix`.
#[test]
fn dotfiles_home_uninstalls() {
    let s = Svc::new("un-dotfiles");
    s.install();
    s.wait_instance(|_| true);
    std::fs::create_dir_all(s.home.join(".git")).unwrap();
    let o = s.cli(&["daemon", "uninstall"]);
    assert_eq!(o.code, 0, "{o:?}");
    s.wait_down();
    assert!(!exists(&s.data.join("service.json")), "{o:?}");
}

/// Round 2: a default data dir without a marker: plain uninstall still removes binaries and
/// definitions, skips the data dir with the refusal line, exit 0; `--purge` exits 5.
#[test]
fn default_dir_without_marker_skips_data_step() {
    let s = Svc::new("un-nomark");
    std::fs::create_dir_all(s.data.join("logs")).unwrap();
    std::fs::create_dir_all(&s.bin).unwrap();
    std::fs::write(s.bin.join("pernixd"), "x").unwrap();
    let line = format!("refusing to remove {}: not-a-pernix-dir", s.data.display());
    let o = s.cli(&["daemon", "uninstall", "--purge"]);
    assert_eq!((o.code, o.err.clone()), (5, format!("{line}\n")), "{o:?}");
    assert!(s.bin.join("pernixd").is_file(), "--purge: nothing changed");
    let o = s.cli(&["daemon", "uninstall"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert_eq!(
        o.out,
        format!("removed {}\n{line}\n", s.bin.join("pernixd").display())
    );
    assert!(!exists(&s.bin.join("pernixd")));
    assert!(s.data.join("logs").is_dir(), "data dir untouched");
    assert!(!exists(&s.data.join("install.lock")), "no lock created");
}

/// R11.4: a flagged install after uninstall changes nothing.
#[test]
fn uninstall_then_flagged_install_skips() {
    let s = Svc::new("un-flag");
    s.install();
    s.wait_instance(|_| true);
    let o = s.cli(&["daemon", "uninstall"]);
    assert_eq!(o.code, 0, "{o:?}");
    s.wait_down();
    s.clear_calls();
    let src = s.src.to_string_lossy().into_owned();
    let o = s.cli(&["daemon", "install", "--from", &src, "--respect-uninstall"]);
    assert_eq!(
        (o.code, o.out.as_str()),
        (0, "skipped: uninstalled by the user\n"),
        "{o:?}"
    );
    assert!(marker(&s).is_file(), "marker kept");
    assert!(!exists(&s.data.join("service.json")));
    assert!(!exists(&s.bin.join("pernixd")) && !exists(&s.bin.join("pernix")));
    assert_eq!(s.calls(), Vec::<String>::new());
}

/// R11.3: a plain install clears the marker; a flagged install then is a normal no-op.
#[test]
fn explicit_install_after_uninstall_clears_marker() {
    let s = Svc::new("un-clear");
    let o = s.cli(&["daemon", "uninstall"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert!(marker(&s).is_file());
    let o = s.install();
    assert_eq!(o.code, 0, "{o:?}");
    assert!(!exists(&marker(&s)), "marker cleared");
    s.wait_instance(|_| true);
    let src = s.src.to_string_lossy().into_owned();
    let o = s.cli(&["daemon", "install", "--from", &src, "--respect-uninstall"]);
    assert_eq!(o.code, 0, "{o:?}");
    assert!(o.out.starts_with("unchanged\n"), "{o:?}");
}
