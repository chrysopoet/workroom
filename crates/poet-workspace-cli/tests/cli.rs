//! End-to-end tests of the `poet-workspace` command: the real binary, a scratch home, real
//! folders. Each checks the exit code, standard output, and the `--json` shape, which is validated
//! against the schema the command prints.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use poet_workspace::{Name, Product, Registry};
use poet_workspace_fs::FsRegistry;
use serde_json::Value as Json;

/// A home and a project for one test, removed when it is dropped.
struct Machine {
    base: PathBuf,
    home: PathBuf,
    project: PathBuf,
}

impl Machine {
    fn new(label: &str) -> Machine {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let base = std::env::temp_dir().join(format!(
            "poet-workspace-cli-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("home/projects/anvil/src")).unwrap();
        fs::create_dir_all(base.join("home/projects/anvil/.git")).unwrap();
        let base = fs::canonicalize(&base).unwrap();
        Machine {
            home: base.join("home"),
            project: base.join("home/projects/anvil"),
            base,
        }
    }

    fn dir(&self, path: &str) -> PathBuf {
        let dir = self.base.join(path);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_poet-workspace"));
        command
            .args(args)
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env_remove("POET_WORKSPACE_ROOT")
            .env_remove("WORKROOM_ASSUME_TERMINAL")
            .stdin(Stdio::null());
        command
    }

    /// Runs the command in `cwd`, with nothing on standard input.
    fn run_in(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args).output().unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_in(&self.project, args)
    }

    /// Runs the command as if on a terminal, with `answer` typed.
    #[cfg(unix)]
    fn answer(&self, args: &[&str], answer: &str) -> Output {
        self.answer_in(&self.project, args, answer)
    }

    #[cfg(unix)]
    fn answer_in(&self, cwd: &Path, args: &[&str], answer: &str) -> Output {
        // Keep stdout as a pipe and attach real terminal descriptors for questions.
        Command::new("python3")
            .arg("-c")
            .arg(
                r#"
import os, pty, subprocess, sys, termios
master, slave = pty.openpty()
mode = termios.tcgetattr(slave)
mode[3] &= ~termios.ECHO
mode[1] &= ~termios.ONLCR
termios.tcsetattr(slave, termios.TCSANOW, mode)
p = subprocess.Popen(sys.argv[2:], stdin=slave, stderr=slave)
if sys.argv[1] == "replace-then-confirm":
    import select
    data = b''
    while b'Products:' not in data:
        assert select.select([master], [], [], 5)[0]
        data += os.read(master, 4096)
    subprocess.check_call([sys.argv[2], 'delete', 'app', '--yes'])
    subprocess.check_call([sys.argv[2], 'init', '--name', 'app'])
    os.write(master, b'app\n')
else:
    os.write(master, sys.argv[1].encode() or b'\x04')
try:
    code = p.wait(timeout=10)
finally:
    if p.poll() is None:
        p.kill()
        p.wait()
os.set_blocking(master, False)
try:
    sys.stderr.buffer.write(os.read(master, 65536))
except BlockingIOError:
    pass
sys.exit(code)
"#,
            )
            .arg(answer)
            .arg(env!("CARGO_BIN_EXE_poet-workspace"))
            .args(args)
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env_remove("POET_WORKSPACE_ROOT")
            .output()
            .unwrap()
    }

    fn registry(&self) -> FsRegistry {
        FsRegistry::for_home(&self.home)
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn schema() -> Json {
    let output = Command::new(env!("CARGO_BIN_EXE_poet-workspace"))
        .arg("schema")
        .output()
        .unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).expect("schema is JSON")
}

/// Checks a JSON value against the schema of one output, as `poet-workspace schema` describes it.
fn assert_matches(output_name: &str, value: &Json) {
    let mut document = schema();
    let defs = document["$defs"].take();
    let mut one = document["outputs"][output_name].take();
    assert!(!one.is_null(), "no schema for output '{output_name}'");
    one["$defs"] = defs;
    let validator = jsonschema::validator_for(&one).expect("a valid schema");
    let problems: Vec<String> = validator
        .iter_errors(value)
        .map(|e| e.to_string())
        .collect();
    assert!(
        problems.is_empty(),
        "{output_name} does not match its schema: {problems:?}\n{value:#}"
    );
}

/// The JSON a successful command printed, checked against its schema.
fn json_ok(output: &Output, output_name: &str) -> Json {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}\n{}",
        stdout(output),
        stderr(output)
    );
    let value: Json = serde_json::from_slice(&output.stdout).expect("JSON on standard output");
    assert_matches(output_name, &value);
    value
}

/// The code of a JSON error, checked against the error schema, and the exit code.
fn json_error(output: &Output, exit: i32) -> String {
    assert_eq!(output.status.code(), Some(exit), "{}", stderr(output));
    assert!(output.stdout.is_empty(), "an error prints no result");
    // A prompt, when there was one, comes before the error. On a terminal the user's answer ends
    // the prompt's line; through a pipe nothing is echoed, so the error starts on that line.
    let text = stderr(output);
    let line = text.lines().last().unwrap_or("");
    let json = &line[line.find('{').unwrap_or(0)..];
    let value: Json = serde_json::from_str(json).expect("a JSON error");
    assert_matches("error", &value);
    value["error"]["code"].as_str().unwrap().to_string()
}

#[test]
fn init_creates_the_workspace_of_the_repository_and_show_finds_it_from_below() {
    let machine = Machine::new("init");
    let created = json_ok(&machine.run(&["--json", "init", "--name", "anvil"]), "init");
    assert_eq!(created["name"], "anvil");
    assert_eq!(created["dir"], machine.project.to_string_lossy().as_ref());
    assert_eq!(created["exists"], true);
    let folder = machine.home.join(".chrysopoet/workspaces/anvil");
    assert_eq!(created["folder"], folder.to_string_lossy().as_ref());
    assert!(folder.join("workroom").is_dir());

    let shown = json_ok(
        &machine.run_in(&machine.project.join("src"), &["--json", "show"]),
        "show",
    );
    assert_eq!(shown["name"], "anvil");
}

#[test]
fn init_says_what_it_did_in_text() {
    let machine = Machine::new("init-text");
    let output = machine.run(&["init", "--name", "anvil"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).starts_with("workspace 'anvil' created for "),
        "{}",
        stdout(&output)
    );
    assert!(stderr(&output).is_empty());
}

#[test]
fn simulated_terminal_environment_cannot_enable_prompts() {
    let machine = Machine::new("pipe");
    let output = machine
        .command(&machine.project, &["init", "--json"])
        .env("WORKROOM_ASSUME_TERMINAL", "1")
        .output()
        .unwrap();
    assert_eq!(json_error(&output, 2), "no_terminal");
}

#[cfg(unix)]
#[test]
fn unattended_terminal_and_eof_never_authorize_changes() {
    let machine = Machine::new("no-input");
    let denied = machine.answer(&["init", "--non-interactive", "--json"], "app\n");
    assert_eq!(json_error(&denied, 2), "no_terminal");
    assert!(!machine.answer(&["init"], "").status.success());
    assert!(!machine.registry().root().exists());
    assert!(machine.run(&["init", "--name", "app"]).status.success());
    let refused = machine.answer(&["--non-interactive", "delete", "app"], "app\n");
    assert!(stderr(&refused).contains("--yes"));
    assert!(!machine
        .answer(&["delete", "app"], " app \n")
        .status
        .success());
    assert!(machine.run(&["show", "app"]).status.success());
}

#[test]
fn init_without_a_name_and_without_a_terminal_names_the_flag() {
    let machine = Machine::new("no-terminal");
    assert_eq!(
        json_error(&machine.run(&["--json", "init"]), 2),
        "no_terminal"
    );
    let text = machine.run(&["init"]);
    assert_eq!(
        stderr(&text).trim(),
        "poet-workspace: there is no terminal to ask on; pass --name"
    );
}

#[test]
#[cfg(unix)]
fn init_on_a_terminal_offers_a_free_name() {
    let machine = Machine::new("prompt");
    let other = machine.dir("elsewhere/anvil");
    assert_eq!(
        machine
            .run_in(&other, &["init", "--name", "anvil"])
            .status
            .code(),
        Some(0)
    );
    let output = machine.answer(&["--json", "init"], "\n");
    let created = json_ok(&output, "init");
    assert_eq!(created["name"], "anvil-2");
    assert!(
        stderr(&output).contains("Workspace name [anvil-2]: "),
        "{}",
        stderr(&output)
    );
}

#[test]
#[cfg(unix)]
fn init_in_a_subfolder_asks_for_the_main_directory_with_the_repository_as_default() {
    let machine = Machine::new("subfolder");
    let src = machine.project.join("src");
    let output = machine.answer_in(&src, &["--json", "init"], "\n\n");
    let created = json_ok(&output, "init");
    assert_eq!(created["dir"], machine.project.to_string_lossy().as_ref());
    assert_eq!(created["name"], "anvil");
    let prompt = stderr(&output);
    assert!(
        prompt.contains(&format!(
            "Main directory [{}] ('.' for {}, or a path): ",
            machine.project.display(),
            src.display()
        )),
        "{prompt}"
    );
}

#[test]
#[cfg(unix)]
fn init_in_a_subfolder_takes_that_folder_when_the_answer_is_a_dot() {
    let machine = Machine::new("dot");
    let src = machine.project.join("src");
    let created = json_ok(
        &machine.answer_in(&src, &["--json", "init", "--name", "inner"], ".\n"),
        "init",
    );
    assert_eq!(created["dir"], src.to_string_lossy().as_ref());
    assert_eq!(created["name"], "inner");
}

#[test]
fn init_with_no_terminal_in_a_subfolder_uses_the_repository_and_says_so() {
    let machine = Machine::new("script-subfolder");
    let src = machine.project.join("src");
    let created = json_ok(
        &machine.run_in(&src, &["--json", "init", "--name", "anvil"]),
        "init",
    );
    assert_eq!(created["dir"], machine.project.to_string_lossy().as_ref());
}

#[test]
#[cfg(unix)]
fn a_typed_name_is_used() {
    let machine = Machine::new("typed");
    let created = json_ok(&machine.answer(&["--json", "init"], "mine\n"), "init");
    assert_eq!(created["name"], "mine");
}

#[test]
fn init_with_dir_uses_that_directory() {
    let machine = Machine::new("dir");
    let other = machine.dir("other");
    let other_text = other.to_string_lossy().into_owned();
    let created = json_ok(
        &machine.run(&["--json", "init", "--name", "other", "--dir", &other_text]),
        "init",
    );
    assert_eq!(created["dir"], other_text.as_str());
    let missing = machine.base.join("missing").to_string_lossy().into_owned();
    assert_eq!(
        json_error(
            &machine.run(&["--json", "init", "--name", "x", "--dir", &missing]),
            2
        ),
        "no_such_directory"
    );
}

#[test]
fn every_refusal_of_init_has_its_code_and_creates_nothing() {
    let machine = Machine::new("refusals");
    machine.run(&["init", "--name", "anvil"]);
    let inside = machine.project.join("src");
    let inside_text = inside.to_string_lossy().into_owned();
    let elsewhere = machine.dir("elsewhere");
    let cases: [(&Path, Vec<&str>, &str); 5] = [
        (
            &machine.project,
            vec!["init", "--name", "second"],
            "directory_taken",
        ),
        (&inside, vec!["init", "--name", "second"], "directory_taken"),
        (
            &machine.project,
            vec!["init", "--name", "inner", "--dir", &inside_text],
            "inside_workspace",
        ),
        (&elsewhere, vec!["init", "--name", "ANVIL"], "name_taken"),
        (&elsewhere, vec!["init", "--name", "a/b"], "invalid_name"),
    ];
    for (cwd, args, code) in cases {
        let mut with_json = vec!["--json"];
        with_json.extend_from_slice(&args);
        assert_eq!(
            json_error(&machine.run_in(cwd, &with_json), 2),
            code,
            "{args:?}"
        );
    }
    let listed = json_ok(&machine.run(&["--json", "list"]), "list");
    assert_eq!(listed["workspaces"].as_array().unwrap().len(), 1);
    let nested = machine.run(&[
        "--json",
        "init",
        "--name",
        "inner",
        "--dir",
        &inside_text,
        "--nested",
    ]);
    json_ok(&nested, "init");
}

#[test]
fn init_in_the_home_directory_or_the_data_folder_is_refused() {
    let machine = Machine::new("refused");
    let data = machine.dir("home/.chrysopoet/ledgerbook");
    for cwd in [&machine.home, &data] {
        assert_eq!(
            json_error(&machine.run_in(cwd, &["--json", "init", "--name", "x"]), 2),
            "refused_directory",
            "{}",
            cwd.display()
        );
    }
    let text = machine.run_in(&machine.home, &["init", "--name", "x"]);
    assert!(stderr(&text).contains("--dir"), "{}", stderr(&text));
    let listed = json_ok(&machine.run(&["--json", "list"]), "list");
    assert!(listed["workspaces"].as_array().unwrap().is_empty());
}

#[test]
fn the_message_says_what_to_do_next() {
    let machine = Machine::new("next");
    let output = machine.run(&["show"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        stderr(&output).trim(),
        "poet-workspace: there is no workspace for this directory; run `poet-workspace init` to create one"
    );
}

#[test]
fn first_use_is_read_only_then_concurrent_and_explained() {
    let m = Machine::new("discovery");
    let child = m.project.join("src");
    let path = child.to_str().unwrap();
    let proposal = json_ok(&m.run(&["propose", "--json", "--dir", path]), "propose");
    assert_eq!(proposal["reason"], "git");
    assert_eq!(proposal["command"][1], "init");
    assert_eq!(
        json_error(&m.run_in(&m.home, &["propose", "--json"]), 2),
        "refused_directory"
    );
    assert!(!m.registry().root().exists());
    let children: Vec<_> = (0..4)
        .map(|_| {
            m.command(&m.project, &["ensure", "--dir", path, "--json"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let created = children
        .into_iter()
        .map(|p| json_ok(&p.wait_with_output().unwrap(), "ensure"))
        .filter(|j| j["created"] == true)
        .count();
    assert_eq!(created, 1);
    assert_eq!(
        json_error(&m.run(&["ensure", "--exact", "--dir", path, "--json"]), 2),
        "inside_workspace"
    );
    let existing = json_ok(&m.run(&["propose", "--dir", path, "--json"]), "propose");
    assert!(existing["command"].is_null());
    let found = json_ok(
        &m.run(&["show", "--dir", path, "--explain", "--json"]),
        "show",
    );
    assert_eq!(found["resolution"]["match"], "ancestor");
    assert!(m
        .run(&["init", "--dir", path, "--nested", "--name", "child"])
        .status
        .success());
    let found = json_ok(
        &m.run(&["show", "--dir", path, "--explain", "--json"]),
        "show",
    );
    assert_eq!(found["resolution"]["match"], "exact");
    assert_eq!(found["resolution"]["parent"], "anvil");
    let list = json_ok(&m.run(&["list", "--tree", "--json"]), "list");
    assert_eq!(list["count"], 2);
    assert_eq!(list["workspaces"][0]["current"], true);
    assert!(list["workspaces"][0].get("holder").is_none());
    assert_eq!(stdout(&m.run(&["list", "--names"])), "anvil\nchild\n");
    assert_eq!(stdout(&m.run(&["list", "--missing", "--names"])), "");
    let _hold = m
        .registry()
        .hold(
            &Name::parse("child").unwrap(),
            &Product::parse("demo").unwrap(),
        )
        .unwrap();
    let held = json_ok(&m.run(&["list", "--in-use", "--json"]), "list");
    assert_eq!(held["count"], 1);
    assert_eq!(held["workspaces"][0]["holder"], "demo");
}

#[test]
fn explained_directory_follows_a_link() {
    #[cfg(unix)]
    {
        let m = Machine::new("link");
        let link = m.base.join("alias");
        std::os::unix::fs::symlink(&m.project, &link).unwrap();
        assert!(m.run(&["ensure", "--dir", "."]).status.success());
        let shown = json_ok(
            &m.run(&[
                "show",
                "--dir",
                link.to_str().unwrap(),
                "--explain",
                "--json",
            ]),
            "show",
        );
        assert_eq!(shown["resolution"]["requested"], link.to_str().unwrap());
        assert_eq!(shown["resolution"]["resolved"], m.project.to_str().unwrap());
    }
}

#[test]
fn an_exact_child_can_precede_its_parent() {
    let m = Machine::new("child-first");
    let child = m.project.join("src");
    let args = [
        "ensure",
        "--exact",
        "--dir",
        child.to_str().unwrap(),
        "--json",
    ];
    assert_eq!(json_ok(&m.run(&args), "ensure")["created"], true);
    assert_eq!(json_ok(&m.run(&args), "ensure")["created"], false);
    assert!(m.run(&["init", "--name", "root"]).status.success());
    let found = json_ok(&m.run_in(&child, &["show", "--explain", "--json"]), "show");
    assert_eq!(found["resolution"]["parent"], "root");
    let folder = m.dir("ordinary");
    assert_eq!(
        json_ok(&m.run_in(&folder, &["propose", "--json"]), "propose")["reason"],
        "directory"
    );
}

#[test]
fn list_shows_every_workspace_and_marks_a_missing_directory() {
    let machine = Machine::new("list");
    let empty = machine.run(&["list"]);
    assert!(
        stdout(&empty).contains("no workspaces"),
        "{}",
        stdout(&empty)
    );
    machine.run(&["init", "--name", "anvil"]);
    let gone = machine.dir("gone");
    machine.run_in(&gone, &["init", "--name", "gone"]);
    fs::remove_dir_all(&gone).unwrap();
    let listed = json_ok(&machine.run(&["--json", "list"]), "list");
    let rows: Vec<(String, bool)> = listed["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            (
                w["name"].as_str().unwrap().to_string(),
                w["exists"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(rows, [("anvil".into(), true), ("gone".into(), false)]);
    assert!(stdout(&machine.run(&["list"])).contains("(missing)"));
}

#[test]
fn show_by_name_and_an_unknown_name() {
    let machine = Machine::new("show");
    machine.run(&["init", "--name", "anvil"]);
    let elsewhere = machine.dir("elsewhere");
    let shown = json_ok(
        &machine.run_in(&elsewhere, &["--json", "show", "ANVIL"]),
        "show",
    );
    assert_eq!(shown["name"], "anvil");
    assert_eq!(
        json_error(&machine.run(&["--json", "show", "nobody"]), 2),
        "no_such_workspace"
    );
}

#[test]
fn move_points_a_workspace_at_the_directory_found_from_here() {
    let machine = Machine::new("move");
    machine.run(&["init", "--name", "anvil"]);
    let moved_to = machine.dir("moved/anvil");
    fs::create_dir_all(moved_to.join(".git")).unwrap();
    let src = machine.dir("moved/anvil/src");
    let moved = json_ok(&machine.run_in(&src, &["--json", "move", "anvil"]), "move");
    assert_eq!(moved["dir"], moved_to.to_string_lossy().as_ref());
    let shown = json_ok(&machine.run_in(&src, &["--json", "show"]), "show");
    assert_eq!(shown["name"], "anvil");
}

#[test]
fn rename_moves_every_products_data() {
    let machine = Machine::new("rename");
    machine.run(&["init", "--name", "old"]);
    let data = machine.home.join(".chrysopoet/workspaces/old/bench");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("results"), "data").unwrap();
    let renamed = json_ok(&machine.run(&["--json", "rename", "old", "new"]), "rename");
    assert_eq!(renamed["old"], "old");
    assert_eq!(renamed["workspace"]["name"], "new");
    assert_eq!(
        fs::read_to_string(
            machine
                .home
                .join(".chrysopoet/workspaces/new/bench/results")
        )
        .unwrap(),
        "data"
    );
}

#[test]
#[cfg(unix)]
fn delete_needs_confirmation_and_never_touches_the_project() {
    let machine = Machine::new("delete");
    fs::write(machine.project.join("keep.txt"), "mine").unwrap();
    machine.run(&["init", "--name", "anvil"]);
    assert_eq!(
        json_error(&machine.run(&["--json", "delete", "anvil"]), 2),
        "no_terminal"
    );
    assert_eq!(
        json_error(
            &machine.answer(&["--json", "delete", "anvil"], "wrong\n"),
            2
        ),
        "not_confirmed"
    );
    assert!(machine.home.join(".chrysopoet/workspaces/anvil").is_dir());
    let typed = machine.answer(&["--json", "delete", "anvil"], "anvil\n");
    let deleted = json_ok(&typed, "delete");
    assert_eq!(deleted["name"], "anvil");
    assert!(!machine.home.join(".chrysopoet/workspaces/anvil").exists());
    assert_eq!(
        fs::read_to_string(machine.project.join("keep.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn review_binds_all_changes_and_preserves_a_replacement() {
    let m = Machine::new("review");
    let file = m.base.join("saved.json");
    let path = file.to_str().unwrap();
    let dir = m.dir("other");
    let target = dir.to_str().unwrap();
    assert!(m.run(&["init", "--name", "app"]).status.success());
    let folder = m.registry().root().join("app");
    fs::create_dir(folder.join("bench")).unwrap();
    assert_eq!(
        json_error(
            &m.run(&["delete", "app", "--yes", "--dry-run", "--json"]),
            2
        ),
        "usage"
    );
    for args in [
        vec!["move", "app", "--dir", target],
        vec!["rename", "app", "new"],
        vec!["delete", "new"],
    ] {
        let mut dry_text = args.clone();
        dry_text.push("--dry-run");
        let plain = m.run(&dry_text);
        assert!(plain.status.success(), "{}", stderr(&plain));
        let rendered = stdout(&plain);
        assert!(
            !rendered.contains('"') && !rendered.contains('['),
            "plain text dry-run emitted JSON syntax:\n{rendered}"
        );
        assert!(
            rendered.contains("Products: bench\n"),
            "plain text dry-run missing clean product list:\n{rendered}"
        );
        if args[0] != "delete" {
            assert!(
                rendered.contains("Proposed name: "),
                "plain text dry-run missing proposed target:\n{rendered}"
            );
        }

        let mut dry = args.clone();
        dry.extend(["--dry-run", "--json"]);
        let preview = json_ok(&m.run(&dry), "preview");
        assert_eq!(preview["products"][0], "bench");
        fs::write(&file, preview.to_string()).unwrap();
        let mut apply = args.clone();
        if args[0] == "delete" {
            apply.push("--yes");
        }
        apply.extend(["--expect", path, "--json"]);
        if args[0] == "delete" {
            assert!(m.run(&["delete", "new", "--yes"]).status.success());
            assert!(m
                .run(&["init", "--name", "new", "--dir", target])
                .status
                .success());
            let empty_plain = m.run(&["delete", "new", "--dry-run"]);
            assert!(empty_plain.status.success(), "{}", stderr(&empty_plain));
            assert!(
                stdout(&empty_plain).contains("Products: none\n"),
                "{}",
                stdout(&empty_plain)
            );
            fs::create_dir(m.registry().root().join("new/bench")).unwrap();
            assert_eq!(json_error(&m.run(&apply), 2), "usage");
            assert!(m.run(&["show", "new"]).status.success());
        } else {
            json_ok(&m.run(&apply), args[0]);
        }
    }
}

#[test]
fn inspection_preserves_staging_and_identifies_an_active_writer() {
    let m = Machine::new("diagnose");
    let registry = m.registry();
    let root = registry.root();
    let doctor = || json_ok(&m.run(&["doctor", "--json"]), "doctor");
    assert_eq!(doctor()["findings"][0]["code"], "absent");
    let plain_doctor = m.run(&["doctor"]);
    assert!(plain_doctor.status.success(), "{}", stderr(&plain_doctor));
    let plain_doctor_out = stdout(&plain_doctor);
    assert!(
        plain_doctor_out.contains("\nabsent ") && !plain_doctor_out.contains('"'),
        "plain text doctor emitted JSON quotes:\n{plain_doctor_out}"
    );
    assert!(!root.exists());
    assert!(m.run(&["init", "--name", "app"]).status.success());
    let pending = root.join(".deleting-app-1-0");
    let guard = registry.begin_change().unwrap();
    fs::create_dir(&pending).unwrap();
    assert_eq!(doctor()["findings"][0]["code"], "busy");
    drop(guard);
    for name in [
        "reserve",
        "bad/workroom",
        "duplicate/workroom",
        ".pending-app-2-1",
    ] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    fs::write(root.join("bad/workroom/workspace"), "relative").unwrap();
    fs::copy(
        root.join("app/workroom/workspace"),
        root.join("duplicate/workroom/workspace"),
    )
    .unwrap();
    fs::write(root.join("app/workroom/workspace.pending-1"), "partial").unwrap();
    fs::create_dir_all(root.join("APP")).unwrap();
    fs::rename(&m.project, m.base.join("relocated")).unwrap();
    let output = m.run_in(&m.home, &["doctor", "--json"]);
    let report = json_ok(&output, "doctor");
    let has = |code: &str| {
        report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["code"] == code)
    };
    for code in [
        "unavailable_root",
        "record",
        "occupied",
        "duplicate",
        "cleanup_pending",
        "pending",
    ] {
        assert!(has(code), "{report}");
    }
    if !root.join("APP/workroom").exists() {
        assert!(has("case_conflict"));
    }
    assert!(pending.is_dir());
    assert_eq!(
        fs::read_to_string(root.join("app/workroom/workspace.pending-1")).unwrap(),
        "partial"
    );
}

#[cfg(unix)]
#[test]
fn replacement_while_prompting_is_never_deleted() {
    let m = Machine::new("replacement");
    assert!(m.run(&["init", "--name", "app"]).status.success());
    let result = m.answer(&["delete", "app"], "replace-then-confirm");
    assert_eq!(result.status.code(), Some(2), "{}", stderr(&result));
    assert!(stderr(&result).contains("workspace changed"));
    assert!(m.run(&["show", "app"]).status.success());
}

#[test]
fn external_and_rust_holders_observe_each_other() {
    use std::io::{BufRead, BufReader};
    let m = Machine::new("interop");
    assert!(m.run(&["init", "--name", "anvil"]).status.success());
    let registry = m.registry();
    let rust = registry
        .hold(
            &Name::parse("anvil").unwrap(),
            &Product::parse("bench").unwrap(),
        )
        .unwrap();
    let mut python = Command::new(if cfg!(windows){"python"}else{"python3"})
        .arg("-c")
        .arg(
            r#"
import sys, os
if os.name == 'nt':
    import ctypes as c, msvcrt
    from ctypes import wintypes as w
    kernel = c.WinDLL("kernel32", use_last_error=True)
    with open('.registry.lock', 'r+b') as gate, open('anvil/bench/in-use', 'r+b') as product:
        def lock(file, flags):
            offset = c.create_string_buffer(32)
            return kernel.LockFileEx(w.HANDLE(msvcrt.get_osfhandle(file.fileno())), flags, 0, -1, -1, offset)
        assert lock(gate, 2)
        assert not lock(product, 3) and c.get_last_error() == 33
        assert lock(product, 0)
        gate.close()
        print('held', flush=True)
        sys.stdin.readline()
    sys.exit(0)
import fcntl
with open('.registry.lock', 'r+b') as gate, open('anvil/bench/in-use', 'r+b') as product:
    fcntl.flock(gate, fcntl.LOCK_EX)
    try:
        fcntl.flock(product, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        pass
    else:
        raise AssertionError('missing Rust hold')
    fcntl.flock(product, fcntl.LOCK_SH)
    fcntl.flock(gate, fcntl.LOCK_UN)
    print('held', flush=True)
    sys.stdin.readline()
"#,
        )
        .current_dir(registry.root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(python.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line.trim(), "held");
    drop(rust);
    assert_eq!(
        json_error(&m.run(&["--json", "rename", "anvil", "other"]), 2),
        "in_use"
    );
    assert_eq!(
        json_error(&m.run(&["--json", "delete", "anvil", "--yes"]), 2),
        "in_use"
    );
    drop(python.stdin.take());
    assert!(python.wait().unwrap().success());
    assert!(m.run(&["rename", "anvil", "other"]).status.success());
}

#[test]
fn a_held_workspace_is_not_renamed_or_deleted() {
    let machine = Machine::new("held");
    machine.run(&["init", "--name", "anvil"]);
    let registry = machine.registry();
    let hold = registry
        .hold(
            &Name::parse("anvil").unwrap(),
            &Product::parse("bench").unwrap(),
        )
        .unwrap();
    assert_eq!(
        json_error(&machine.run(&["--json", "delete", "anvil", "--yes"]), 2),
        "in_use"
    );
    let text = machine.run(&["rename", "anvil", "other"]);
    assert_eq!(
        stderr(&text).trim(),
        "poet-workspace: workspace 'anvil' is in use by bench; stop it and try again"
    );
    drop(hold);
    json_ok(
        &machine.run(&["--json", "delete", "anvil", "--yes"]),
        "delete",
    );
}

#[test]
fn a_usage_error_is_one_line_and_exit_code_2_and_json_when_asked() {
    let machine = Machine::new("usage");
    let output = machine.run(&["frobnicate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).starts_with("poet-workspace: "),
        "{}",
        stderr(&output)
    );
    assert_eq!(stderr(&output).lines().count(), 1);
    assert_eq!(
        json_error(&machine.run(&["--json", "frobnicate"]), 2),
        "usage"
    );
    assert_eq!(json_error(&machine.run(&["--json"]), 2), "usage");
}

#[test]
fn help_and_version_go_to_standard_output() {
    let machine = Machine::new("help");
    for args in [&["--help"][..], &["--version"][..], &["init", "--help"][..]] {
        let output = machine.run(args);
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert!(
            !output.stdout.is_empty() && output.stderr.is_empty(),
            "{args:?}"
        );
    }
}

#[test]
fn schema_version_and_actionable_errors() {
    let contract = schema();
    assert_eq!(contract["interface_version"], 2);
    assert_eq!(contract["product_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        contract["commands"]["init"]["required_unattended"],
        "--name"
    );
    let machine = Machine::new("context");
    let usage = stderr(&machine.run(&["rename", "old"]));
    assert!(
        usage.contains("<NEW>") && usage.contains("Usage:") && usage.lines().count() == 1,
        "{usage}"
    );
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = machine
        .command(&machine.project, &["--json", "init", "--name", "owner"])
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(json_error(&output, 141), "output");
    let failure: Json = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(failure["error"]["details"]["committed"], true);
    let conflict = machine.run(&["init", "--json", "--name", "new", "--dir", "."]);
    assert_eq!(json_error(&conflict, 2), "directory_taken");
    let failure: Json = serde_json::from_slice(&conflict.stderr).unwrap();
    assert_eq!(
        failure["error"]["details"]["suggestion"],
        "poet-workspace show owner"
    );
    let damaged = machine.registry().root().join("broken/workroom");
    fs::create_dir_all(&damaged).unwrap();
    let result = json_ok(&machine.run(&["list", "--json"]), "list");
    assert_eq!(result["issues"][0]["name"], "broken");
    assert_eq!(result["workspaces"][0]["state"], "present");
}

#[test]
fn a_closed_output_is_exit_code_141() {
    let machine = Machine::new("closed");
    // The reading end is closed before the command starts, so its first write finds no reader.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = machine
        .command(&machine.project, &["schema"])
        .stdout(writer)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(141));
}

#[test]
fn the_schema_lists_every_error_code_and_matches_its_snapshot() {
    let document = schema();
    let snapshot = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/schema.json");
    let text = format!("{}\n", serde_json::to_string_pretty(&document).unwrap());
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        fs::write(&snapshot, &text).unwrap();
    }
    let stored = fs::read_to_string(&snapshot)
        .expect("a stored snapshot; run with UPDATE_SNAPSHOTS=1 to write it");
    assert_eq!(
        text, stored,
        "the schema changed; if intended, run with UPDATE_SNAPSHOTS=1"
    );
    for output in ["init", "list", "show", "move", "rename", "delete", "error"] {
        assert!(
            !document["outputs"][output].is_null(),
            "no schema for {output}"
        );
    }
}

#[test]
fn poet_workspace_root_env_overrides_registry_and_rejects_relative_paths() {
    let machine = Machine::new("root-env");
    let custom_root = machine.base.join("custom-registry");

    let created = machine
        .command(&machine.project, &["--json", "init", "--name", "anvil"])
        .env("POET_WORKSPACE_ROOT", &custom_root)
        .output()
        .unwrap();
    assert!(created.status.success(), "{}", stderr(&created));
    assert!(custom_root.join("anvil/workroom/workspace").is_file());
    assert!(!machine.home.join(".chrysopoet/workspaces/anvil").exists());

    let shown = machine
        .command(&machine.project, &["--json", "show"])
        .env("POET_WORKSPACE_ROOT", &custom_root)
        .output()
        .unwrap();
    assert!(shown.status.success(), "{}", stderr(&shown));
    let body: Json = serde_json::from_str(&stdout(&shown)).unwrap();
    assert_eq!(body["name"], "anvil");

    let doctor = machine
        .command(&machine.project, &["--json", "doctor"])
        .env("POET_WORKSPACE_ROOT", &custom_root)
        .output()
        .unwrap();
    assert!(doctor.status.success(), "{}", stderr(&doctor));
    let doc_body: Json = serde_json::from_str(&stdout(&doctor)).unwrap();
    assert_eq!(doc_body["registrations"], 1);
    assert_eq!(doc_body["count"], 0);

    // Negative control: relative POET_WORKSPACE_ROOT is refused cleanly.
    let bad = machine
        .command(&machine.project, &["--json", "list"])
        .env("POET_WORKSPACE_ROOT", "relative/registry")
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(1));
    let err_body: Json = serde_json::from_str(&stderr(&bad)).unwrap();
    assert_eq!(err_body["error"]["code"], "unusable");
}
