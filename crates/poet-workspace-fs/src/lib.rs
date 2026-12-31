//! The file-system adapter of `poet-workspace`. [`FsRegistry`] keeps each workspace as one
//! folder, `<home>/.chrysopoet/workspaces/<name>/`, with the record of the main directory in its
//! `workroom` folder and a data directory for each product beside it. [`FsDirectories`] asks the
//! file system about directories. [`here`] and [`workroom`] compose them for the program that runs.
//!
//! Every change is made in one step: a new workspace is built beside the others and renamed into
//! place, a new main directory is written beside the record and renamed over it, and a deleted
//! workspace is renamed out of the way before it is removed. The folders are for their owner only, on
//! systems that have such a mode.

// Every public item is documented: a product that depends on poet-workspace reads this API in rustdoc.
#![warn(missing_docs)]

mod evidence;
pub use evidence::Evidence;

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use poet_workspace::{
    Directories, Error, Name, Product, Registry, Workroom, Workspace, RECORD_FOLDER,
};

/// The file in a workspace's record folder that holds the real path of its main directory.
pub const RECORD_FILE: &str = "workspace";

/// The file in a product's data directory that the product locks while it holds the workspace.
pub const IN_USE_FILE: &str = "in-use";

/// Environment variable that overrides the workspace registry root when set and non-empty.
pub const ROOT_ENV: &str = "POET_WORKSPACE_ROOT";

/// Legacy environment variable consulted when [`ROOT_ENV`] is unset or empty.
pub const LEGACY_ROOT_ENV: &str = "WORKROOM_ROOT";

/// The folder of every product's data: `<home>/.chrysopoet`.
pub fn products_root(home: &Path) -> PathBuf {
    home.join(".chrysopoet")
}

/// Where every workspace folder is: `<home>/.chrysopoet/workspaces`.
pub fn data_root(home: &Path) -> PathBuf {
    products_root(home).join("workspaces")
}

/// The workspaces kept as folders below one root.
#[derive(Debug, Clone)]
pub struct FsRegistry {
    root: PathBuf,
    products_root: PathBuf,
}

impl FsRegistry {
    /// The workspaces kept below `root`, which is also the folder no main directory may be in.
    /// Nothing is made until a workspace is created.
    pub fn new(root: PathBuf) -> Self {
        FsRegistry {
            products_root: root.clone(),
            root,
        }
    }

    /// The workspaces kept below `<products_root>/workspaces`. No main directory may be in
    /// `products_root`.
    pub fn for_products_root(products_root: PathBuf) -> Self {
        FsRegistry {
            root: products_root.join("workspaces"),
            products_root,
        }
    }

    /// The workspaces of a home directory, below [`data_root`]. No main directory may be in
    /// [`products_root`].
    pub fn for_home(home: &Path) -> Self {
        Self::for_products_root(products_root(home))
    }

    /// The workspaces from [`ROOT_ENV`] (or [`LEGACY_ROOT_ENV`] when [`ROOT_ENV`] is unset or
    /// empty), otherwise [`Self::for_home`]. Refuses a relative or non-UTF-8 override path.
    pub fn from_env_or_home(home: &Path) -> Result<Self, Error> {
        let env_root = match std::env::var_os(ROOT_ENV) {
            Some(value) if !value.is_empty() => Some((ROOT_ENV, value)),
            _ => match std::env::var_os(LEGACY_ROOT_ENV) {
                Some(value) if !value.is_empty() => Some((LEGACY_ROOT_ENV, value)),
                _ => None,
            },
        };
        match env_root {
            Some((var, value)) => {
                let root = PathBuf::from(value);
                if !root.is_absolute() {
                    return Err(Error::unusable(
                        &root,
                        &io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("{var} must be an absolute path"),
                        ),
                    ));
                }
                record_bytes(&root)?;
                Ok(Self::new(root))
            }
            None => Ok(Self::for_home(home)),
        }
    }

    /// The folder that holds every workspace folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn record(&self, name: &Name) -> PathBuf {
        self.locate_folder(name)
            .join(RECORD_FOLDER)
            .join(RECORD_FILE)
    }

    fn exists(&self, name: &Name) -> bool {
        self.record(name).is_file()
    }
}

/// A product's hold on a workspace: a shared lock on its `in-use` file, which the system releases
/// when this is dropped or the process ends.
#[derive(Debug)]
pub struct FsHold {
    _file: File,
}

impl Registry for FsRegistry {
    type Hold = FsHold;

    fn begin_change(&self) -> Result<impl Sized + '_, Error> {
        create_private_dir(&self.root, true).map_err(|e| Error::unusable(&self.root, &e))?;
        let path = self.root.join(".registry.lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| Error::unusable(&path, &e))?;
        file.lock().map_err(|e| Error::unusable(&path, &e))?;
        Ok(file)
    }

    fn list(&self) -> Result<Vec<Workspace>, Error> {
        let inventory = self.inspect()?;
        for issue in inventory.issues {
            // A reserved name without a workroom folder has never claimed a directory.
            let folder = self.locate_folder(&issue.name).join(RECORD_FOLDER);
            if !matches!(fs::symlink_metadata(folder), Err(e) if e.kind() == io::ErrorKind::NotFound)
            {
                return Err(issue.error);
            }
        }
        Ok(inventory.entries)
    }

    fn inspect(&self) -> Result<poet_workspace::Inventory, Error> {
        let listing = match fs::read_dir(&self.root) {
            Ok(listing) => listing,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(poet_workspace::Inventory::default())
            }
            Err(error) => return Err(Error::unusable(&self.root, &error)),
        };
        let mut found = poet_workspace::Inventory::default();
        for item in listing {
            let item = item.map_err(|e| Error::unusable(&self.root, &e))?;
            // A folder whose name is not a workspace name, such as a hidden one being built or
            // deleted, is never a workspace.
            let Ok(name) = Name::parse(&item.file_name().to_string_lossy()) else {
                continue;
            };
            let record = self.record(&name);
            let result = fs::read_to_string(&record).and_then(|value| {
                let dir = PathBuf::from(value);
                if !dir.is_absolute() || dir.as_os_str().as_encoded_bytes().contains(&0) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "expected an absolute directory path",
                    ));
                }
                Ok(dir)
            });
            match result {
                Ok(dir) => found.entries.push(Workspace { name, dir }),
                Err(error) => found.issues.push(poet_workspace::RecordIssue {
                    name,
                    error: Error::unusable(&record, &error),
                }),
            }
        }
        found.entries.sort_by(|a, b| a.name.cmp(&b.name));
        found.issues.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }

    fn is_claimed(&self, name: &Name) -> Result<bool, Error> {
        // Read, not looked up, so that letter case is ignored on every system.
        let listing = match fs::read_dir(&self.root) {
            Ok(listing) => listing,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(Error::unusable(&self.root, &error)),
        };
        for item in listing {
            let item = item.map_err(|e| Error::unusable(&self.root, &e))?;
            if name.matches(&item.file_name().to_string_lossy()) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn create(&self, workspace: &Workspace) -> Result<(), Error> {
        let bytes = record_bytes(&workspace.dir)?;
        create_private_dir(&self.root, true).map_err(|e| Error::unusable(&self.root, &e))?;
        let name = &workspace.name;
        let folder = self.locate_folder(name);
        if self.is_claimed(name)? {
            return Err(Error::NameTaken(name.to_string()));
        }
        // Built in a hidden folder and renamed into place in one step, so an interruption never
        // leaves half a workspace. The rename is the claim: it fails when the name has a folder with
        // something in it.
        let pending = self
            .root
            .join(format!(".pending-{name}-{}", unique_suffix()));
        create_private_dir(&pending, false).map_err(|e| Error::unusable(&pending, &e))?;
        let record_dir = pending.join(RECORD_FOLDER);
        let built = create_private_dir(&record_dir, false)
            .and_then(|()| fs::write(record_dir.join(RECORD_FILE), bytes));
        if let Err(error) = built {
            let _ = fs::remove_dir_all(&pending);
            return Err(Error::unusable(&pending, &error));
        }
        match fs::rename(&pending, &folder) {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = fs::remove_dir_all(&pending);
                if folder.exists() {
                    Err(Error::NameTaken(name.to_string()))
                } else {
                    Err(Error::unusable(&folder, &error))
                }
            }
        }
    }

    fn set_dir(&self, workspace: &Workspace) -> Result<(), Error> {
        let record = self.record(&workspace.name);
        // Written beside the record and renamed over it, so a failure leaves the old one whole.
        let bytes = record_bytes(&workspace.dir)?;
        let pending = record.with_extension(format!("pending-{}", unique_suffix()));
        let mut file = File::create_new(&pending).map_err(|e| Error::unusable(&pending, &e))?;
        let written = file.write_all(bytes);
        drop(file);
        written
            .and_then(|()| fs::rename(&pending, &record))
            .map_err(|error| {
                let _ = fs::remove_file(&pending);
                Error::unusable(&record, &error)
            })
    }

    fn rename(&self, old: &Name, new: &Name) -> Result<(), Error> {
        let from = self.locate_folder(old);
        fs::rename(&from, self.locate_folder(new)).map_err(|e| Error::unusable(&from, &e))
    }

    fn remove(&self, name: &Name) -> Result<(), Error> {
        let folder = self.locate_folder(name);
        // Renamed out of the way in one step first, so an interruption never leaves half a
        // workspace.
        let doomed = self
            .root
            .join(format!(".deleting-{name}-{}", unique_suffix()));
        fs::rename(&folder, &doomed).map_err(|e| Error::unusable(&folder, &e))?;
        cleanup(&doomed, |path| fs::remove_dir_all(path))
    }

    fn find_holder(&self, name: &Name) -> Result<Option<String>, Error> {
        let folder = self.locate_folder(name);
        let listing = match fs::read_dir(&folder) {
            Ok(listing) => listing,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(Error::unusable(&folder, &error)),
        };
        let mut products: Vec<String> = Vec::new();
        for item in listing {
            let item = item.map_err(|e| Error::unusable(&folder, &e))?;
            let product = item.file_name().to_string_lossy().into_owned();
            if product != RECORD_FOLDER && item.path().is_dir() {
                products.push(product);
            }
        }
        products.sort();
        for product in products {
            let path = folder.join(&product).join(IN_USE_FILE);
            let file = match OpenOptions::new().write(true).open(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(Error::unusable(&path, &error)),
            };
            // An exclusive lock is granted only when no product holds a shared one. It is let go
            // at once, when the file is closed.
            match file.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => return Ok(Some(product)),
                Err(TryLockError::Error(error)) => return Err(Error::unusable(&path, &error)),
            }
        }
        Ok(None)
    }

    fn hold_in_change(&self, name: &Name, product: &Product) -> Result<FsHold, Error> {
        let path = self.open_data_dir(name, product)?.join(IN_USE_FILE);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| Error::unusable(&path, &e))?;
        // Shared, so several programs hold one workspace at once. It waits only while a rename or a
        // delete checks the lock, which takes no longer than opening the file.
        file.lock_shared().map_err(|e| Error::unusable(&path, &e))?;
        Ok(FsHold { _file: file })
    }

    fn open_data_dir(&self, name: &Name, product: &Product) -> Result<PathBuf, Error> {
        if !self.exists(name) {
            return Err(Error::NoSuchWorkspace(name.to_string()));
        }
        let dir = self.locate_folder(name).join(product.as_str());
        match create_private_dir(&dir, false) {
            Ok(()) => Ok(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(dir),
            Err(error) => Err(Error::unusable(&dir, &error)),
        }
    }

    fn locate_folder(&self, name: &Name) -> PathBuf {
        self.root.join(name.as_str())
    }

    fn locate_data_root(&self) -> PathBuf {
        self.products_root.clone()
    }
}

#[test]
fn failed_cleanup_reports_the_committed_path() {
    let path = Path::new(".deleting-app-1-2");
    let result = cleanup(path, |_| {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    });
    assert!(matches!(result,Err(Error::Unusable{committed:true,path:p,..}) if p==path));
}

fn cleanup(path: &Path, remove: impl FnOnce(&Path) -> io::Result<()>) -> Result<(), Error> {
    remove(path).map_err(|e| Error::Unusable {
        path: path.to_owned(),
        kind: e.kind(),
        detail: e.to_string(),
        committed: true,
    })
}

/// Distinguish concurrent requests and later reuse of the process id.
fn unique_suffix() -> String {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    )
}

fn record_bytes(path: &Path) -> Result<&[u8], Error> {
    path.to_str().map(str::as_bytes).ok_or_else(|| {
        Error::unusable(
            path,
            &io::Error::new(io::ErrorKind::InvalidInput, "workspace paths must be UTF-8"),
        )
    })
}

fn create_private_dir(path: &Path, recursive: bool) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(recursive);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// The file system's answers about directories.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsDirectories;

impl Directories for FsDirectories {
    fn resolve(&self, path: &Path) -> Result<PathBuf, Error> {
        match fs::canonicalize(path) {
            Ok(real) => {
                record_bytes(&real)?;
                let metadata = fs::metadata(&real).map_err(|e| Error::unusable(path, &e))?;
                if metadata.is_dir() {
                    Ok(real)
                } else {
                    Err(Error::NoSuchDirectory(path.to_path_buf()))
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                Err(Error::NoSuchDirectory(path.to_path_buf()))
            }
            Err(e) => Err(Error::unusable(path, &e)),
        }
    }

    fn state(&self, dir: &Path) -> poet_workspace::DirectoryState {
        use poet_workspace::DirectoryState;
        match fs::metadata(dir) {
            Ok(info) if info.is_dir() => DirectoryState::Present,
            Ok(_) => DirectoryState::Missing,
            Err(e) => match e.kind() {
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => DirectoryState::Missing,
                io::ErrorKind::PermissionDenied => DirectoryState::Inaccessible,
                _ => DirectoryState::Unknown,
            },
        }
    }

    fn exists(&self, dir: &Path) -> bool {
        dir.is_dir()
    }

    fn is_repository_root(&self, dir: &Path) -> bool {
        dir.join(".git").exists()
    }
}

/// Where the program runs: the home directory, its real path, and the real path of the working
/// directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The home directory, as the system gives it. The workspaces are kept below it.
    pub home: PathBuf,
    /// The real path of the home directory, with links followed.
    pub real_home: PathBuf,
    /// The real path of the working directory.
    pub working_dir: PathBuf,
}

/// Where the program runs, read from the environment. The home directory is the user's home on every
/// system, as the standard library finds it.
pub fn here() -> Result<Place, Error> {
    let home = std::env::home_dir().ok_or(Error::NoHome)?;
    let real_home = fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let working_dir = std::env::current_dir()
        .and_then(fs::canonicalize)
        .map_err(|e| Error::unusable(".", &e))?;
    Ok(Place {
        home,
        real_home,
        working_dir,
    })
}

/// The workspaces of the home directory of `place`, on the file system.
pub fn workroom(place: &Place) -> Workroom<FsRegistry, FsDirectories> {
    workroom_with(place, FsRegistry::for_home(&place.home))
}

/// Composes `place` with an explicit file-system `registry`, for callers choosing their own root.
pub fn workroom_with(place: &Place, registry: FsRegistry) -> Workroom<FsRegistry, FsDirectories> {
    Workroom::new(registry, FsDirectories, place.real_home.clone())
}
