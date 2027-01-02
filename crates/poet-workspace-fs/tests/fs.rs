//! The file-system adapter: the registry contract, and what only a real file system shows: links,
//! the modes of the folders, temporary folders, a lock whose holder dies, and the user's files.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use poet_workspace::{Error, Name, Product, Registry, Workspaces};
use poet_workspace_fs::{FsDirectories, FsRegistry, IN_USE_FILE, RECORD_FILE};
use poet_workspace_testkit::registry_contract;

/// A fresh, empty directory for one test, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Scratch {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "poet-workspace-fs-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(fs::canonicalize(&dir).unwrap())
    }

    fn dir(&self, path: &str) -> PathBuf {
        let dir = self.0.join(path);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn workspaces(&self) -> Workspaces<FsRegistry, FsDirectories> {
        Workspaces::new(self.registry(), FsDirectories, self.0.join("home"))
    }

    fn registry(&self) -> FsRegistry {
        FsRegistry::new(self.0.join("root"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn name(text: &str) -> Name {
    Name::parse(text).unwrap()
}

#[test]
fn compounder_workspace_evidence() {
    let scratch = Scratch::new("compounder");
    let registry = scratch.registry();
    let relative = Path::new("src/input");
    for label in ["first", "second"] {
        let root = scratch.dir(label);
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join(relative), label).unwrap();
        scratch.workspaces().create(label, &root, false).unwrap();
    }
    let first = name("first");
    let second = name("second");
    let a = registry.evidence(&first, relative).unwrap();
    let b = registry.evidence(&second, relative).unwrap();
    assert_eq!(registry.read_evidence(&first, &a).unwrap(), b"first");
    assert_eq!(registry.read_evidence(&second, &b).unwrap(), b"second");
    assert!(registry.read_evidence(&second, &a).is_err());
    assert!(registry.read_evidence(&first, &b).is_err());
    #[cfg(unix)]
    {
        let link = scratch.0.join("first/link");
        std::os::unix::fs::symlink(scratch.0.join("second/src/input"), link).unwrap();
        assert!(registry.evidence(&first, Path::new("link")).is_err());
    }
    assert!(registry
        .evidence(&first, Path::new("../second/src/input"))
        .is_err());
    assert!(registry
        .evidence(&first, &scratch.0.join("second/src/input"))
        .is_err());
    scratch
        .workspaces()
        .create("inner", &scratch.dir("first/src"), true)
        .unwrap();
    assert!(registry.read_evidence(&first, &a).is_err());
}

#[test]
fn session_survives_rename_but_never_replacement() {
    let scratch = Scratch::new("session");
    let room = scratch.workspaces();
    let root = scratch.dir("project");
    fs::write(root.join("input"), "original").unwrap();
    room.create("old", &root, false).unwrap();
    let registry = scratch.registry();
    let lease = registry.evidence(&name("old"), Path::new("input")).unwrap();
    room.rename("old", "new").unwrap();
    let new = name("new");
    assert!(registry.read_evidence(&name("old"), &lease).is_err());
    let first = registry.open_evidence(&new, &lease).unwrap();
    std::thread::scope(|scope| {
        let reader = scope.spawn(|| scratch.registry().open_evidence(&new, &lease).unwrap());
        let mut second = reader.join().unwrap();
        assert!(room.rename("new", "other").is_err());
        drop(first);
        assert!(room.delete("new").is_err());
        assert_eq!(std::io::read_to_string(&mut second).unwrap(), "original");
    });
    room.delete("new").unwrap();
    room.create("new", &root, false).unwrap();
    assert!(registry.read_evidence(&new, &lease).is_err());
    assert!(registry.evidence(&new, Path::new("input")).is_ok());
}

#[test]
fn local_bundle_requires_the_original_layers_assets_and_workspace() {
    let scratch = Scratch::new("local");
    let room = scratch.workspaces();
    let registry = scratch.registry();
    let owner = name("owner");
    let input = Path::new("input");
    let setup = |scratch: &Scratch| {
        let root = scratch.dir("project");
        fs::write(root.join(input), b"private").unwrap();
        scratch.workspaces().create("owner", &root, false).unwrap();
        [scratch.registry().evidence(&owner, input).unwrap()]
    };
    let layers = setup(&scratch);
    let assets: &[&[u8]] = &[b"immutable"];
    let manifest = registry.local_manifest(&owner, &layers, assets).unwrap();
    let replay = |assets: &[&[u8]]| registry.replay_local(&owner, &manifest, &layers, assets);
    assert_eq!(replay(assets).unwrap(), [b"private"]);
    assert!(replay(&[]).is_err());
    assert!(replay(&[b"changed"]).is_err());
    assert!(registry
        .replay_local(&owner, &manifest, &[], assets)
        .is_err());
    let foreign = Scratch::new("foreign");
    assert!(foreign
        .registry()
        .replay_local(&owner, &manifest, &setup(&foreign), assets)
        .is_err());
    let path = scratch.0.join("project/input");
    fs::write(&path, "changed").unwrap();
    assert!(replay(assets).is_err());
    fs::remove_file(&path).unwrap();
    assert!(replay(assets).is_err());
    let moved = scratch.dir("moved");
    fs::write(moved.join(input), "private").unwrap();
    room.move_to("owner", &moved, false).unwrap();
    assert!(replay(assets).is_err());
    let fresh = registry.evidence(&owner, input).unwrap();
    assert!(registry
        .replay_local(&owner, &manifest, &[fresh], assets)
        .is_err());
}

// The only supported portable operation joins two synthetic inputs. The wire
// format has no string, extension or payload slots. Recompute it in full.
fn portable_manifest(
    registry: &FsRegistry,
    workspace: &Name,
    grant: &poet_workspace_fs::Evidence,
    asset: Option<&[u8]>,
) -> std::io::Result<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let asset = asset.ok_or(std::io::ErrorKind::NotFound)?;
    let layer = registry.read_evidence(workspace, grant)?;
    let mut record = b"join/v1".to_vec();
    record.extend(Sha256::digest(&layer));
    record.extend(Sha256::digest(asset));
    record.extend(
        Sha256::new()
            .chain_update(layer)
            .chain_update(asset)
            .finalize(),
    );
    Ok(record)
}

#[test]
fn portable_replay_uses_only_fresh_destination_access() {
    let source = Scratch::new("source");
    let target = Scratch::new("target");
    let prepare = |scratch: &Scratch, label: &str| {
        let root = scratch.dir(label);
        fs::write(root.join("layer"), "synthetic").unwrap();
        fs::write(root.join("credentials"), "never export").unwrap();
        scratch.workspaces().create(label, &root, false).unwrap();
        scratch
            .registry()
            .evidence(&name(label), Path::new("layer"))
            .unwrap()
    };
    let original = prepare(&source, "origin");
    let asset = Some(b"fixture".as_slice());
    let wire = portable_manifest(&source.registry(), &name("origin"), &original, asset).unwrap();
    assert_eq!(wire.len(), 7 + 3 * 32);
    let fresh = prepare(&target, "destination");
    let reopen = |record: &[u8], grant: &poet_workspace_fs::Evidence, bytes: Option<&[u8]>| {
        portable_manifest(&target.registry(), &name("destination"), grant, bytes)
            .is_ok_and(|computed| computed == record)
    };
    assert!(!reopen(&wire, &original, asset));
    drop(source);
    assert!(reopen(&wire, &fresh, asset));
    assert!(!reopen(&wire, &fresh, None));
    assert!(!reopen(&wire, &fresh, Some(b"other")));
    for offset in [6, 7, 39, 71] {
        let mut corrupt = wire.clone();
        corrupt[offset] ^= 1;
        assert!(!reopen(&corrupt, &fresh, asset));
    }
    let mut extra = wire.clone();
    extra.extend(b"never export");
    assert!(!reopen(&extra, &fresh, asset));
    let path = target.0.join("destination");
    fs::rename(&path, target.0.join("original")).unwrap();
    fs::create_dir(&path).unwrap();
    fs::write(path.join("layer"), "synthetic").unwrap();
    assert!(!reopen(&wire, &fresh, asset));
    let renewed = target
        .registry()
        .evidence(&name("destination"), Path::new("layer"))
        .unwrap();
    assert!(reopen(&wire, &renewed, asset));
    let moved = target.dir("moved");
    fs::write(moved.join("layer"), "synthetic").unwrap();
    target
        .workspaces()
        .move_to("destination", &moved, false)
        .unwrap();
    assert!(!reopen(&wire, &renewed, asset));
}

fn product(text: &str) -> Product {
    Product::parse(text).unwrap()
}

/// The names in the registry's root that start with '.': folders left behind.
fn hidden(root: &Path) -> Vec<String> {
    fs::read_dir(root)
        .map(|listing| {
            listing
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with('.') && n != ".registry.lock")
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_file_system_registry_keeps_the_contract() {
    let mut scratches = Vec::new();
    registry_contract(|| {
        let scratch = Scratch::new("contract");
        let made = (scratch.registry(), scratch.dir("a"), scratch.dir("b"));
        scratches.push(scratch);
        made
    });
}

#[test]
fn a_workspace_is_one_folder_with_its_record() {
    let scratch = Scratch::new("layout");
    let project = scratch.dir("project");
    let created = scratch
        .workspaces()
        .create("anvil", &project, false)
        .unwrap();
    assert_eq!(created.folder, scratch.0.join("root/anvil"));
    assert_eq!(
        fs::read_to_string(created.folder.join("meta").join(RECORD_FILE)).unwrap(),
        project.to_string_lossy()
    );
    assert_eq!(
        poet_workspace_fs::data_root(Path::new("/h")),
        Path::new("/h/.chrysopoet/workspaces")
    );
}

#[test]
fn looking_creates_nothing() {
    let scratch = Scratch::new("look");
    let room = scratch.workspaces();
    assert_eq!(
        room.locate(&scratch.dir("project")),
        Err(Error::NoWorkspace)
    );
    assert_eq!(room.list().unwrap(), vec![]);
    assert!(!scratch.0.join("root").exists());
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_is_the_same_workspace_as_the_folder() {
    let scratch = Scratch::new("link");
    let project = scratch.dir("project");
    scratch.dir("project/src");
    let link = scratch.0.join("link");
    std::os::unix::fs::symlink(&project, &link).unwrap();
    let room = scratch.workspaces();
    let created = room.create("app", &link, false).unwrap();
    assert_eq!(created.workspace.dir, project);
    assert_eq!(
        room.locate(&link.join("src")).map(|w| w.name),
        Ok(name("app"))
    );
}

#[test]
fn the_home_directory_is_never_proposed_and_a_git_file_marks_a_root() {
    let scratch = Scratch::new("main-dir");
    let home = scratch.dir("home");
    fs::create_dir_all(home.join(".git")).unwrap();
    let notes = scratch.dir("home/notes");
    let room = scratch.workspaces();
    assert_eq!(room.find_main_dir(&notes), Ok(notes));
    let inner = scratch.dir("home/outer/inner/src");
    fs::create_dir_all(home.join("outer/.git")).unwrap();
    fs::write(home.join("outer/inner/.git"), "gitdir: /elsewhere").unwrap();
    assert_eq!(room.find_main_dir(&inner), Ok(home.join("outer/inner")));
}

#[test]
fn nothing_in_the_folder_of_the_products_data_is_a_main_directory() {
    let scratch = Scratch::new("products-root");
    let home = scratch.dir("home");
    let own = scratch.dir("home/.chrysopoet/ledgerbook");
    let room = Workspaces::new(FsRegistry::for_home(&home), FsDirectories, home.clone());
    assert_eq!(
        room.create("x", &own, true),
        Err(Error::RefusedDirectory(own.clone()))
    );
    let project = scratch.dir("home/projects/x");
    assert!(room.create("x", &project, false).is_ok());
}

#[test]
fn a_file_is_not_a_directory() {
    let scratch = Scratch::new("file");
    let file = scratch.0.join("a-file");
    fs::write(&file, "x").unwrap();
    assert_eq!(
        scratch.workspaces().create("app", &file, false),
        Err(Error::NoSuchDirectory(file))
    );
}

#[cfg(unix)]
#[test]
fn the_folders_are_for_their_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("modes");
    let room = scratch.workspaces();
    room.create("app", &scratch.dir("project"), false).unwrap();
    let data = room.data_dir(&name("app"), &product("bench")).unwrap();
    for dir in [
        scratch.0.join("root"),
        scratch.0.join("root/app"),
        scratch.0.join("root/app/meta"),
        data,
    ] {
        let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "{}", dir.display());
    }
}

#[test]
fn damaged_records_are_isolated_but_changes_need_complete_ownership() {
    let scratch = Scratch::new("mixed");
    let room = scratch.workspaces();
    let healthy = room.create("ok", &scratch.dir("project"), false).unwrap();
    scratch.dir("root/missing");
    fs::write(scratch.dir("root/bad/meta").join(RECORD_FILE), [255]).unwrap();
    fs::write(
        scratch.dir("root/relative/meta").join(RECORD_FILE),
        "relative",
    )
    .unwrap();
    scratch.dir("root/unreadable/meta/workspace");
    let (entries, issues) = room.inspect().unwrap();
    assert_eq!(entries, vec![healthy.clone()]);
    assert_eq!(issues.len(), 4);
    assert_eq!(room.show("ok").unwrap(), healthy);
    assert!(matches!(room.show("bad"), Err(Error::Unusable { .. })));
    assert!(room.move_to("ok", &scratch.dir("next"), false).is_err());
    assert!(room.delete("ok").is_err());
    assert_eq!(room.show("ok").unwrap(), healthy);
}

#[cfg(unix)]
#[test]
fn non_unicode_paths_are_refused_and_lookup_failures_are_distinct() {
    use poet_workspace::{Directories, DirectoryState};
    use std::os::unix::ffi::OsStrExt;
    let scratch = Scratch::new("paths");
    let room = scratch.workspaces();
    let bad = scratch.0.join(std::ffi::OsStr::from_bytes(&[255]));
    // Some file systems reject the component before Workspaces can resolve it.
    if fs::create_dir(&bad).is_ok() {
        assert!(matches!(
            FsDirectories.resolve(&bad),
            Err(Error::Unusable { .. })
        ));
    }
    assert!(room.create("bad", &bad, false).is_err());
    let original = room.create("ok", &scratch.dir("a b"), false).unwrap();
    assert!(room.move_to("ok", &bad, false).is_err());
    assert_eq!(room.show("ok").unwrap(), original);
    let loop_path = scratch.0.join("loop");
    std::os::unix::fs::symlink(&loop_path, &loop_path).unwrap();
    assert_eq!(FsDirectories.state(&loop_path), DirectoryState::Unknown);
    assert_eq!(
        FsDirectories.state(&scratch.0.join("absent")),
        DirectoryState::Missing
    );
    use std::os::unix::fs::PermissionsExt;
    let parent = scratch.dir("private");
    let child = scratch.dir("private/child");
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o0)).unwrap();
    let state = FsDirectories.state(&child);
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
    if state != DirectoryState::Present {
        assert_eq!(state, DirectoryState::Inaccessible);
    }
}

#[test]
fn a_folder_without_a_record_still_holds_its_name() {
    let scratch = Scratch::new("leftover");
    scratch.dir("root/app");
    let room = scratch.workspaces();
    assert_eq!(
        room.create("app", &scratch.dir("project"), false),
        Err(Error::NameTaken("app".into()))
    );
    assert_eq!(room.list().unwrap(), vec![]);
}

#[test]
fn a_hidden_folder_is_never_a_workspace() {
    let scratch = Scratch::new("hidden");
    let leftover = scratch.dir("root/.deleting-app-1/meta");
    fs::write(leftover.join(RECORD_FILE), "/w/app").unwrap();
    assert_eq!(scratch.workspaces().list().unwrap(), vec![]);
}

#[test]
fn create_and_delete_leave_no_temporary_folders() {
    let scratch = Scratch::new("temporaries");
    let room = scratch.workspaces();
    let project = scratch.dir("project");
    room.create("app", &project, false).unwrap();
    let _ = room.create("app", &scratch.dir("other"), false);
    room.move_to("app", &scratch.dir("moved"), false).unwrap();
    room.delete("app").unwrap();
    let root = scratch.0.join("root");
    assert!(hidden(&root).is_empty(), "{:?}", hidden(&root));
}

#[test]
fn a_root_that_cannot_be_read_is_unusable() {
    let scratch = Scratch::new("unusable");
    fs::write(scratch.0.join("root"), "a file, not a folder").unwrap();
    assert!(matches!(
        scratch
            .workspaces()
            .create("app", &scratch.dir("project"), false),
        Err(Error::Unusable { .. })
    ));
}

#[test]
fn rename_moves_the_data_of_every_product() {
    let scratch = Scratch::new("rename");
    let room = scratch.workspaces();
    room.create("old", &scratch.dir("project"), false).unwrap();
    let data = room.data_dir(&name("old"), &product("bench")).unwrap();
    fs::write(data.join("results"), "data").unwrap();
    room.rename("old", "new").unwrap();
    assert!(!scratch.0.join("root/old").exists());
    assert_eq!(
        fs::read_to_string(scratch.0.join("root/new/bench/results")).unwrap(),
        "data"
    );
}

#[test]
fn delete_never_touches_the_users_files() {
    let scratch = Scratch::new("delete");
    let project = scratch.dir("project");
    fs::write(project.join("keep.txt"), "mine").unwrap();
    let room = scratch.workspaces();
    room.create("app", &project, false).unwrap();
    room.create("other", &scratch.dir("other"), false).unwrap();
    let data = room.data_dir(&name("app"), &product("bench")).unwrap();
    fs::write(data.join("results"), "data").unwrap();
    room.delete("APP").unwrap();
    assert!(!scratch.0.join("root/app").exists());
    assert!(scratch.0.join("root/other").is_dir());
    assert_eq!(
        fs::read_to_string(project.join("keep.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn a_product_folder_without_a_lock_file_does_not_hold() {
    let scratch = Scratch::new("no-lock");
    let room = scratch.workspaces();
    room.create("app", &scratch.dir("project"), false).unwrap();
    room.data_dir(&name("app"), &product("bench")).unwrap();
    let registry = scratch.registry();
    assert_eq!(registry.find_holder(&name("app")), Ok(None));
    let hold = room.hold(&name("app"), &product("bench")).unwrap();
    assert!(scratch.0.join("root/app/bench").join(IN_USE_FILE).is_file());
    drop(hold);
    room.delete("app").unwrap();
}

/// The environment variable that turns the next test into the child of the one after it.
const CHILD_ROOT: &str = "POET_WORKSPACE_FS_TEST_HOLD_ROOT";

/// Not a test of its own: a child process for the test below. Without the variable it does nothing.
#[test]
fn child_that_holds_a_workspace() {
    let Some(root) = std::env::var_os(CHILD_ROOT) else {
        return;
    };
    let root = PathBuf::from(root);
    let registry = FsRegistry::new(root.clone());
    let _hold = registry.hold(&name("app"), &product("bench")).unwrap();
    fs::write(root.with_file_name("ready"), "").unwrap();
    // Killed by the parent. The limit only keeps a lost child from living on.
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn a_lock_whose_holder_dies_no_longer_refuses() {
    let scratch = Scratch::new("dies");
    let room = scratch.workspaces();
    room.create("app", &scratch.dir("project"), false).unwrap();
    let root = scratch.0.join("root");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_that_holds_a_workspace", "--nocapture"])
        .env(CHILD_ROOT, &root)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !root.with_file_name("ready").exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the child never held the workspace"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        room.delete("app").map(|_| ()),
        Err(Error::InUse {
            workspace: name("app"),
            product: "bench".into()
        })
    );
    child.kill().unwrap();
    child.wait().unwrap();
    room.delete("app").unwrap();
}

#[test]
fn for_products_root_and_workspaces_with_isolate_custom_roots() {
    let scratch = Scratch::new("custom-root");
    let home = scratch.dir("home");
    let custom_products = scratch.dir("home/.custom-suite");
    let inside_custom = scratch.dir("home/.custom-suite/tool-data");
    let project = scratch.dir("home/projects/demo");

    let place = poet_workspace_fs::Place {
        home: home.clone(),
        real_home: home,
        working_dir: project.clone(),
    };
    let registry = FsRegistry::for_products_root(custom_products.clone());
    assert_eq!(registry.root(), custom_products.join("workspaces"));

    let workspaces = poet_workspace_fs::workspaces_with(&place, registry);
    assert_eq!(
        workspaces.create("bad", &inside_custom, true),
        Err(Error::RefusedDirectory(inside_custom))
    );
    let created = workspaces.create("demo", &project, false).unwrap();
    assert_eq!(created.folder, custom_products.join("workspaces/demo"));
    assert!(created.folder.join("meta").join(RECORD_FILE).is_file());
}
