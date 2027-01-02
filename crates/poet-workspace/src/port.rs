//! What the core needs from outside: where workspaces are recorded, and what the file system says
//! about a directory. Each port is one adapter's job; the decisions stay in [`crate::Workspaces`].

use std::path::{Path, PathBuf};

use crate::{Error, Name, Product, Workspace};

/// Result of inspecting a main directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectoryState {
    /// A directory exists.
    Present,
    /// The directory is absent.
    Missing,
    /// Permission was denied.
    Inaccessible,
    /// Another error prevented inspection.
    Unknown,
}

/// A record excluded from inspection.
#[derive(Debug)]
pub struct RecordIssue {
    /// Registered or reserved name.
    pub name: Name,
    /// Failure with the record path.
    pub error: Error,
}

/// Independently readable records and the records that could not be loaded.
#[derive(Debug, Default)]
pub struct Inventory {
    /// Valid registrations.
    pub entries: Vec<Workspace>,
    /// Failed reads, by name.
    pub issues: Vec<RecordIssue>,
}

/// Where the workspaces are recorded. Every implementation passes the contract in
/// `poet-workspace-testkit`. It checks nothing a caller could get wrong: [`crate::Workspaces`] decides, and
/// calls a registry only with what it has checked.
pub trait Registry {
    /// What [`Registry::hold`] returns. The workspace is held until it is dropped.
    type Hold;

    /// Serialize checks and publication across all registry clients until the guard drops.
    /// Single-threaded registries may use the default. Call once before a change or acquisition.
    fn begin_change(&self) -> Result<impl Sized + '_, Error> {
        Ok(())
    }

    /// Every workspace, sorted by name.
    fn list(&self) -> Result<Vec<Workspace>, Error>;

    /// Partial results for inspection only. Ownership decisions require the complete list.
    fn inspect(&self) -> Result<Inventory, Error> {
        Ok(Inventory {
            entries: self.list()?,
            issues: Vec::new(),
        })
    }

    /// Whether something holds this name already, whatever its letter case, even if it is not a
    /// workspace, such as a folder left by a crash.
    fn is_claimed(&self, name: &Name) -> Result<bool, Error>;

    /// Records a new workspace, in one step: an interruption leaves it whole or not there. When the
    /// name is claimed by then, it is [`Error::NameTaken`] and nothing changes.
    fn create(&self, workspace: &Workspace) -> Result<(), Error>;

    /// Records another main directory for a workspace, in one step.
    fn set_dir(&self, workspace: &Workspace) -> Result<(), Error>;

    /// Gives a workspace another name, with the data of every product, in one step.
    fn rename(&self, old: &Name, new: &Name) -> Result<(), Error>;

    /// Removes a workspace and the data of every product. Never anything else.
    fn remove(&self, name: &Name) -> Result<(), Error>;

    /// The product that holds the workspace now, if any.
    fn find_holder(&self, name: &Name) -> Result<Option<String>, Error>;

    /// Holds the workspace for a product, until what it returns is dropped or the process ends.
    /// Several holds of one workspace exist at once. [`Error::NoSuchWorkspace`] when there is no
    /// such workspace.
    fn hold(&self, name: &Name, product: &Product) -> Result<Self::Hold, Error> {
        let _change = self.begin_change()?;
        self.hold_in_change(name, product)
    }

    /// Acquire a shared product lock while the caller owns the registry guard.
    fn hold_in_change(&self, name: &Name, product: &Product) -> Result<Self::Hold, Error>;

    /// The data directory of a product in a workspace, made when it does not exist yet.
    /// [`Error::NoSuchWorkspace`] when there is no such workspace.
    fn open_data_dir(&self, name: &Name, product: &Product) -> Result<PathBuf, Error>;

    /// Where the workspace folder of this name is, or would be.
    fn locate_folder(&self, name: &Name) -> PathBuf;

    /// The folder that holds the data of every product, the workspaces among it. No main directory
    /// is inside it, so a workspace never claims the data of another.
    fn locate_data_root(&self) -> PathBuf;
}

/// What the file system says about a directory.
pub trait Directories {
    /// The real path of a directory that exists, with every link followed. Anything else is
    /// [`Error::NoSuchDirectory`].
    fn resolve(&self, path: &Path) -> Result<PathBuf, Error>;

    /// Whether the directory exists.
    fn exists(&self, dir: &Path) -> bool;

    /// Distinguish an absent directory from a failed lookup.
    fn state(&self, dir: &Path) -> DirectoryState {
        if self.exists(dir) {
            DirectoryState::Present
        } else {
            DirectoryState::Missing
        }
    }

    /// Whether the directory is the root of a repository: it holds `.git`, a folder or a file.
    fn is_repository_root(&self, dir: &Path) -> bool;
}
