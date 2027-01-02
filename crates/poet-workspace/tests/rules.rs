//! Every rule of [`Workspaces`], with an in-memory registry and fake directories. The behaviour
//! criteria of ADR bnsa that do not need a real file system are here; the others are in the tests
//! of `poet-workspace-fs`.

use std::path::{Path, PathBuf};

use poet_workspace::{Error, Name, Product, Registry, Workspaces};
use poet_workspace_testkit::{FakeDirectories, MemoryRegistry};

type Store = Workspaces<MemoryRegistry, FakeDirectories>;

const HOME: &str = "/home/me";

fn workspaces(dirs: FakeDirectories) -> (Store, MemoryRegistry) {
    let registry = MemoryRegistry::new();
    let workspaces = Workspaces::new(registry.clone(), dirs.with_dir(HOME), PathBuf::from(HOME));
    (workspaces, registry)
}

fn dirs(paths: &[&str]) -> FakeDirectories {
    paths
        .iter()
        .fold(FakeDirectories::new(), |dirs, path| dirs.with_dir(path))
}

fn name(text: &str) -> Name {
    Name::parse(text).unwrap()
}

fn product(text: &str) -> Product {
    Product::parse(text).unwrap()
}

fn names(workspaces: &Store) -> Vec<String> {
    workspaces
        .list()
        .unwrap()
        .into_iter()
        .map(|d| d.workspace.name.to_string())
        .collect()
}

// Proposing a main directory and a name.

#[test]
fn the_main_directory_is_the_nearest_repository_root() {
    let dirs = FakeDirectories::new()
        .with_repository("/w/outer")
        .with_repository("/w/outer/inner")
        .with_dir("/w/outer/inner/src/deep");
    let (room, _) = workspaces(dirs);
    assert_eq!(
        room.find_main_dir(Path::new("/w/outer/inner/src/deep")),
        Ok(PathBuf::from("/w/outer/inner"))
    );
}

#[test]
fn without_a_repository_the_main_directory_is_where_it_starts() {
    let (room, _) = workspaces(dirs(&["/w/notes/ideas"]));
    assert_eq!(
        room.find_main_dir(Path::new("/w/notes/ideas")),
        Ok(PathBuf::from("/w/notes/ideas"))
    );
}

#[test]
fn the_home_directory_is_never_proposed() {
    let dirs = FakeDirectories::new()
        .with_repository(HOME)
        .with_dir(format!("{HOME}/notes"));
    let (room, _) = workspaces(dirs);
    let notes = PathBuf::from(format!("{HOME}/notes"));
    assert_eq!(room.find_main_dir(&notes), Ok(notes));
}

#[test]
fn the_root_the_home_and_the_data_folder_are_never_a_main_directory() {
    let data = format!("{}/ledgerbook", poet_workspace_testkit::MEMORY_ROOT);
    let (room, registry) = workspaces(dirs(&["/", poet_workspace_testkit::MEMORY_ROOT, &data]));
    for dir in [
        "/",
        HOME,
        poet_workspace_testkit::MEMORY_ROOT,
        data.as_str(),
    ] {
        assert_eq!(
            room.create("refused", Path::new(dir), true),
            Err(Error::RefusedDirectory(PathBuf::from(dir))),
            "{dir}"
        );
    }
    assert!(registry.list().unwrap().is_empty());
}

#[test]
fn a_workspace_is_not_moved_to_a_refused_directory() {
    let (room, _) = workspaces(dirs(&["/w/app"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    assert_eq!(
        room.move_to("app", Path::new(HOME), false),
        Err(Error::RefusedDirectory(PathBuf::from(HOME)))
    );
    assert_eq!(
        room.show("app").unwrap().workspace.dir,
        PathBuf::from("/w/app")
    );
}

#[test]
fn a_folder_in_the_home_directory_is_a_main_directory() {
    let notes = format!("{HOME}/notes");
    let (room, _) = workspaces(dirs(&[&notes]));
    assert!(room.create("notes", Path::new(&notes), false).is_ok());
}

#[test]
fn a_suggestion_is_the_directory_name_made_safe() {
    let (room, _) = workspaces(dirs(&["/w/My App", "/w/%%%", "/"]));
    assert_eq!(room.suggest(Path::new("/w/My App")), Ok(name("My-App")));
    assert_eq!(room.suggest(Path::new("/w/%%%")), Ok(name("workspace")));
    assert_eq!(room.suggest(Path::new("/")), Ok(name("workspace")));
}

#[test]
fn a_name_suggested_from_a_text_needs_no_folder_and_is_made_safe_and_free() {
    let (room, registry) = workspaces(dirs(&["/a/app"]));
    room.create("app", Path::new("/a/app"), false).unwrap();
    registry.claim("app-workspace");
    assert_eq!(room.suggest_name("My App"), Ok(name("My-App")));
    assert_eq!(room.suggest_name("app"), Ok(name("app-2")));
    assert_eq!(
        room.suggest_name("app-workspace"),
        Ok(name("app-workspace-2"))
    );
    assert_eq!(room.suggest_name("%%%"), Ok(name("workspace")));
}

#[test]
fn a_taken_name_gets_a_free_one_from_suggest() {
    let (room, registry) = workspaces(dirs(&["/a/app", "/b/app", "/c/App"]));
    room.create("app", Path::new("/a/app"), false).unwrap();
    registry.claim("app-2");
    assert_eq!(room.suggest(Path::new("/c/App")), Ok(name("App-3")));
}

// Creating.

#[test]
fn a_new_folder_gets_a_workspace_that_is_then_reused() {
    let (room, _) = workspaces(dirs(&["/w/anvil/src"]));
    let created = room.create("anvil", Path::new("/w/anvil"), false).unwrap();
    assert_eq!(created.workspace.dir, PathBuf::from("/w/anvil"));
    assert!(created.dir_exists);
    assert_eq!(created.folder, PathBuf::from("/memory/anvil"));
    for start in ["/w/anvil", "/w/anvil/src"] {
        assert_eq!(
            room.locate(Path::new(start)).map(|w| w.name),
            Ok(name("anvil")),
            "{start}"
        );
    }
}

#[test]
fn a_name_is_taken_whatever_its_letter_case() {
    let (room, _) = workspaces(dirs(&["/a/app", "/b/app"]));
    room.create("app", Path::new("/a/app"), false).unwrap();
    for taken in ["app", "App", "APP"] {
        assert_eq!(
            room.create(taken, Path::new("/b/app"), false),
            Err(Error::NameTaken(taken.into()))
        );
    }
    assert_eq!(names(&room), ["app"]);
}

#[test]
fn a_claimed_name_is_taken() {
    let (room, registry) = workspaces(dirs(&["/a/app"]));
    registry.claim("app");
    assert_eq!(
        room.create("app", Path::new("/a/app"), false),
        Err(Error::NameTaken("app".into()))
    );
}

#[test]
fn an_invalid_name_creates_nothing() {
    let (room, _) = workspaces(dirs(&["/a/app"]));
    for bad in ["..", "a/b", ""] {
        assert_eq!(
            room.create(bad, Path::new("/a/app"), false),
            Err(Error::InvalidName(bad.into()))
        );
    }
    assert!(names(&room).is_empty());
}

#[test]
fn a_folder_that_does_not_exist_is_refused() {
    let (room, _) = workspaces(dirs(&[]));
    assert_eq!(
        room.create("app", Path::new("/nothing"), false),
        Err(Error::NoSuchDirectory("/nothing".into()))
    );
    assert_eq!(
        room.locate(Path::new("/nothing")),
        Err(Error::NoSuchDirectory("/nothing".into()))
    );
}

#[test]
fn a_directory_has_one_workspace() {
    let (room, _) = workspaces(dirs(&["/a/app"]));
    room.create("first", Path::new("/a/app"), false).unwrap();
    for again in ["second", "first"] {
        assert_eq!(
            room.create(again, Path::new("/a/app"), false),
            Err(Error::DirectoryTaken {
                dir: "/a/app".into(),
                workspace: name("first")
            }),
            "{again}"
        );
    }
}

#[test]
fn a_directory_inside_a_workspace_needs_nested() {
    let (room, _) = workspaces(dirs(&["/w/outer/src/inner"]));
    room.create("outer", Path::new("/w/outer"), false).unwrap();
    assert_eq!(
        room.create("inner", Path::new("/w/outer/src/inner"), false),
        Err(Error::InsideWorkspace {
            workspace: name("outer"),
            dir: "/w/outer".into()
        })
    );
    room.create("inner", Path::new("/w/outer/src/inner"), true)
        .unwrap();
}

#[test]
fn a_directory_beside_or_above_a_workspace_is_not_inside_it() {
    let (room, _) = workspaces(dirs(&["/w/app", "/w/app2"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.create("app2", Path::new("/w/app2"), false).unwrap();
    room.create("above", Path::new("/w"), false).unwrap();
}

#[test]
fn a_link_to_a_folder_is_the_same_workspace_as_the_folder() {
    let dirs = dirs(&["/w/app/src"]).with_link("/l/app", "/w/app");
    let (room, _) = workspaces(dirs);
    let created = room.create("app", Path::new("/l/app"), false).unwrap();
    assert_eq!(created.workspace.dir, PathBuf::from("/w/app"));
    assert_eq!(
        room.locate(Path::new("/l/app/src")).map(|w| w.name),
        Ok(name("app"))
    );
    assert!(matches!(
        room.create("again", Path::new("/w/app"), false),
        Err(Error::DirectoryTaken { .. })
    ));
}

// Locating.

#[test]
fn a_folder_inside_a_workspace_uses_it_and_one_outside_does_not() {
    let (room, _) = workspaces(dirs(&["/w/anvil/src/deep", "/w/other"]));
    room.create("anvil", Path::new("/w/anvil"), false).unwrap();
    assert_eq!(
        room.locate(Path::new("/w/anvil/src/deep")).map(|w| w.name),
        Ok(name("anvil"))
    );
    assert_eq!(room.locate(Path::new("/w/other")), Err(Error::NoWorkspace));
    assert_eq!(
        room.locate(Path::new("/w")),
        Err(Error::NoWorkspace),
        "a parent is not inside the workspace"
    );
}

#[test]
fn the_nearest_of_nested_workspaces_wins() {
    let (room, _) = workspaces(dirs(&["/w/outer/inner/src", "/w/outer/src"]));
    room.create("outer", Path::new("/w/outer"), false).unwrap();
    room.create("inner", Path::new("/w/outer/inner"), true)
        .unwrap();
    assert_eq!(
        room.locate(Path::new("/w/outer/inner/src")).map(|w| w.name),
        Ok(name("inner"))
    );
    assert_eq!(
        room.locate(Path::new("/w/outer/src")).map(|w| w.name),
        Ok(name("outer"))
    );
}

// Listing and showing.

#[test]
fn list_marks_a_main_directory_that_is_gone() {
    let base = dirs(&["/w/gone", "/w/present"]);
    let registry = MemoryRegistry::new();
    let before = Workspaces::new(registry.clone(), base.clone(), PathBuf::from(HOME));
    before.create("gone", Path::new("/w/gone"), false).unwrap();
    before
        .create("present", Path::new("/w/present"), false)
        .unwrap();
    let after = Workspaces::new(registry, base.without_dir("/w/gone"), PathBuf::from(HOME));
    let listed: Vec<(String, bool)> = after
        .list()
        .unwrap()
        .into_iter()
        .map(|d| (d.workspace.name.to_string(), d.dir_exists))
        .collect();
    assert_eq!(
        listed,
        [("gone".to_string(), false), ("present".to_string(), true)]
    );
}

#[test]
fn show_matches_a_name_whatever_its_letter_case() {
    let (room, _) = workspaces(dirs(&["/w/app"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    assert_eq!(room.show("APP").map(|d| d.workspace.name), Ok(name("app")));
    assert_eq!(
        room.show("nobody"),
        Err(Error::NoSuchWorkspace("nobody".into()))
    );
}

// Moving.

#[test]
fn move_points_the_workspace_at_a_new_directory() {
    let (room, _) = workspaces(dirs(&["/old/app", "/new/app/src"]));
    room.create("app", Path::new("/old/app"), false).unwrap();
    let moved = room.move_to("APP", Path::new("/new/app"), false).unwrap();
    assert_eq!(moved.workspace.name, name("app"));
    assert_eq!(
        room.locate(Path::new("/new/app/src")).map(|w| w.name),
        Ok(name("app"))
    );
    assert_eq!(room.locate(Path::new("/old/app")), Err(Error::NoWorkspace));
}

#[test]
fn move_follows_the_rules_for_a_directory() {
    let (room, _) = workspaces(dirs(&["/w/app", "/w/other/sub"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.create("other", Path::new("/w/other"), false).unwrap();
    assert!(matches!(
        room.move_to("app", Path::new("/w/other"), false),
        Err(Error::DirectoryTaken { .. })
    ));
    assert!(matches!(
        room.move_to("app", Path::new("/w/other/sub"), false),
        Err(Error::InsideWorkspace { .. })
    ));
    room.move_to("app", Path::new("/w/other/sub"), true)
        .unwrap();
    assert!(
        room.move_to("app", Path::new("/w/other/sub"), false)
            .is_ok(),
        "to where it already is"
    );
    assert_eq!(
        room.move_to("nobody", Path::new("/w/app"), false),
        Err(Error::NoSuchWorkspace("nobody".into()))
    );
}

#[test]
fn a_workspace_can_move_to_a_folder_inside_its_own_directory() {
    let (room, _) = workspaces(dirs(&["/w/app/sub"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.move_to("app", Path::new("/w/app/sub"), false).unwrap();
}

// Renaming.

#[test]
fn rename_frees_the_old_name() {
    let (room, _) = workspaces(dirs(&["/w/app", "/w/another"]));
    room.create("old", Path::new("/w/app"), false).unwrap();
    let renamed = room.rename("old", "new").unwrap();
    assert_eq!(renamed.old, name("old"));
    assert_eq!(renamed.details.workspace.name, name("new"));
    assert_eq!(
        room.locate(Path::new("/w/app")).map(|w| w.name),
        Ok(name("new"))
    );
    room.create("old", Path::new("/w/another"), false).unwrap();
}

#[test]
fn rename_refuses_a_taken_or_invalid_name() {
    let (room, registry) = workspaces(dirs(&["/w/one", "/w/two"]));
    room.create("one", Path::new("/w/one"), false).unwrap();
    room.create("two", Path::new("/w/two"), false).unwrap();
    registry.claim("leftover");
    assert_eq!(
        room.rename("one", "TWO"),
        Err(Error::NameTaken("TWO".into()))
    );
    assert_eq!(
        room.rename("one", "leftover"),
        Err(Error::NameTaken("leftover".into()))
    );
    assert_eq!(
        room.rename("one", ".."),
        Err(Error::InvalidName("..".into()))
    );
    assert_eq!(
        room.rename("nobody", "free"),
        Err(Error::NoSuchWorkspace("nobody".into()))
    );
    assert_eq!(names(&room), ["one", "two"]);
}

#[test]
fn rename_may_change_only_the_letter_case() {
    let (room, _) = workspaces(dirs(&["/w/app"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.rename("app", "App").unwrap();
    assert_eq!(names(&room), ["App"]);
}

#[test]
fn rename_and_delete_work_with_a_product_workspaces_never_heard_of() {
    let (room, registry) = workspaces(dirs(&["/w/app"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.data_dir(&name("app"), &product("unheard-of")).unwrap();
    room.rename("app", "renamed").unwrap();
    assert_eq!(
        registry.open_data_dir(&name("renamed"), &product("unheard-of")),
        Ok(PathBuf::from("/memory/renamed/unheard-of"))
    );
    room.delete("renamed").unwrap();
    assert!(names(&room).is_empty());
}

// Deleting.

#[test]
fn delete_removes_only_the_workspace_named() {
    let (room, _) = workspaces(dirs(&["/w/app", "/w/other"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.create("other", Path::new("/w/other"), false).unwrap();
    let deleted = room.delete("APP").unwrap();
    assert_eq!(deleted.workspace.name, name("app"));
    assert_eq!(deleted.folder, PathBuf::from("/memory/app"));
    assert_eq!(names(&room), ["other"]);
    assert_eq!(room.locate(Path::new("/w/app")), Err(Error::NoWorkspace));
}

#[test]
fn delete_only_deletes_workspaces() {
    let (room, registry) = workspaces(dirs(&["/w/app"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    registry.claim("leftover");
    for name in ["leftover", "..", ".", "nobody", "a/b"] {
        assert_eq!(
            room.delete(name),
            Err(Error::NoSuchWorkspace(name.into())),
            "{name}"
        );
    }
    assert_eq!(names(&room), ["app"]);
}

// Holding.

#[test]
fn a_held_workspace_is_not_renamed_or_deleted_and_the_product_is_named() {
    let (room, _) = workspaces(dirs(&["/w/app"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    let hold = room.hold(&name("app"), &product("bench")).unwrap();
    let in_use = Err(Error::InUse {
        workspace: name("app"),
        product: "bench".into(),
    });
    assert_eq!(room.rename("app", "new").map(|_| ()), in_use);
    assert_eq!(room.delete("app").map(|_| ()), in_use);
    assert_eq!(names(&room), ["app"]);
    room.move_to("app", Path::new("/w/app"), false)
        .expect("a move does not need the folder, so a hold does not stop it");
    drop(hold);
    room.rename("app", "new").unwrap();
    room.delete("new").unwrap();
}

#[test]
fn hold_makes_the_data_directory_and_needs_a_workspace() {
    let (room, _) = workspaces(dirs(&["/w/app"]));
    assert!(matches!(
        room.hold(&name("app"), &product("bench")),
        Err(Error::NoSuchWorkspace(_))
    ));
    room.create("app", Path::new("/w/app"), false).unwrap();
    let _hold = room.hold(&name("app"), &product("bench")).unwrap();
    assert_eq!(
        room.data_dir(&name("app"), &product("bench")),
        Ok(PathBuf::from("/memory/app/bench"))
    );
}

// Proposing, and making a workspace on first use (ADR bnsa).

#[test]
fn a_proposal_is_the_repository_root_with_a_free_name() {
    let dirs = FakeDirectories::new()
        .with_repository("/w/mono")
        .with_dir("/w/mono/services/api")
        .with_dir("/elsewhere/mono");
    let (room, _) = workspaces(dirs);
    room.create("mono", Path::new("/elsewhere/mono"), false)
        .unwrap();
    let proposal = room.propose(Path::new("/w/mono/services/api")).unwrap();
    assert_eq!(proposal.start, PathBuf::from("/w/mono/services/api"));
    assert_eq!(proposal.main_dir, PathBuf::from("/w/mono"));
    assert_eq!(proposal.name, name("mono-2"));
    assert_eq!(names(&room), ["mono"], "a proposal changes nothing");
}

#[test]
fn a_suggestion_follows_a_link_to_its_folder() {
    let dirs = dirs(&["/w/anvil"]).with_link("/l/other", "/w/anvil");
    let (room, _) = workspaces(dirs);
    assert_eq!(room.suggest(Path::new("/l/other")), Ok(name("anvil")));
}

#[test]
fn locate_or_create_makes_the_proposal_once_and_then_finds_it() {
    let dirs = FakeDirectories::new()
        .with_repository("/w/anvil")
        .with_dir("/w/anvil/src");
    let (room, _) = workspaces(dirs);
    let first = room.locate_or_create(Path::new("/w/anvil/src")).unwrap();
    assert!(first.created);
    assert_eq!(first.details.workspace.name, name("anvil"));
    assert_eq!(first.details.workspace.dir, PathBuf::from("/w/anvil"));
    let second = room.locate_or_create(Path::new("/w/anvil")).unwrap();
    assert!(!second.created);
    assert_eq!(second.details, first.details);
    assert_eq!(names(&room), ["anvil"]);
}

#[test]
fn locate_or_create_inside_a_workspace_uses_it() {
    let (room, _) = workspaces(dirs(&["/w/anvil/src/deep"]));
    room.create("mine", Path::new("/w/anvil"), false).unwrap();
    let found = room
        .locate_or_create(Path::new("/w/anvil/src/deep"))
        .unwrap();
    assert!(!found.created);
    assert_eq!(found.details.workspace.name, name("mine"));
}

#[test]
fn locate_or_create_refuses_what_create_refuses_and_makes_nothing() {
    let (room, _) = workspaces(dirs(&["/w"]));
    assert!(matches!(
        room.locate_or_create(Path::new(HOME)),
        Err(Error::RefusedDirectory(_))
    ));
    assert!(matches!(
        room.locate_or_create(Path::new("/w/missing")),
        Err(Error::NoSuchDirectory(_))
    ));
    assert!(names(&room).is_empty());
}

/// A registry where another process creates a workspace just before the first create.
struct Racing {
    inner: MemoryRegistry,
    first: std::cell::RefCell<Option<poet_workspace::Workspace>>,
}

impl Registry for Racing {
    type Hold = <MemoryRegistry as Registry>::Hold;
    fn list(&self) -> Result<Vec<poet_workspace::Workspace>, Error> {
        self.inner.list()
    }
    fn is_claimed(&self, name: &Name) -> Result<bool, Error> {
        self.inner.is_claimed(name)
    }
    fn create(&self, workspace: &poet_workspace::Workspace) -> Result<(), Error> {
        if let Some(other) = self.first.borrow_mut().take() {
            self.inner.create(&other)?;
        }
        self.inner.create(workspace)
    }
    fn set_dir(&self, workspace: &poet_workspace::Workspace) -> Result<(), Error> {
        self.inner.set_dir(workspace)
    }
    fn rename(&self, old: &Name, new: &Name) -> Result<(), Error> {
        self.inner.rename(old, new)
    }
    fn remove(&self, name: &Name) -> Result<(), Error> {
        self.inner.remove(name)
    }
    fn find_holder(&self, name: &Name) -> Result<Option<String>, Error> {
        self.inner.find_holder(name)
    }
    fn hold_in_change(&self, name: &Name, product: &Product) -> Result<Self::Hold, Error> {
        self.inner.hold(name, product)
    }
    fn open_data_dir(&self, name: &Name, product: &Product) -> Result<PathBuf, Error> {
        self.inner.open_data_dir(name, product)
    }
    fn locate_folder(&self, name: &Name) -> PathBuf {
        self.inner.locate_folder(name)
    }
    fn locate_data_root(&self) -> PathBuf {
        self.inner.locate_data_root()
    }
}

fn racing_workspaces(other: &str, other_dir: &str) -> Workspaces<Racing, FakeDirectories> {
    let registry = Racing {
        inner: MemoryRegistry::new(),
        first: std::cell::RefCell::new(Some(poet_workspace::Workspace {
            name: name(other),
            dir: PathBuf::from(other_dir),
        })),
    };
    let dirs = dirs(&["/w/anvil", "/x/anvil", HOME]);
    Workspaces::new(registry, dirs, PathBuf::from(HOME))
}

#[test]
fn a_workspace_made_meanwhile_for_the_same_directory_is_found() {
    let store = racing_workspaces("anvil", "/w/anvil");
    let found = store.locate_or_create(Path::new("/w/anvil")).unwrap();
    assert!(!found.created);
    assert_eq!(found.details.workspace.name, name("anvil"));
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn a_name_taken_meanwhile_by_another_directory_gets_the_next_free_one() {
    let store = racing_workspaces("anvil", "/x/anvil");
    let made = store.locate_or_create(Path::new("/w/anvil")).unwrap();
    assert!(made.created);
    assert_eq!(made.details.workspace.name, name("anvil-2"));
    assert_eq!(made.details.workspace.dir, PathBuf::from("/w/anvil"));
}
