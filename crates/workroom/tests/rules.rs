//! Every rule of [`Workroom`], with an in-memory registry and fake directories. The behaviour
//! criteria of ADR 0001 that do not need a real file system are here; the others are in the tests
//! of `workroom-fs`.

use std::path::{Path, PathBuf};

use workroom::{Error, Name, Product, Registry, Workroom};
use workroom_testkit::{FakeDirectories, MemoryRegistry};

type Room = Workroom<MemoryRegistry, FakeDirectories>;

const HOME: &str = "/home/me";

fn room(dirs: FakeDirectories) -> (Room, MemoryRegistry) {
    let registry = MemoryRegistry::new();
    let room = Workroom::new(registry.clone(), dirs.with_dir(HOME), PathBuf::from(HOME));
    (room, registry)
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

fn names(room: &Room) -> Vec<String> {
    room.list()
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
    let (room, _) = room(dirs);
    assert_eq!(
        room.find_main_dir(Path::new("/w/outer/inner/src/deep")),
        Ok(PathBuf::from("/w/outer/inner"))
    );
}

#[test]
fn without_a_repository_the_main_directory_is_where_it_starts() {
    let (room, _) = room(dirs(&["/w/notes/ideas"]));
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
    let (room, _) = room(dirs);
    let notes = PathBuf::from(format!("{HOME}/notes"));
    assert_eq!(room.find_main_dir(&notes), Ok(notes));
}

#[test]
fn the_root_the_home_and_the_data_folder_are_never_a_main_directory() {
    let data = format!("{}/ledgerbook", workroom_testkit::MEMORY_ROOT);
    let (room, registry) = room(dirs(&["/", workroom_testkit::MEMORY_ROOT, &data]));
    for dir in ["/", HOME, workroom_testkit::MEMORY_ROOT, data.as_str()] {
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
    let (room, _) = room(dirs(&["/w/app"]));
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
    let (room, _) = room(dirs(&[&notes]));
    assert!(room.create("notes", Path::new(&notes), false).is_ok());
}

#[test]
fn a_suggestion_is_the_directory_name_made_safe() {
    let (room, _) = room(dirs(&["/w/My App"]));
    assert_eq!(room.suggest(Path::new("/w/My App")), Ok(name("My-App")));
    assert_eq!(room.suggest(Path::new("/w/%%%")), Ok(name("workspace")));
    assert_eq!(room.suggest(Path::new("/")), Ok(name("workspace")));
}

#[test]
fn a_taken_name_gets_a_free_one_from_suggest() {
    let (room, registry) = room(dirs(&["/a/app", "/b/app", "/c/App"]));
    room.create("app", Path::new("/a/app"), false).unwrap();
    registry.claim("app-2");
    assert_eq!(room.suggest(Path::new("/c/App")), Ok(name("App-3")));
}

// Creating.

#[test]
fn a_new_folder_gets_a_workspace_that_is_then_reused() {
    let (room, _) = room(dirs(&["/w/anvil/src"]));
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
    let (room, _) = room(dirs(&["/a/app", "/b/app"]));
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
    let (room, registry) = room(dirs(&["/a/app"]));
    registry.claim("app");
    assert_eq!(
        room.create("app", Path::new("/a/app"), false),
        Err(Error::NameTaken("app".into()))
    );
}

#[test]
fn an_invalid_name_creates_nothing() {
    let (room, _) = room(dirs(&["/a/app"]));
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
    let (room, _) = room(dirs(&[]));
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
    let (room, _) = room(dirs(&["/a/app"]));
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
    let (room, _) = room(dirs(&["/w/outer/src/inner"]));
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
    let (room, _) = room(dirs(&["/w/app", "/w/app2"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.create("app2", Path::new("/w/app2"), false).unwrap();
    room.create("above", Path::new("/w"), false).unwrap();
}

#[test]
fn a_link_to_a_folder_is_the_same_workspace_as_the_folder() {
    let dirs = dirs(&["/w/app/src"]).with_link("/l/app", "/w/app");
    let (room, _) = room(dirs);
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
    let (room, _) = room(dirs(&["/w/anvil/src/deep", "/w/other"]));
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
    let (room, _) = room(dirs(&["/w/outer/inner/src", "/w/outer/src"]));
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
    let before = Workroom::new(registry.clone(), base.clone(), PathBuf::from(HOME));
    before.create("gone", Path::new("/w/gone"), false).unwrap();
    before
        .create("present", Path::new("/w/present"), false)
        .unwrap();
    let after = Workroom::new(registry, base.without_dir("/w/gone"), PathBuf::from(HOME));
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
    let (room, _) = room(dirs(&["/w/app"]));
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
    let (room, _) = room(dirs(&["/old/app", "/new/app/src"]));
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
    let (room, _) = room(dirs(&["/w/app", "/w/other/sub"]));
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
    let (room, _) = room(dirs(&["/w/app/sub"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.move_to("app", Path::new("/w/app/sub"), false).unwrap();
}

// Renaming.

#[test]
fn rename_frees_the_old_name() {
    let (room, _) = room(dirs(&["/w/app", "/w/another"]));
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
    let (room, registry) = room(dirs(&["/w/one", "/w/two"]));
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
    let (room, _) = room(dirs(&["/w/app"]));
    room.create("app", Path::new("/w/app"), false).unwrap();
    room.rename("app", "App").unwrap();
    assert_eq!(names(&room), ["App"]);
}

#[test]
fn rename_and_delete_work_with_a_product_workroom_never_heard_of() {
    let (room, registry) = room(dirs(&["/w/app"]));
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
    let (room, _) = room(dirs(&["/w/app", "/w/other"]));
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
    let (room, registry) = room(dirs(&["/w/app"]));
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
    let (room, _) = room(dirs(&["/w/app"]));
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
    let (room, _) = room(dirs(&["/w/app"]));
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
