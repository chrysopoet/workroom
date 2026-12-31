//! The dependency rule of the architecture principles: dependencies point inward, and no crate
//! depends on a crate it must not know. Read from each crate's manifest, so the rule is checked on
//! every test run.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

/// The `poet-workspace` crates each crate may depend on in its normal `[dependencies]` section.
fn allowed(crate_name: &str) -> &'static [&'static str] {
    match crate_name {
        "poet-workspace" => &[],
        "poet-workspace-fs" => &["poet-workspace"],
        "poet-workspace-testkit" => &["poet-workspace"],
        "poet-workspace-prompt" => &["poet-workspace"],
        // A stand-in for a product that depends on poet-workspace: its tests do the using.
        "poet-workspace-consumer" => &[],
        "poet-workspace-cli" => &[
            "poet-workspace",
            "poet-workspace-fs",
            "poet-workspace-prompt",
        ],
        other => panic!("crate '{other}' has no dependency rule; add one with its ADR"),
    }
}

/// The `poet-workspace` crates named in a manifest's normal dependencies (not dev-dependencies).
fn normal_dependencies(manifest: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut in_normal = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_normal = line == "[dependencies]";
            continue;
        }
        if in_normal {
            let name = line.split(['=', '.', ' ']).next().unwrap_or("").trim();
            if name.starts_with("poet-workspace") {
                found.insert(name.to_string());
            }
        }
    }
    found
}

#[test]
fn every_poet_workspace_crate_depends_only_on_its_allowed_crates() {
    let crates_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut checked = 0;
    for entry in fs::read_dir(&crates_dir).expect("read crates/") {
        let dir = entry.expect("crate directory").path();
        let manifest_path = dir.join("Cargo.toml");
        if !manifest_path.exists() {
            continue;
        }
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let manifest = fs::read_to_string(&manifest_path).expect("read manifest");
        let expected: BTreeSet<String> = allowed(&name).iter().map(|s| s.to_string()).collect();
        assert_eq!(
            normal_dependencies(&manifest),
            expected,
            "{name} depends on crates its rule does not allow"
        );
        checked += 1;
    }
    assert_eq!(checked, 6, "every crate in crates/ must have a rule");
}

#[test]
fn the_core_depends_on_nothing_at_all() {
    let manifest = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../poet-workspace/Cargo.toml"),
    )
    .unwrap();
    let section = manifest
        .split("[dependencies]")
        .nth(1)
        .expect("a [dependencies] section")
        .split('[')
        .next()
        .unwrap();
    assert!(
        section.trim().is_empty(),
        "the core has dependencies: {section}"
    );
}
