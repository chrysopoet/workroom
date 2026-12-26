use super::{unique_suffix, FsRegistry};
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use workroom::{Name, Registry, Workspace};

/// A private, process-local source reference. It contains no file contents or grants.
/// Resolve against the workspace selected independently by the caller.
#[derive(Clone)]
pub struct Evidence {
    registry: PathBuf,
    generation: String,
    root: PathBuf,
    relative: PathBuf,
}

fn refused() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

impl FsRegistry {
    // Called with the registry lock. A rename carries the marker with the record.
    fn generation(&self, name: &Name, create: bool) -> io::Result<String> {
        let marker = self.record(name).with_file_name("generation");
        if create && !marker.try_exists()? {
            fs::File::create_new(&marker)?.write_all(unique_suffix().as_bytes())?;
        }
        if !fs::symlink_metadata(&marker)?.is_file() {
            return Err(refused());
        }
        let value = fs::read_to_string(marker)?;
        if value.is_empty() {
            return Err(refused());
        }
        Ok(value)
    }

    fn source(&self, name: &Name, relative: &Path) -> io::Result<Workspace> {
        if relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(refused());
        }
        let entries = self.list().map_err(io::Error::other)?;
        let owner = entries
            .iter()
            .find(|w| w.name == *name)
            .ok_or_else(refused)?;
        let file = owner.dir.join(relative);
        if file.canonicalize()? != file
            || !file.is_file()
            || entries
                .iter()
                .any(|w| w != owner && w.dir.starts_with(&owner.dir) && file.starts_with(&w.dir))
        {
            return Err(refused());
        }
        Ok(owner.clone())
    }

    /// Bind an existing regular file to its nearest workspace. No source is copied.
    /// As with the registry, callers must trust local writers during filesystem operations.
    pub fn evidence(&self, name: &Name, relative: &Path) -> io::Result<Evidence> {
        let _lock = self.begin_change().map_err(io::Error::other)?;
        let owner = self.source(name, relative)?;
        Ok(Evidence {
            registry: self.root().canonicalize()?,
            generation: self.generation(name, true)?,
            root: owner.dir,
            relative: relative.to_owned(),
        })
    }

    /// Read current bytes only while the original registration and root still match.
    pub fn read_evidence(&self, name: &Name, evidence: &Evidence) -> io::Result<Vec<u8>> {
        let _lock = self.begin_change().map_err(io::Error::other)?;
        if self.root().canonicalize()? != evidence.registry
            || self.generation(name, false)? != evidence.generation
            || self.source(name, &evidence.relative)?.dir != evidence.root
        {
            return Err(refused());
        }
        fs::read(evidence.root.join(&evidence.relative))
    }
}
