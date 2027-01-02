//! Separate processes contending at the registry lock, with independent file handles.
use poet_workspace::{Error, Name, Product, Registry, Workspaces};
use poet_workspace_fs::{FsDirectories, FsRegistry, RECORD_FILE};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "poet-workspace-transactions-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        for folder in ["a", "b", "target", "other"] {
            fs::create_dir(dir.join(folder)).unwrap();
        }
        Self(dir.canonicalize().unwrap())
    }

    fn child(&self, index: usize, action: &str, name: &str, to: &str) -> Child {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "competitor"])
            .env("PW_TEST_DIR", &self.0)
            .env("PW_ACTION", action)
            .env("PW_NAME", name)
            .env("PW_TO", to)
            .env("PW_INDEX", index.to_string())
            .spawn()
            .unwrap()
    }

    fn wait_ready(&self, index: usize) {
        let start = Instant::now();
        while !self.0.join(format!("ready{index}")).exists() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn workspaces(dir: &Path) -> Workspaces<FsRegistry, FsDirectories> {
    Workspaces::new(
        FsRegistry::new(dir.join("root")),
        FsDirectories,
        dir.join("home"),
    )
}

#[test]
fn competitor() {
    let Some(dir) = std::env::var_os("PW_TEST_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let store = workspaces(&dir);
    let var = |name| std::env::var(name).unwrap();
    let index = var("PW_INDEX");
    let name = var("PW_NAME");
    let target = dir.join(var("PW_TO"));
    fs::write(dir.join(format!("ready{index}")), []).unwrap();
    let result = match var("PW_ACTION").as_str() {
        "create" => store.create(&name, &target, false).map(|_| ()),
        "move" => store.move_to(&name, &target, false).map(|_| ()),
        "hold" => store
            .hold(
                &Name::parse(&name).unwrap(),
                &Product::parse("bench").unwrap(),
            )
            .map(drop),
        "open" => store
            .open(&target, &Product::parse("bench").unwrap())
            .map(drop),
        _ => panic!("unknown action"),
    };
    let result = match result {
        Ok(()) => "won",
        Err(
            Error::NameTaken(_)
            | Error::DirectoryTaken { .. }
            | Error::NoSuchWorkspace(_)
            | Error::NoWorkspace,
        ) => "refused",
        Err(e) => panic!("{e}"),
    };
    fs::write(dir.join(format!("answer{index}")), result).unwrap();
}

#[test]
fn only_one_registration_wins_each_contested_name_or_directory() {
    for (left, right) in [
        (("create", "one", "target"), ("create", "two", "target")),
        (("create", "one", "target"), ("create", "One", "other")),
        (("create", "one", "target"), ("move", "b", "target")),
        (("move", "a", "target"), ("move", "b", "target")),
        (("move", "a", "target"), ("move", "a", "other")),
    ] {
        let dir = TestDir::new();
        let registry = FsRegistry::new(dir.0.join("root"));
        let actions = [left, right];
        for (action, name, _) in actions {
            if action == "move" && !registry.root().join(name).exists() {
                workspaces(&dir.0)
                    .create(name, &dir.0.join(name), false)
                    .unwrap();
            }
        }
        let guard = registry.begin_change().unwrap();
        let mut children = Vec::new();
        for (i, (action, name, target)) in actions.into_iter().enumerate() {
            children.push(dir.child(i, action, name, target));
            dir.wait_ready(i);
        }
        drop(guard);
        let mut wins = 0;
        let same_record = left.1 == right.1;
        for (i, child) in children.iter_mut().enumerate() {
            assert!(child.wait().unwrap().success());
            let (action, name, target) = actions[i];
            let reopened = workspaces(&dir.0);
            if fs::read_to_string(dir.0.join(format!("answer{i}"))).unwrap() == "won" {
                wins += 1;
                if !same_record {
                    assert_eq!(
                        reopened.locate(&dir.0.join(target)).unwrap().name.as_str(),
                        name
                    );
                }
            } else if action == "move" {
                assert_eq!(
                    reopened.locate(&dir.0.join(name)).unwrap().name.as_str(),
                    name
                );
            }
        }
        if same_record {
            assert_eq!(wins, 2);
            let current = workspaces(&dir.0).show("a").unwrap().workspace.dir;
            assert!([dir.0.join("target"), dir.0.join("other")].contains(&current));
        } else {
            assert_eq!(wins, 1);
        }
    }
}

#[test]
fn a_waiting_product_cannot_acquire_a_removed_registration() {
    for (action, rename) in [("hold", true), ("hold", false), ("open", false)] {
        let dir = TestDir::new();
        workspaces(&dir.0)
            .create("app", &dir.0.join("target"), false)
            .unwrap();
        let registry = FsRegistry::new(dir.0.join("root"));
        let guard = registry.begin_change().unwrap();
        let name = Name::parse("app").unwrap();
        assert_eq!(registry.find_holder(&name).unwrap(), None);
        let mut child = dir.child(0, action, "app", "target");
        dir.wait_ready(0);
        if rename {
            registry
                .rename(&name, &Name::parse("new").unwrap())
                .unwrap();
        } else {
            registry.remove(&name).unwrap();
        }
        drop(guard);
        assert!(child.wait().unwrap().success());
        assert_eq!(
            fs::read_to_string(dir.0.join("answer0")).unwrap(),
            "refused"
        );
        assert!(!registry.root().join("app").exists());
    }
}

#[test]
fn reopened_registry_matches_a_generated_lifecycle() {
    for seed in 1..=8u32 {
        let dir = TestDir::new();
        let mut random = seed;
        let mut name = "app";
        let mut path = dir.0.join("a");
        let mut exists = false;
        let mut held = None;
        let mut payload = String::new();
        let product = Product::parse("bench").unwrap();
        for step in 0..64 {
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            let app = workspaces(&dir.0);
            let key = Name::parse(name).unwrap();
            match random >> 29 {
                0 | 1 if !exists => {
                    app.create(name, &path, false).unwrap();
                    exists = true;
                    payload = format!("{seed}-{step}");
                    fs::write(
                        app.data_dir(&key, &product).unwrap().join("value"),
                        &payload,
                    )
                    .unwrap();
                }
                2 if exists => held = Some(app.hold(&key, &product).unwrap()),
                3 => held = None,
                4 if exists => {
                    let new = if name == "app" { "other" } else { "app" };
                    let result = app.rename(name, new);
                    if held.is_some() {
                        assert!(matches!(result, Err(Error::InUse { .. })));
                    } else {
                        result.unwrap();
                        name = new;
                    }
                }
                5 if exists => {
                    path = dir.0.join(if path.ends_with("a") { "b" } else { "a" });
                    app.move_to(name, &path, false).unwrap();
                }
                6 if exists => {
                    let result = app.delete(name);
                    if held.is_some() {
                        assert!(matches!(result, Err(Error::InUse { .. })));
                    } else {
                        result.unwrap();
                        exists = false;
                        assert!(app.delete(name).is_err());
                    }
                }
                _ if exists => {
                    for edit in [
                        poet_workspace::Change::Move(&dir.0.join("target"), false),
                        poet_workspace::Change::Rename("third"),
                        poet_workspace::Change::Delete,
                    ] {
                        assert!(app
                            .apply(name, edit, |_| Err(Error::NotConfirmed(key.clone())))
                            .is_err());
                    }
                }
                _ => assert!(app.locate(&path).is_err()),
            }
            let reopened = workspaces(&dir.0);
            assert_eq!(reopened.list().unwrap().len(), usize::from(exists));
            if exists {
                let details = reopened.show(name).unwrap();
                assert_eq!(reopened.locate(&path).unwrap(), details.workspace);
                assert_eq!(details.workspace.dir, path);
                assert_eq!(
                    fs::read_to_string(details.folder.join("bench/value")).unwrap(),
                    payload
                );
            }
        }
    }
}

#[test]
fn interrupted_removal_is_recovered_by_exact_path_even_after_name_reuse() {
    let dir = TestDir::new();
    let app = workspaces(&dir.0);
    let path = dir.0.join("a");
    fs::write(path.join("source"), "keep").unwrap();
    let folder = app.create("app", &path, false).unwrap().folder;
    let leftover = dir.0.join("root/.deleting-app-99-0");
    fs::rename(&folder, &leftover).unwrap();
    assert!(app.show("app").is_err());
    app.create("app", &path, false).unwrap();
    fs::write(folder.join("replacement"), "fresh").unwrap();
    let quarantine = dir.0.join("quarantine");
    fs::rename(&leftover, &quarantine).unwrap();
    fs::remove_dir_all(quarantine).unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("replacement")).unwrap(),
        "fresh"
    );
    assert_eq!(fs::read_to_string(path.join("source")).unwrap(), "keep");
    assert!(workspaces(&dir.0).show("app").is_ok());
}

#[test]
fn interrupted_move_cannot_own_another_writers_staging_file() {
    let dir = TestDir::new();
    let app = workspaces(&dir.0)
        .create("app", &dir.0.join("a"), false)
        .unwrap();
    let record = app.folder.join("meta").join(RECORD_FILE);
    let stale = record.with_extension("pending");
    fs::write(&stale, "partial").unwrap();
    workspaces(&dir.0)
        .move_to("app", &dir.0.join("b"), false)
        .unwrap();
    assert_eq!(fs::read_to_string(stale).unwrap(), "partial");
    assert_eq!(
        workspaces(&dir.0).show("app").unwrap().workspace.dir,
        dir.0.join("b")
    );
}

#[cfg(unix)]
#[test]
fn unsupported_paths_are_refused_before_publication() {
    use std::os::unix::ffi::OsStrExt;
    let dir = TestDir::new();
    let bad = dir.0.join(std::ffi::OsStr::from_bytes(b"bad\xff"));
    // Some volumes reject this name themselves. Test the adapter before any OS lookup too.
    let registry = FsRegistry::new(dir.0.join("root"));
    let workspace = poet_workspace::Workspace {
        name: Name::parse("app").unwrap(),
        dir: bad.clone(),
    };
    assert!(registry.create(&workspace).is_err());
    let _ = fs::create_dir(&bad);
    let room = workspaces(&dir.0);
    assert!(room.create("app", &bad, false).is_err());
    assert!(!dir.0.join("root").exists());
    let original = room.create("app", &dir.0.join("a"), false).unwrap();
    assert!(room.move_to("app", &bad, false).is_err());
    assert_eq!(room.show("app").unwrap(), original);
}
