//! [`Workspaces`]: every rule about workspaces, over the two ports.

use std::path::{Path, PathBuf};

use crate::{Directories, Error, Name, Product, Registry, Workspace};

/// An edit to one registration.
#[derive(Clone, Copy)]
pub enum Change<'a> {
    /// New main directory and permission to nest.
    Move(&'a Path, bool),
    /// New workspace name.
    Rename(&'a str),
    /// Remove registration and data.
    Delete,
}

/// Full effects of a validated edit.
pub struct Review {
    /// Current registration.
    pub before: Details,
    /// Proposed registration, absent for deletion.
    pub after: Option<Details>,
}

/// Keep this value alive while using the selected product data.
#[derive(Debug)]
pub struct Opened<H> {
    /// Registration at acquisition time. Its main directory may subsequently move.
    pub workspace: Workspace,
    /// Product data protected by the hold.
    pub data_dir: PathBuf,
    /// Prevents rename and deletion until dropped.
    pub hold: H,
}

/// A workspace with what a caller shows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    /// The workspace.
    pub workspace: Workspace,
    /// Its workspace folder, which holds the data of every product.
    pub folder: PathBuf,
    /// Whether its main directory still exists.
    pub dir_exists: bool,
    /// The result of checking the main directory.
    pub state: crate::DirectoryState,
}

/// What [`Workspaces::rename`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renamed {
    /// The name the workspace had.
    pub old: Name,
    /// The workspace under its new name.
    pub details: Details,
}

/// The workspace that [`Workspaces::propose`] offers for a directory: what a caller shows the user,
/// or creates as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// The real path of the directory it was proposed from.
    pub start: PathBuf,
    /// The main directory proposed: the nearest repository root above `start`, or `start`.
    pub main_dir: PathBuf,
    /// A name for `main_dir` that no workspace has.
    pub name: Name,
}

/// What [`Workspaces::locate_or_create`] found or made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// The workspace.
    pub details: Details,
    /// Whether this call created it.
    pub created: bool,
}

/// How many times [`Workspaces::locate_or_create`] tries again after another process created a
/// workspace between its look and its create. Each try is one look and one create, so it is
/// bounded.
const CREATE_TRIES: usize = 3;

/// The workspaces, and every rule for them. It is built from a [`Registry`], [`Directories`], and
/// the real path of the home directory, which is never proposed as a main directory.
pub struct Workspaces<R, D> {
    registry: R,
    directories: D,
    home: PathBuf,
}

impl<R: Registry, D: Directories> Workspaces<R, D> {
    /// The workspaces of `registry`, with `directories` for the file system and `home`, the real path
    /// of the home directory.
    pub fn new(registry: R, directories: D, home: PathBuf) -> Self {
        Workspaces {
            registry,
            directories,
            home,
        }
    }

    /// The main directory to propose for a workspace started from `start`: the nearest directory,
    /// from `start` upwards, that is the root of a repository. The home directory is never proposed,
    /// so a repository kept in the home directory does not claim every folder below it. With no
    /// repository on the way, it is `start` itself.
    pub fn find_main_dir(&self, start: &Path) -> Result<PathBuf, Error> {
        let start = self.directories.resolve(start)?;
        for dir in start.ancestors() {
            if dir == self.home {
                break;
            }
            if self.directories.is_repository_root(dir) {
                return Ok(dir.to_path_buf());
            }
        }
        Ok(start)
    }

    /// A name for a workspace whose main directory is `dir`, that no workspace has: the directory's
    /// name made safe, or with `-2`, `-3` and so on added when that is taken. `dir` is resolved
    /// first, so `.` or a link is named after the folder it points to.
    pub fn suggest(&self, dir: &Path) -> Result<Name, Error> {
        let dir = self.directories.resolve(dir)?;
        self.suggest_name(
            &dir.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
    }

    /// A name made from `base`, as from a folder's name, that no workspace has: `base` made safe,
    /// or with `-2`, `-3` and so on added when that is taken (ADR bnsa). It reads no folder. For a
    /// product that makes the base itself.
    pub fn suggest_name(&self, base: &str) -> Result<Name, Error> {
        let base = Name::from_dir_name(base);
        let existing = self.registry.list()?;
        // Each workspace takes at most one candidate, and a few more allow for folders left by a
        // crash, so the search is bounded.
        let candidates = existing.len() + 100;
        for n in 1..=candidates {
            let candidate = if n == 1 {
                Some(base.clone())
            } else {
                base.numbered(n)
            };
            if let Some(candidate) = candidate {
                if !self.is_used(&existing, &candidate, None)? {
                    return Ok(candidate);
                }
            }
        }
        Err(Error::NameTaken(base.to_string()))
    }

    /// The workspace to offer for a directory with none: the main directory [`Workspaces::find_main_dir`]
    /// gives from `start`, and a free name for it. It changes nothing.
    pub fn propose(&self, start: &Path) -> Result<Proposal, Error> {
        let start = self.directories.resolve(start)?;
        let main_dir = self.find_main_dir(&start)?;
        self.refuse_if_never_main(&main_dir)?;
        let name = self.suggest(&main_dir)?;
        Ok(Proposal {
            start,
            main_dir,
            name,
        })
    }

    /// Reuse an exact registration or create it without nesting. An existing ancestor
    /// requires the caller to choose nested creation explicitly through [Self::create].
    pub fn ensure_exact(&self, start: &Path) -> Result<Located, Error> {
        let dir = self.directories.resolve(start)?;
        self.refuse_if_never_main(&dir)?;
        let mut last = Error::NoWorkspace;
        for _ in 0..CREATE_TRIES {
            match self.locate(&dir) {
                Ok(found) if found.dir == dir => {
                    return Ok(Located {
                        details: self.details(found),
                        created: false,
                    })
                }
                Ok(found) => {
                    return Err(Error::InsideWorkspace {
                        workspace: found.name,
                        dir: found.dir,
                    })
                }
                Err(Error::NoWorkspace) => {}
                Err(other) => return Err(other),
            }
            let name = self.suggest(&dir)?;
            match self.create(name.as_str(), &dir, false) {
                Ok(details) => {
                    return Ok(Located {
                        details,
                        created: true,
                    })
                }
                Err(error @ (Error::NameTaken(_) | Error::DirectoryTaken { .. })) => last = error,
                Err(other) => return Err(other),
            }
        }
        Err(last)
    }

    /// The workspace `start` belongs to, as [`Workspaces::locate`] finds it; when there is none, the
    /// one [`Workspaces::propose`] offers, created under every rule of [`Workspaces::create`] and not
    /// nested. When another process creates a workspace for the same directory, or takes the name,
    /// between the look and the create, the look is made again, a bounded number of times.
    pub fn locate_or_create(&self, start: &Path) -> Result<Located, Error> {
        let mut last = Error::NoWorkspace;
        for _ in 0..CREATE_TRIES {
            match self.locate(start) {
                Ok(workspace) => {
                    return Ok(Located {
                        details: self.details(workspace),
                        created: false,
                    })
                }
                Err(Error::NoWorkspace) => {}
                Err(other) => return Err(other),
            }
            let proposal = self.propose(start)?;
            match self.create(proposal.name.as_str(), &proposal.main_dir, false) {
                Ok(details) => {
                    return Ok(Located {
                        details,
                        created: true,
                    })
                }
                Err(error @ (Error::NameTaken(_) | Error::DirectoryTaken { .. })) => last = error,
                Err(other) => return Err(other),
            }
        }
        Err(last)
    }

    /// Creates a workspace named `name` for the main directory `dir`. The name must be valid and not
    /// taken, whatever its letter case. A directory has one workspace, and, unless `nested`, is not
    /// inside another one. The root of the file system, the home directory and the folder of the
    /// products' data are refused. A refusal changes nothing.
    pub fn create(&self, name: &str, dir: &Path, nested: bool) -> Result<Details, Error> {
        let name = Name::parse(name)?;
        let dir = self.directories.resolve(dir)?;
        self.refuse_if_never_main(&dir)?;
        let _change = self.registry.begin_change()?;
        let existing = match self.registry.list() {
            Ok(existing) => existing,
            Err(_) if self.registry.is_claimed(&name)? => {
                return Err(Error::NameTaken(name.to_string()))
            }
            Err(error) => return Err(error),
        };
        check_directory(&existing, &dir, nested, None)?;
        if self.is_used(&existing, &name, None)? {
            return Err(Error::NameTaken(name.to_string()));
        }
        let workspace = Workspace { name, dir };
        self.registry.create(&workspace)?;
        Ok(self.details(workspace))
    }

    /// The workspace that `dir` belongs to: the one whose main directory is `dir`, or the nearest one
    /// above it. [`Error::NoWorkspace`] when there is none.
    pub fn locate(&self, dir: &Path) -> Result<Workspace, Error> {
        let dir = self.directories.resolve(dir)?;
        let existing = self.registry.list()?;
        for above in dir.ancestors() {
            if let Some(found) = existing.iter().find(|w| w.dir == above) {
                return Ok(found.clone());
            }
        }
        Err(Error::NoWorkspace)
    }

    /// Every workspace, sorted by name.
    pub fn list(&self) -> Result<Vec<Details>, Error> {
        Ok(self.inspect()?.0)
    }

    /// Return healthy registrations and isolated failures. Never use partial results for mutation.
    pub fn inspect(&self) -> Result<(Vec<Details>, Vec<crate::RecordIssue>), Error> {
        let inventory = self.registry.inspect()?;
        Ok((
            inventory
                .entries
                .into_iter()
                .map(|w| self.details(w))
                .collect(),
            inventory.issues,
        ))
    }

    /// The workspace with this name, matched whatever its letter case.
    pub fn show(&self, name: &str) -> Result<Details, Error> {
        let inventory = self.registry.inspect()?;
        if let Some(issue) = inventory.issues.into_iter().find(|i| i.name.matches(name)) {
            return Err(issue.error);
        }
        Ok(self.details(named(inventory.entries, name)?))
    }

    /// Points a workspace at another main directory. Its data and its name stay. The rules of
    /// [`Workspaces::create`] apply to the directory, except that the workspace's own is allowed.
    pub fn move_to(&self, name: &str, dir: &Path, nested: bool) -> Result<Details, Error> {
        self.apply(name, Change::Move(dir, nested), |_| Ok(()))
    }

    /// Rename a workspace and its product data unless a product holds it.
    pub fn rename(&self, old: &str, new: &str) -> Result<Renamed, Error> {
        let mut original = Name::parse(old)?;
        let details = self.apply(old, Change::Rename(new), |review| {
            original = review.before.workspace.name.clone();
            Ok(())
        })?;
        Ok(Renamed {
            old: original,
            details,
        })
    }

    /// Delete the workspace data, preserving project files.
    pub fn delete(&self, name: &str) -> Result<Details, Error> {
        self.apply(name, Change::Delete, |_| Ok(()))
    }

    /// Validate a proposed change without creating locks or changing the registry.
    pub fn preview(&self, name: &str, change: Change<'_>) -> Result<Review, Error> {
        let existing = self.registry.list()?;
        let found = named(existing.clone(), name)?;
        let after = match change {
            Change::Move(dir, nested) => {
                let dir = self.directories.resolve(dir)?;
                if found.dir != dir {
                    self.refuse_if_never_main(&dir)?;
                    check_directory(&existing, &dir, nested, Some(&found.name))?;
                }
                Some(self.details(Workspace {
                    name: found.name.clone(),
                    dir,
                }))
            }
            Change::Rename(new) => {
                let new = Name::parse(new)?;
                if self.is_used(&existing, &new, Some(&found.name))? {
                    return Err(Error::NameTaken(new.to_string()));
                }
                self.refuse_if_held(&found.name)?;
                Some(self.details(Workspace {
                    name: new,
                    dir: found.dir.clone(),
                }))
            }
            Change::Delete => {
                self.refuse_if_held(&found.name)?;
                None
            }
        };
        Ok(Review {
            before: self.details(found),
            after,
        })
    }

    /// Validate again under the registry lock and publish only if the caller accepts.
    /// The callback must not prompt or take another registry lock.
    pub fn apply(
        &self,
        name: &str,
        change: Change<'_>,
        accept: impl FnOnce(&Review) -> Result<(), Error>,
    ) -> Result<Details, Error> {
        let _change = self.registry.begin_change()?;
        let review = self.preview(name, change)?;
        accept(&review)?;
        let old = &review.before.workspace;
        if let Some(after) = review.after {
            match change {
                Change::Rename(_) => self.registry.rename(&old.name, &after.workspace.name)?,
                Change::Move(..) if old.dir != after.workspace.dir => {
                    self.registry.set_dir(&after.workspace)?
                }
                _ => {}
            }
            Ok(after)
        } else {
            self.registry.remove(&old.name)?;
            Ok(review.before)
        }
    }

    /// Holds a workspace for a product while it works in it, until what this returns is dropped or
    /// the process ends. A held workspace is not renamed or deleted. The product's data directory is
    /// made if it does not exist.
    pub fn hold(&self, name: &Name, product: &Product) -> Result<R::Hold, Error> {
        self.registry.hold(name, product)
    }

    /// The data directory of a product in a workspace, made, for its owner only, when it is first
    /// asked for.
    pub fn data_dir(&self, name: &Name, product: &Product) -> Result<PathBuf, Error> {
        let _change = self.registry.begin_change()?;
        self.registry.open_data_dir(name, product)
    }

    /// Locate an existing registration and acquire its product data under one registry lock.
    /// Reopen by directory after releasing a hold, since the name may have changed.
    pub fn open(&self, dir: &Path, product: &Product) -> Result<Opened<R::Hold>, Error> {
        let _change = self.registry.begin_change()?;
        let workspace = self.locate(dir)?;
        let hold = self.registry.hold_in_change(&workspace.name, product)?;
        let data_dir = self.registry.open_data_dir(&workspace.name, product)?;
        Ok(Opened {
            workspace,
            data_dir,
            hold,
        })
    }

    fn details(&self, workspace: Workspace) -> Details {
        let state = self.directories.state(&workspace.dir);
        Details {
            folder: self.registry.locate_folder(&workspace.name),
            dir_exists: state == crate::DirectoryState::Present,
            state,
            workspace,
        }
    }

    /// Refuses a directory that is never a main directory: the root of the file system, the home
    /// directory, or one inside the folder of the products' data.
    fn refuse_if_never_main(&self, dir: &Path) -> Result<(), Error> {
        let data_root = self.registry.locate_data_root();
        // The data root may be reached through a link, as the home directory may be.
        let data_root = self.directories.resolve(&data_root).unwrap_or(data_root);
        if dir.parent().is_none() || dir == self.home || dir.starts_with(&data_root) {
            return Err(Error::RefusedDirectory(dir.to_path_buf()));
        }
        Ok(())
    }

    fn refuse_if_held(&self, name: &Name) -> Result<(), Error> {
        match self.registry.find_holder(name)? {
            Some(product) => Err(Error::InUse {
                workspace: name.clone(),
                product,
            }),
            None => Ok(()),
        }
    }

    /// Whether a name is used by another workspace, whatever its letter case, or claimed by something
    /// that is not a workspace. `except` is a workspace that may keep, or change the case of, its own
    /// name.
    fn is_used(
        &self,
        existing: &[Workspace],
        name: &Name,
        except: Option<&Name>,
    ) -> Result<bool, Error> {
        let others = existing
            .iter()
            .filter(|w| Some(&w.name) != except)
            .any(|w| w.name.matches(name.as_str()));
        let own_name = except.is_some_and(|old| old.matches(name.as_str()));
        Ok(others || (!own_name && self.registry.is_claimed(name)?))
    }
}

/// The workspace with this name, whatever its letter case.
fn named(existing: Vec<Workspace>, name: &str) -> Result<Workspace, Error> {
    existing
        .into_iter()
        .find(|w| w.name.matches(name))
        .ok_or_else(|| Error::NoSuchWorkspace(name.to_string()))
}

/// Checks a main directory against the other workspaces: it is not one's main directory, and unless
/// `nested` it is not inside one's. `except` is a workspace that is being moved.
fn check_directory(
    existing: &[Workspace],
    dir: &Path,
    nested: bool,
    except: Option<&Name>,
) -> Result<(), Error> {
    let others = || existing.iter().filter(|w| Some(&w.name) != except);
    if let Some(owner) = others().find(|w| w.dir == dir) {
        return Err(Error::DirectoryTaken {
            dir: dir.to_path_buf(),
            workspace: owner.name.clone(),
        });
    }
    if !nested {
        for above in dir.ancestors().skip(1) {
            if let Some(owner) = others().find(|w| w.dir == above) {
                return Err(Error::InsideWorkspace {
                    workspace: owner.name.clone(),
                    dir: owner.dir.clone(),
                });
            }
        }
    }
    Ok(())
}
