//! Why a workspace operation was refused or failed. Each case is one outcome a caller can act on;
//! the text is for people and says nothing of a command line.

use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::name::MAX_NAME_LEN;
use crate::Name;

/// Why a workspace operation was refused or failed.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The user's home directory cannot be found, so neither can the workspaces.
    NoHome,
    /// No workspace has the directory, or any directory above it, as its main directory.
    NoWorkspace,
    /// There is no workspace with this name.
    NoSuchWorkspace(String),
    /// Another workspace already has this name, whatever its letter case, or a folder holds it.
    NameTaken(String),
    /// The text cannot be a workspace name.
    InvalidName(String),
    /// The text cannot be a product name.
    InvalidProduct(String),
    /// The directory is already the main directory of a workspace.
    DirectoryTaken {
        /// The directory.
        dir: PathBuf,
        /// The workspace it belongs to.
        workspace: Name,
    },
    /// The directory is inside another workspace, and `nested` was not asked for.
    InsideWorkspace {
        /// The workspace it is inside.
        workspace: Name,
        /// That workspace's main directory.
        dir: PathBuf,
    },
    /// The path is not a directory that exists.
    NoSuchDirectory(PathBuf),
    /// The directory is never a main directory: it is the root of the file system, the home
    /// directory, or inside the folder that holds every product's data. A workspace there would claim
    /// every folder below it.
    RefusedDirectory(PathBuf),
    /// The user did not confirm deleting this workspace.
    NotConfirmed(Name),
    /// A running product holds the workspace, so it is not renamed or deleted.
    InUse {
        /// The workspace.
        workspace: Name,
        /// The product that holds it: the name of its folder in the workspace folder.
        product: String,
    },
    /// The workspaces' folders could not be read or written.
    Unusable {
        /// The path that could not be used.
        path: PathBuf,
        /// Deletion committed and only cleanup remains.
        committed: bool,
        /// What kind of failure it was.
        kind: io::ErrorKind,
        /// The system's words, for people.
        detail: String,
    },
}

impl Error {
    /// The error for a path that could not be read or written.
    pub fn unusable(path: impl Into<PathBuf>, error: &io::Error) -> Error {
        Error::Unusable {
            path: path.into(),
            committed: false,
            kind: error.kind(),
            detail: error.to_string(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHome => write!(f, "cannot find the home directory"),
            Self::NoWorkspace => write!(f, "there is no workspace for this directory"),
            Self::NoSuchWorkspace(name) => write!(f, "there is no workspace named '{name}'"),
            Self::NameTaken(name) => write!(f, "the workspace name '{name}' is already taken"),
            Self::InvalidName(name) => write!(
                f,
                "'{name}' is not a valid workspace name: use letters, digits, '_', '-' and '.', start with a letter or digit, do not end with '.', and use at most {MAX_NAME_LEN} characters"
            ),
            Self::InvalidProduct(name) => write!(f, "'{name}' is not a valid product name"),
            Self::DirectoryTaken { dir, workspace } => write!(
                f,
                "{} already has a workspace, named '{workspace}'",
                dir.display()
            ),
            Self::InsideWorkspace { workspace, dir } => write!(
                f,
                "this directory is inside the workspace '{workspace}' ({})",
                dir.display()
            ),
            Self::NoSuchDirectory(path) => {
                write!(f, "'{}' is not a directory that exists", path.display())
            }
            Self::RefusedDirectory(path) => write!(
                f,
                "'{}' cannot be the main directory of a workspace: it is the root of the file system, the home directory, or inside the folder of the products' data",
                path.display()
            ),
            Self::NotConfirmed(name) => {
                write!(f, "workspace '{name}' was not deleted: the name was not confirmed")
            }
            Self::InUse { workspace, product } => {
                write!(f, "workspace '{workspace}' is in use by {product}")
            }
            Self::Unusable{path,detail,committed:true,..}=>write!(f,"workspace removed, cleanup pending at {} ({detail}). Run poet-workspace doctor before recovery",path.display()),
            Self::Unusable { path, detail, .. } => {
                write!(f, "cannot use {}: {detail}", path.display())
            }
        }
    }
}

impl std::error::Error for Error {}
