//! The questions, answered through a buffer, over an in-memory registry and fake directories.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use poet_workspace::Workspaces;
use poet_workspace_prompt::{ask_new_workspace, confirm_deletion, AskError, Choice};
use poet_workspace_testkit::{FakeDirectories, MemoryRegistry};

type Store = Workspaces<MemoryRegistry, FakeDirectories>;

fn store() -> Store {
    let dirs = FakeDirectories::new()
        .with_dir("/home/me")
        .with_repository("/w/mono")
        .with_dir("/w/mono/services/api")
        .with_dir("/w/mono/libs")
        .with_dir("/w/notes");
    Workspaces::new(MemoryRegistry::new(), dirs, PathBuf::from("/home/me"))
}

fn ask(
    store: &Store,
    start: &str,
    dir: Option<&str>,
    name: Option<&str>,
    answers: &str,
) -> (Result<Choice, AskError>, String) {
    let mut out = Vec::new();
    let choice = ask_new_workspace(
        store,
        Path::new(start),
        dir.map(Path::new),
        name,
        &mut Cursor::new(answers.to_string()),
        &mut out,
    );
    (choice, String::from_utf8(out).unwrap())
}

fn choice(dir: &str, name: &str) -> Choice {
    Choice {
        dir: PathBuf::from(dir),
        name: name.to_string(),
    }
}

#[test]
fn in_a_subfolder_of_a_repository_the_main_directory_is_asked_with_the_root_as_default() {
    let store = store();
    let (got, prompt) = ask(&store, "/w/mono/services/api", None, None, "\n\n");
    assert_eq!(got.unwrap(), choice("/w/mono", "mono"));
    assert!(
        prompt.contains("Main directory [/w/mono] ('.' for /w/mono/services/api, or a path): "),
        "{prompt}"
    );
    assert!(prompt.contains("Workspace name [mono]: "), "{prompt}");
}

#[test]
fn a_dot_chooses_the_folder_the_user_is_in_and_the_name_follows_it() {
    let store = store();
    let (got, prompt) = ask(&store, "/w/mono/services/api", None, None, ".\n\n");
    assert_eq!(got.unwrap(), choice("/w/mono/services/api", "api"));
    assert!(prompt.contains("Workspace name [api]: "), "{prompt}");
}

#[test]
fn a_relative_path_is_taken_from_where_the_user_is() {
    let store = store();
    let (got, _) = ask(
        &store,
        "/w/mono/services/api",
        None,
        Some("x"),
        "../../libs\n",
    );
    let got = got.unwrap();
    assert_eq!(got.dir, PathBuf::from("/w/mono/services/api/../../libs"));
    assert_eq!(got.name, "x");
}

#[test]
fn a_directory_that_does_not_exist_is_refused_before_the_name_is_asked() {
    let store = store();
    let (got, prompt) = ask(&store, "/w/mono/services/api", None, None, "/nowhere\n");
    assert!(matches!(
        got,
        Err(AskError::Workspace(poet_workspace::Error::NoSuchDirectory(
            _
        )))
    ));
    assert!(!prompt.contains("Workspace name"), "{prompt}");
}

#[test]
fn at_the_root_of_the_repository_only_the_name_is_asked() {
    let store = store();
    let (got, prompt) = ask(&store, "/w/mono", None, None, "mine\n");
    assert_eq!(got.unwrap(), choice("/w/mono", "mine"));
    assert!(!prompt.contains("'.' for"), "{prompt}");
    assert!(prompt.contains("Main directory: /w/mono\n"), "{prompt}");
}

#[test]
fn what_was_given_is_not_asked() {
    let store = store();
    let (got, prompt) = ask(
        &store,
        "/w/mono/services/api",
        Some("/w/notes"),
        Some("n"),
        "",
    );
    assert_eq!(got.unwrap(), choice("/w/notes", "n"));
    assert!(prompt.is_empty(), "{prompt}");
    let (got, prompt) = ask(&store, "/w/mono/services/api", Some("/w/notes"), None, "\n");
    assert_eq!(got.unwrap(), choice("/w/notes", "notes"));
    assert!(!prompt.contains("'.' for"), "{prompt}");
}

#[test]
fn the_end_of_the_input_cancels_creation() {
    let store = store();
    for input in ["", "\n", "\npartial"] {
        let (got, _) = ask(&store, "/w/mono/services/api", None, None, input);
        assert!(
            matches!(got, Err(AskError::Io(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof)
        );
    }
}

#[test]
fn a_typed_name_is_trimmed() {
    let store = store();
    let (got, _) = ask(&store, "/w/notes", None, None, "  my-work  \n");
    assert_eq!(got.unwrap().name, "my-work");
}

#[test]
fn deleting_needs_the_exact_name() {
    for (answer, expected) in [
        ("anvil\n", true),
        ("Anvil\n", false),
        ("anvil\r\n", true),
        (" anvil\n", false),
        ("anvil \n", false),
        ("anvil", false),
        ("\n", false),
        ("yes\n", false),
        ("anvil2\n", false),
        ("", false),
    ] {
        let mut out = Vec::new();
        let got = confirm_deletion(
            &mut Cursor::new(answer.to_string()),
            &mut out,
            "anvil",
            Path::new("/data/anvil"),
        )
        .unwrap();
        assert_eq!(got, expected, "{answer:?}");
        let prompt = String::from_utf8(out).unwrap();
        assert!(prompt.contains("EVERY product in /data/anvil"), "{prompt}");
    }
}
