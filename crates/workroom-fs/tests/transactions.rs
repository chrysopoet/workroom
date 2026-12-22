//! Separate processes contending at the registry lock, with independent file handles.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use workroom::{Error, Name, Product, Registry, Workroom};
use workroom_fs::{FsDirectories, FsRegistry, RECORD_FILE};

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "workroom-transactions-{}-{}",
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
            .env("WR_TEST_DIR", &self.0)
            .env("WR_ACTION", action)
            .env("WR_NAME", name)
            .env("WR_TO", to)
            .env("WR_INDEX", index.to_string())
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

fn room(dir: &Path) -> Workroom<FsRegistry, FsDirectories> {
    Workroom::new(
        FsRegistry::new(dir.join("root")),
        FsDirectories,
        dir.join("home"),
    )
}

#[test]
fn competitor() {
    let Some(dir) = std::env::var_os("WR_TEST_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let room = room(&dir);
    let var = |name| std::env::var(name).unwrap();
    let index = var("WR_INDEX");
    let name = var("WR_NAME");
    let target = dir.join(var("WR_TO"));
    fs::write(dir.join(format!("ready{index}")), []).unwrap();
    let result = match var("WR_ACTION").as_str() {
        "create" => room.create(&name, &target, false).map(|_| ()),
        "move" => room.move_to(&name, &target, false).map(|_| ()),
        "hold" => room
            .hold(
                &Name::parse(&name).unwrap(),
                &Product::parse("bench").unwrap(),
            )
            .map(drop),
        "open" => room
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
                room(&dir.0).create(name, &dir.0.join(name), false).unwrap();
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
            let reopened = room(&dir.0);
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
            let current = room(&dir.0).show("a").unwrap().workspace.dir;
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
        room(&dir.0)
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
fn interrupted_move_cannot_own_another_writers_staging_file() {
    let dir = TestDir::new();
    let app = room(&dir.0).create("app", &dir.0.join("a"), false).unwrap();
    let record = app.folder.join("workroom").join(RECORD_FILE);
    let stale = record.with_extension("pending");
    fs::write(&stale, "partial").unwrap();
    room(&dir.0)
        .move_to("app", &dir.0.join("b"), false)
        .unwrap();
    assert_eq!(fs::read_to_string(stale).unwrap(), "partial");
    assert_eq!(
        room(&dir.0).show("app").unwrap().workspace.dir,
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
    let workspace = workroom::Workspace {
        name: Name::parse("app").unwrap(),
        dir: bad.clone(),
    };
    assert!(registry.create(&workspace).is_err());
    let _ = fs::create_dir(&bad);
    let room = room(&dir.0);
    assert!(room.create("app", &bad, false).is_err());
    assert!(!dir.0.join("root").exists());
    let original = room.create("app", &dir.0.join("a"), false).unwrap();
    assert!(room.move_to("app", &bad, false).is_err());
    assert_eq!(room.show("app").unwrap(), original);
}
