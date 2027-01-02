//! A product that keeps data by workspace, as any product that adopts `poet-workspace` will: it
//! finds the workspace of the directory it runs in, holds it while it works, and writes in its data
//! directory. A user then renames or deletes the workspace. Every step uses a library crate, never
//! the command.

use std::fs;
use std::path::PathBuf;

use poet_workspace::{Error, Product};
use poet_workspace_fs::{FsDirectories, FsRegistry, Place};

/// A home with a project below it, removed when it is dropped.
struct Machine {
    place: Place,
}

impl Machine {
    fn new(label: &str) -> Machine {
        let base = std::env::temp_dir().join(format!(
            "poet-workspace-consumer-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("home/project/src")).unwrap();
        fs::create_dir_all(base.join("home/project/.git")).unwrap();
        let base = fs::canonicalize(&base).unwrap();
        Machine {
            place: Place {
                home: base.join("home"),
                real_home: base.join("home"),
                working_dir: base.join("home/project/src"),
            },
        }
    }

    fn project(&self) -> PathBuf {
        self.place.home.join("project")
    }

    fn workspaces(&self) -> poet_workspace::Workspaces<FsRegistry, FsDirectories> {
        poet_workspace_fs::workspaces(&self.place)
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.place.home.parent().unwrap());
    }
}

#[test]
fn a_product_finds_its_workspace_holds_it_and_keeps_its_data_there() {
    let machine = Machine::new("full");
    let product = Product::parse("bench").unwrap();
    let room = machine.workspaces();

    // No workspace yet: the product is told so, and makes the proposed one on first use.
    assert_eq!(
        room.locate(&machine.place.working_dir),
        Err(Error::NoWorkspace)
    );
    let made = room.locate_or_create(&machine.place.working_dir).unwrap();
    assert!(made.created);

    // From any folder below the main directory it finds the same workspace.
    let workspace = room.locate(&machine.place.working_dir).unwrap();
    assert_eq!(workspace.dir, machine.project());
    let opened = room.open(&machine.place.working_dir, &product).unwrap();
    assert_eq!(opened.workspace, workspace);
    let hold = opened.hold;
    let data = opened.data_dir;
    fs::write(data.join("results"), "measured").unwrap();
    assert_eq!(
        data,
        machine
            .place
            .home
            .join(".chrysopoet/workspaces/project/bench")
    );

    // While the product works, the workspace is not renamed or deleted under it.
    assert!(matches!(
        room.rename(workspace.name.as_str(), "renamed"),
        Err(Error::InUse { .. })
    ));
    drop(hold);

    // Once it stops, the workspace moves as one, with the product's data.
    room.rename(workspace.name.as_str(), "renamed").unwrap();
    let renamed = room.locate(&machine.place.working_dir).unwrap();
    let reopened = room.open(&machine.place.working_dir, &product).unwrap();
    assert_eq!(reopened.workspace, renamed);
    let data = reopened.data_dir;
    assert_eq!(
        fs::read_to_string(data.join("results")).unwrap(),
        "measured"
    );
    assert!(matches!(room.delete("renamed"), Err(Error::InUse { .. })));
    drop(reopened.hold);
    room.delete("renamed").unwrap();
    assert!(
        machine.project().join("src").is_dir(),
        "the project is untouched"
    );
}

#[test]
fn a_product_that_wants_its_own_name_for_a_workspace_is_refused_when_it_is_taken() {
    let machine = Machine::new("taken");
    let room = machine.workspaces();
    room.create("project", &machine.project(), false).unwrap();
    let other = machine.place.home.join("other");
    fs::create_dir_all(&other).unwrap();
    assert_eq!(
        room.create("Project", &other, false),
        Err(Error::NameTaken("Project".into()))
    );
    assert_eq!(
        room.suggest(&machine.project()).unwrap().as_str(),
        "project-2"
    );
}

#[test]
fn products_starting_at_once_make_one_workspace() {
    let machine = Machine::new("race");
    let start = machine.place.working_dir.clone();
    let place = machine.place.clone();
    let made: Vec<bool> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|_| {
                let place = place.clone();
                let start = start.clone();
                scope.spawn(move || {
                    poet_workspace_fs::workspaces(&place)
                        .locate_or_create(&start)
                        .expect("found or made")
                        .created
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    assert_eq!(
        made.iter().filter(|created| **created).count(),
        1,
        "{made:?}"
    );
    let all = machine.workspaces().list().unwrap();
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].workspace.dir, machine.project());
}
