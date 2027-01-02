use super::{unique_suffix, FsRegistry};
use poet_workspace::{Name, Product, Registry, Workspace};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

/// A private, process-local source reference. It contains no file contents or grants.
/// Resolve against the workspace selected independently by the caller.
#[derive(Clone)]
pub struct Evidence {
    registry: PathBuf,
    generation: String,
    root: PathBuf,
    directory: [u8; 16],
    relative: PathBuf,
}

// A directory can be replaced without editing the registration.
fn directory_id(path: &Path) -> io::Result<[u8; 16]> {
    let metadata = fs::metadata(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(((u128::from(metadata.dev()) << 64) | u128::from(metadata.ino())).to_le_bytes())
    }
    #[cfg(not(unix))]
    {
        let created = metadata
            .created()?
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?;
        Ok(created.as_nanos().to_le_bytes())
    }
}

fn refused() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

impl FsRegistry {
    /// Record a local bundle as a fixed-size commitment to the ordered inputs.
    /// Keep this value private. It grants no access and contains no recovery paths.
    pub fn local_manifest(
        &self,
        name: &Name,
        layers: &[Evidence],
        assets: &[&[u8]],
    ) -> io::Result<[u8; 32]> {
        self.bundle(name, layers, assets).map(|(id, _)| id)
    }

    /// Supply fresh layer references and asset bytes. Return exactly the private
    /// bytes verified against the saved manifest, avoiding a second read.
    pub fn replay_local(
        &self,
        name: &Name,
        manifest: &[u8; 32],
        layers: &[Evidence],
        assets: &[&[u8]],
    ) -> io::Result<Vec<Vec<u8>>> {
        let (id, bytes) = self.bundle(name, layers, assets)?;
        if &id != manifest {
            return Err(refused());
        }
        Ok(bytes)
    }

    fn bundle(
        &self,
        name: &Name,
        layers: &[Evidence],
        assets: &[&[u8]],
    ) -> io::Result<([u8; 32], Vec<Vec<u8>>)> {
        let owner = layers.first().ok_or_else(refused)?;
        let _hold = self
            .hold(name, &Product::parse("evidence").map_err(io::Error::other)?)
            .map_err(io::Error::other)?;
        let mut hash = Sha256::new();
        hash.update(b"poet-workspace/local/1");
        hash.update(Sha256::digest(
            owner.registry.as_os_str().as_encoded_bytes(),
        ));
        hash.update(Sha256::digest(&owner.generation));
        hash.update(owner.directory);
        hash.update(Sha256::digest(owner.root.as_os_str().as_encoded_bytes()));
        hash.update((layers.len() as u64).to_le_bytes());
        let mut contents = Vec::new();
        for layer in layers {
            let bytes = self.read_evidence(name, layer)?;
            hash.update(Sha256::digest(
                layer.relative.as_os_str().as_encoded_bytes(),
            ));
            hash.update(Sha256::digest(&bytes));
            contents.push(bytes);
        }
        for asset in assets {
            hash.update(Sha256::digest(asset));
        }
        Ok((hash.finalize().into(), contents))
    }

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
            directory: directory_id(&owner.dir)?,
            root: owner.dir,
            relative: relative.to_owned(),
        })
    }

    /// Validate under the registry lock and hold the workspace until the reader drops.
    /// Between reads a verified rename can carry the reference to the new name.
    pub fn open_evidence(&self, name: &Name, evidence: &Evidence) -> io::Result<impl Read + use<>> {
        let _lock = self.begin_change().map_err(io::Error::other)?;
        if self.root().canonicalize()? != evidence.registry
            || self.generation(name, false)? != evidence.generation
            || self.source(name, &evidence.relative)?.dir != evidence.root
            || directory_id(&evidence.root)? != evidence.directory
        {
            return Err(refused());
        }
        let product = Product::parse("evidence").map_err(io::Error::other)?;
        let hold = self
            .hold_in_change(name, &product)
            .map_err(io::Error::other)?;
        let file = fs::File::open(evidence.root.join(&evidence.relative))?;
        Ok(Reader { file, _hold: hold })
    }

    /// Read current bytes only while the original registration and root still match.
    pub fn read_evidence(&self, name: &Name, evidence: &Evidence) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.open_evidence(name, evidence)?
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

struct Reader {
    file: fs::File,
    _hold: super::FsHold,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}
