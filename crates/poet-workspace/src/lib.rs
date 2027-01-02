//! Workspaces. A workspace has a unique name and one main directory, and every product keeps its
//! data for it in a folder of its own inside the workspace folder. This crate is the core: the names
//! and their rules, the two ports it needs from outside ([`Registry`] and [`Directories`]), and
//! [`Workspaces`], which makes every decision. It depends on nothing. The decisions are in ADR bnsa.

// Every public item is documented: a product that depends on poet-workspace reads this API in rustdoc.
#![warn(missing_docs)]

mod error;
mod name;
mod port;
mod workspaces;

pub use error::Error;
pub use name::{Name, Product, MAX_NAME_LEN, RECORD_FOLDER};
pub use port::{Directories, DirectoryState, Inventory, RecordIssue, Registry};
pub use workspaces::{Change, Details, Located, Opened, Proposal, Renamed, Review, Workspaces};

use std::path::PathBuf;

/// One workspace: its name, and its main directory as a real path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// The workspace's name.
    pub name: Name,
    /// The real path of its main directory.
    pub dir: PathBuf,
}
