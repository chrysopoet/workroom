//! The documentation rules, checked on every test run: the main README is short and links every
//! component's README, every component has one, and the golden path of the main README is run for
//! real, so it cannot go stale unseen.

use std::fs;
use std::path::{Path, PathBuf};

/// The most lines the main README may have. ADR bnsa sets the limit.
const MAX_MAIN_README_LINES: usize = 100;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn main_readme() -> String {
    fs::read_to_string(repository().join("README.md")).expect("the main README")
}

#[test]
fn the_main_readme_is_short() {
    let lines = main_readme().lines().count();
    assert!(
        lines <= MAX_MAIN_README_LINES,
        "the main README has {lines} lines; move detail to the README of the component that owns it"
    );
}

#[test]
fn every_component_has_a_readme_that_the_main_readme_links() {
    let main = main_readme();
    let mut names: Vec<String> = fs::read_dir(repository().join("crates"))
        .expect("read crates/")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("Cargo.toml").exists())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 6, "found {names:?}");
    for name in names {
        let readme = repository().join("crates").join(&name).join("README.md");
        let text = fs::read_to_string(&readme)
            .unwrap_or_else(|_| panic!("component {name} has no README.md"));
        assert!(
            text.trim().len() > 100,
            "the README of {name} is hardly written"
        );
        assert!(
            main.contains("(crates/)"),
            "the main README does not link the crates/ folder"
        );
    }
}

/// The text of the first `sh` block under the heading "Golden path". Only the Unix test runs it.
#[cfg(unix)]
fn golden_path() -> String {
    let readme = main_readme();
    let after_heading = readme.split("### Use").nth(1).expect("a 'Use' heading");
    let block = after_heading
        .split("```sh\n")
        .nth(1)
        .expect("an sh block under the heading");
    block
        .split("\n```")
        .next()
        .expect("the end of the block")
        .to_string()
}

#[cfg(unix)]
#[test]
fn the_golden_path_of_the_main_readme_runs() {
    use std::process::{Command, Stdio};

    let root =
        std::env::temp_dir().join(format!("poet-workspace-golden-path-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (home, project) = (root.join("home"), root.join("home/anvil"));
    fs::create_dir_all(project.join("src")).unwrap();
    fs::create_dir_all(project.join(".git")).unwrap();

    // `poet-workspace` is on the PATH, as the README's Install section makes it.
    let binary = Path::new(env!("CARGO_BIN_EXE_poet-workspace"));
    let path = format!(
        "{}:{}",
        binary.parent().unwrap().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let output = Command::new("sh")
        .args(["-ec", &golden_path()])
        .current_dir(&project)
        .env("HOME", &home)
        .env("PATH", &path)
        .env_remove("POET_WORKSPACE_ROOT")
        .env_remove("WORKROOM_ROOT")
        .stdin(Stdio::null())
        .output()
        .expect("run sh");
    let shown = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "the golden path failed:\n{shown}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        shown.contains("name: anvil"),
        "show names the workspace:\n{shown}"
    );
    assert!(
        home.join(".chrysopoet/workspaces/anvil/workroom").is_dir(),
        "the workspace folder was made"
    );
    let _ = fs::remove_dir_all(&root);
}
