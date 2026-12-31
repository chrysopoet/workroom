//! Test support for `poet-workspace`: [`MemoryRegistry`] and [`FakeDirectories`], so the core is
//! tested without a file system, and [`registry_contract`], which every [`Registry`] passes.

// Every public item is documented, as in every library crate of the product.
#![warn(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use poet_workspace::{Directories, Error, Name, Product, Registry, Workspace};

/// Where the folders of a [`MemoryRegistry`] seem to be. Nothing is written there.
pub const MEMORY_ROOT: &str = "/memory";

#[derive(Default)]
struct State {
    /// Each workspace's main directory, by its exact name.
    workspaces: BTreeMap<String, PathBuf>,
    /// Names held by something that is not a workspace, such as a folder left by a crash.
    claimed: BTreeSet<String>,
    /// The data directories that exist: workspace name, then product.
    data_dirs: BTreeSet<(String, String)>,
    /// How many holds each product has on each workspace.
    holds: BTreeMap<(String, String), usize>,
}

/// A registry in memory. Clones share one registry, so a test can look at what the core did.
#[derive(Clone, Default)]
pub struct MemoryRegistry {
    changes: Arc<Mutex<()>>,
    state: Arc<Mutex<State>>,
}

impl MemoryRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Claims a name without making a workspace, as a folder left by a crash would.
    pub fn claim(&self, name: &str) {
        self.lock().claimed.insert(name.to_string());
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A test that panicked while it held the lock leaves the state as it was; it is still read.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A hold on a workspace of a [`MemoryRegistry`]. Dropping it lets go.
pub struct MemoryHold {
    state: Arc<Mutex<State>>,
    key: (String, String),
}

impl Drop for MemoryHold {
    fn drop(&mut self) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(count) = state.holds.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 {
                state.holds.remove(&self.key);
            }
        }
    }
}

fn no_such(name: &Name) -> Error {
    Error::NoSuchWorkspace(name.to_string())
}

impl Registry for MemoryRegistry {
    type Hold = MemoryHold;

    fn begin_change(&self) -> Result<impl Sized + '_, Error> {
        Ok(self.changes.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn list(&self) -> Result<Vec<Workspace>, Error> {
        self.lock()
            .workspaces
            .iter()
            .map(|(name, dir)| {
                Ok(Workspace {
                    name: Name::parse(name)?,
                    dir: dir.clone(),
                })
            })
            .collect()
    }

    fn is_claimed(&self, name: &Name) -> Result<bool, Error> {
        let state = self.lock();
        Ok(state
            .workspaces
            .keys()
            .chain(state.claimed.iter())
            .any(|held| name.matches(held)))
    }

    fn create(&self, workspace: &Workspace) -> Result<(), Error> {
        let mut state = self.lock();
        let name = workspace.name.as_str();
        let held = state.workspaces.keys().chain(state.claimed.iter());
        if held.into_iter().any(|held| workspace.name.matches(held)) {
            return Err(Error::NameTaken(name.to_string()));
        }
        state
            .workspaces
            .insert(name.to_string(), workspace.dir.clone());
        Ok(())
    }

    fn set_dir(&self, workspace: &Workspace) -> Result<(), Error> {
        let mut state = self.lock();
        match state.workspaces.get_mut(workspace.name.as_str()) {
            Some(dir) => {
                *dir = workspace.dir.clone();
                Ok(())
            }
            None => Err(no_such(&workspace.name)),
        }
    }

    fn rename(&self, old: &Name, new: &Name) -> Result<(), Error> {
        let mut state = self.lock();
        let dir = state
            .workspaces
            .remove(old.as_str())
            .ok_or_else(|| no_such(old))?;
        state.workspaces.insert(new.to_string(), dir);
        let moved: Vec<_> = state
            .data_dirs
            .iter()
            .filter(|(name, _)| name == old.as_str())
            .cloned()
            .collect();
        for (name, product) in moved {
            state.data_dirs.remove(&(name, product.clone()));
            state.data_dirs.insert((new.to_string(), product));
        }
        Ok(())
    }

    fn remove(&self, name: &Name) -> Result<(), Error> {
        let mut state = self.lock();
        state
            .workspaces
            .remove(name.as_str())
            .ok_or_else(|| no_such(name))?;
        state.data_dirs.retain(|(owner, _)| owner != name.as_str());
        Ok(())
    }

    fn find_holder(&self, name: &Name) -> Result<Option<String>, Error> {
        Ok(self
            .lock()
            .holds
            .keys()
            .find(|(owner, _)| owner == name.as_str())
            .map(|(_, product)| product.clone()))
    }

    fn hold_in_change(&self, name: &Name, product: &Product) -> Result<MemoryHold, Error> {
        self.open_data_dir(name, product)?;
        let key = (name.to_string(), product.to_string());
        *self.lock().holds.entry(key.clone()).or_default() += 1;
        Ok(MemoryHold {
            state: self.state.clone(),
            key,
        })
    }

    fn open_data_dir(&self, name: &Name, product: &Product) -> Result<PathBuf, Error> {
        let mut state = self.lock();
        if !state.workspaces.contains_key(name.as_str()) {
            return Err(no_such(name));
        }
        state
            .data_dirs
            .insert((name.to_string(), product.to_string()));
        Ok(self.locate_folder(name).join(product.as_str()))
    }

    fn locate_folder(&self, name: &Name) -> PathBuf {
        Path::new(MEMORY_ROOT).join(name.as_str())
    }

    fn locate_data_root(&self) -> PathBuf {
        PathBuf::from(MEMORY_ROOT)
    }
}

/// A file system of directories, links and repositories, described by the test.
#[derive(Clone, Default)]
pub struct FakeDirectories {
    dirs: BTreeSet<PathBuf>,
    links: BTreeMap<PathBuf, PathBuf>,
    repositories: BTreeSet<PathBuf>,
}

impl FakeDirectories {
    /// No directories at all.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a directory, and every directory above it.
    pub fn with_dir(mut self, dir: impl AsRef<Path>) -> Self {
        for above in dir.as_ref().ancestors() {
            self.dirs.insert(above.to_path_buf());
        }
        self
    }

    /// Adds a directory that is the root of a repository.
    pub fn with_repository(self, dir: impl AsRef<Path>) -> Self {
        let mut this = self.with_dir(dir.as_ref());
        this.repositories.insert(dir.as_ref().to_path_buf());
        this
    }

    /// Adds a link: `link` and every path below it lead to `target`.
    pub fn with_link(mut self, link: impl AsRef<Path>, target: impl AsRef<Path>) -> Self {
        self.links
            .insert(link.as_ref().to_path_buf(), target.as_ref().to_path_buf());
        self
    }

    /// Removes a directory and every directory below it.
    pub fn without_dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.dirs.retain(|d| !d.starts_with(dir.as_ref()));
        self
    }
}

impl Directories for FakeDirectories {
    fn resolve(&self, path: &Path) -> Result<PathBuf, Error> {
        let real = self
            .links
            .iter()
            .find_map(|(link, target)| {
                path.strip_prefix(link).ok().map(|rest| {
                    if rest.as_os_str().is_empty() {
                        target.clone()
                    } else {
                        target.join(rest)
                    }
                })
            })
            .unwrap_or_else(|| path.to_path_buf());
        if self.dirs.contains(&real) {
            Ok(real)
        } else {
            Err(Error::NoSuchDirectory(path.to_path_buf()))
        }
    }

    fn exists(&self, dir: &Path) -> bool {
        self.dirs.contains(dir)
    }

    fn is_repository_root(&self, dir: &Path) -> bool {
        self.repositories.contains(dir)
    }
}

fn name(text: &str) -> Name {
    Name::parse(text).expect("a valid name in the contract")
}

fn product(text: &str) -> Product {
    Product::parse(text).expect("a valid product in the contract")
}

fn workspace(text: &str, dir: &Path) -> Workspace {
    Workspace {
        name: name(text),
        dir: dir.to_path_buf(),
    }
}

/// One case of the contract: its name, and the check, given a fresh, empty registry and two
/// directories that exist.
type Case<R> = (&'static str, fn(&R, &Path, &Path));

/// The contract that every [`Registry`] keeps, so that any of them can stand in for another. `fresh`
/// returns an empty registry, and two distinct directories that exist, each time it is called.
/// Panics, naming the case, on the first that fails.
pub fn registry_contract<R: Registry>(mut fresh: impl FnMut() -> (R, PathBuf, PathBuf)) {
    let cases: &[Case<R>] = &[
        ("an empty registry lists nothing", empty_lists_nothing),
        (
            "a created workspace is listed and claims its name",
            created_is_listed,
        ),
        (
            "creating a claimed name is refused",
            claimed_name_is_refused,
        ),
        (
            "a name is claimed whatever its letter case",
            claimed_whatever_the_case,
        ),
        ("set_dir records another main directory", set_dir_records),
        (
            "rename gives a new name and frees the old one",
            rename_moves,
        ),
        (
            "rename keeps the data of a product it does not know",
            rename_keeps_data,
        ),
        (
            "remove forgets the workspace and frees its name",
            remove_forgets,
        ),
        ("a hold is found while it lasts", hold_is_found),
        (
            "several holds of one workspace exist at once",
            holds_are_shared,
        ),
        (
            "an unknown workspace cannot be held or given data",
            unknown_is_refused,
        ),
        (
            "the data directory is in the workspace folder",
            data_dir_is_in_folder,
        ),
    ];
    for (case, check) in cases {
        let (registry, a, b) = fresh();
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&registry, &a, &b)));
        if let Err(panic) = outcome {
            let detail = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            panic!("registry contract, case '{case}': {detail}");
        }
    }
}

fn empty_lists_nothing<R: Registry>(registry: &R, _: &Path, _: &Path) {
    assert_eq!(registry.list().unwrap(), vec![]);
    assert!(!registry.is_claimed(&name("app")).unwrap());
    assert_eq!(registry.find_holder(&name("app")).unwrap(), None);
}

fn created_is_listed<R: Registry>(registry: &R, a: &Path, b: &Path) {
    registry.create(&workspace("beta", b)).unwrap();
    registry.create(&workspace("alpha", a)).unwrap();
    assert_eq!(
        registry.list().unwrap(),
        vec![workspace("alpha", a), workspace("beta", b)],
        "sorted by name"
    );
    assert!(registry.is_claimed(&name("alpha")).unwrap());
}

fn claimed_name_is_refused<R: Registry>(registry: &R, a: &Path, b: &Path) {
    registry.create(&workspace("app", a)).unwrap();
    assert_eq!(
        registry.create(&workspace("app", b)),
        Err(Error::NameTaken("app".into()))
    );
    assert_eq!(registry.list().unwrap(), vec![workspace("app", a)]);
}

fn claimed_whatever_the_case<R: Registry>(registry: &R, a: &Path, b: &Path) {
    registry.create(&workspace("app", a)).unwrap();
    assert!(registry.is_claimed(&name("APP")).unwrap());
    assert_eq!(
        registry.create(&workspace("App", b)),
        Err(Error::NameTaken("App".into()))
    );
}

fn set_dir_records<R: Registry>(registry: &R, a: &Path, b: &Path) {
    registry.create(&workspace("app", a)).unwrap();
    registry.set_dir(&workspace("app", b)).unwrap();
    assert_eq!(registry.list().unwrap(), vec![workspace("app", b)]);
}

fn rename_moves<R: Registry>(registry: &R, a: &Path, _: &Path) {
    registry.create(&workspace("old", a)).unwrap();
    registry.rename(&name("old"), &name("new")).unwrap();
    assert_eq!(registry.list().unwrap(), vec![workspace("new", a)]);
    assert!(!registry.is_claimed(&name("old")).unwrap());
}

fn rename_keeps_data<R: Registry>(registry: &R, a: &Path, _: &Path) {
    registry.create(&workspace("old", a)).unwrap();
    let before = registry
        .open_data_dir(&name("old"), &product("unheard-of"))
        .unwrap();
    registry.rename(&name("old"), &name("new")).unwrap();
    let after = registry
        .open_data_dir(&name("new"), &product("unheard-of"))
        .unwrap();
    assert_eq!(
        after,
        registry.locate_folder(&name("new")).join("unheard-of")
    );
    assert_ne!(before, after);
}

fn remove_forgets<R: Registry>(registry: &R, a: &Path, b: &Path) {
    registry.create(&workspace("app", a)).unwrap();
    registry
        .open_data_dir(&name("app"), &product("unheard-of"))
        .unwrap();
    registry.create(&workspace("other", b)).unwrap();
    registry.remove(&name("app")).unwrap();
    assert_eq!(registry.list().unwrap(), vec![workspace("other", b)]);
    assert!(!registry.is_claimed(&name("app")).unwrap());
    registry.create(&workspace("app", a)).unwrap();
}

fn hold_is_found<R: Registry>(registry: &R, a: &Path, _: &Path) {
    registry.create(&workspace("app", a)).unwrap();
    let hold = registry.hold(&name("app"), &product("bench")).unwrap();
    assert_eq!(
        registry.find_holder(&name("app")).unwrap().as_deref(),
        Some("bench")
    );
    drop(hold);
    assert_eq!(registry.find_holder(&name("app")).unwrap(), None);
}

fn holds_are_shared<R: Registry>(registry: &R, a: &Path, _: &Path) {
    registry.create(&workspace("app", a)).unwrap();
    let first = registry.hold(&name("app"), &product("bench")).unwrap();
    let second = registry.hold(&name("app"), &product("bench")).unwrap();
    drop(first);
    assert_eq!(
        registry.find_holder(&name("app")).unwrap().as_deref(),
        Some("bench"),
        "the second hold still holds"
    );
    drop(second);
    assert_eq!(registry.find_holder(&name("app")).unwrap(), None);
}

fn unknown_is_refused<R: Registry>(registry: &R, _: &Path, _: &Path) {
    assert!(matches!(
        registry.hold(&name("nobody"), &product("bench")),
        Err(Error::NoSuchWorkspace(_))
    ));
    assert_eq!(
        registry.open_data_dir(&name("nobody"), &product("bench")),
        Err(Error::NoSuchWorkspace("nobody".into()))
    );
}

fn data_dir_is_in_folder<R: Registry>(registry: &R, a: &Path, _: &Path) {
    registry.create(&workspace("app", a)).unwrap();
    let dir = registry
        .open_data_dir(&name("app"), &product("bench"))
        .unwrap();
    assert_eq!(dir, registry.locate_folder(&name("app")).join("bench"));
    assert_eq!(
        registry
            .open_data_dir(&name("app"), &product("bench"))
            .unwrap(),
        dir,
        "asking again gives the same directory"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_registry_keeps_the_contract() {
        registry_contract(|| {
            (
                MemoryRegistry::new(),
                PathBuf::from("/w/a"),
                PathBuf::from("/w/b"),
            )
        });
    }

    #[test]
    fn fake_directories_follow_links_and_know_their_repositories() {
        let dirs = FakeDirectories::new()
            .with_repository("/w/app")
            .with_link("/link", "/w/app");
        assert_eq!(
            dirs.resolve(Path::new("/link")),
            Ok(PathBuf::from("/w/app"))
        );
        assert!(dirs.exists(Path::new("/w")));
        assert!(dirs.is_repository_root(Path::new("/w/app")));
        assert_eq!(
            dirs.resolve(Path::new("/nothing")),
            Err(Error::NoSuchDirectory(PathBuf::from("/nothing")))
        );
    }
}
