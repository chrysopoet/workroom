//! Read-only inspection. Hold an existing registry lock while classifying staging files.
use crate::{registry, Answer, CliError};
use poet_workspace::{Error, Registry, RECORD_FOLDER};
use poet_workspace_fs::FsRegistry;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, File, TryLockError},
    io,
    path::Path,
};

struct Finding {
    code: &'static str,
    path: String,
    action: String,
}

#[derive(Default)]
struct Report(Vec<Finding>);
impl Report {
    fn add(&mut self, code: &'static str, path: &Path, action: &str) {
        self.0.push(Finding {
            code,
            path: path.display().to_string(),
            action: action.to_string(),
        });
    }
    fn mode(&mut self, path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if fs::symlink_metadata(path)
                .is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o777 != 0o700)
            {
                self.add(
                    "mode",
                    path,
                    "Check ownership and restore private directory mode 0700.",
                );
            }
        }
        #[cfg(not(unix))]
        let _ = path;
    }
    fn finish(mut self, count: usize) -> Answer {
        self.0.sort_by(|a, b| a.path.cmp(&b.path));
        let mut text = format!("{count} registrations, {} findings\n", self.0.len());
        for finding in &self.0 {
            let _ = writeln!(text, "{} {} {}", finding.code, finding.path, finding.action);
        }
        let findings: Vec<Value> = self
            .0
            .into_iter()
            .map(|f| json!({"code": f.code, "path": f.path, "action": f.action}))
            .collect();
        Answer {
            text,
            json: json!({"registrations": count, "count": findings.len(), "findings": findings}),
        }
    }
    fn scan(&mut self, registry: &FsRegistry) -> Result<usize, Error> {
        let root = registry.root();
        self.mode(root);
        let mut names = BTreeMap::new();
        let mut dirs = BTreeMap::new();
        let inventory = registry.inspect()?;
        for entry in inventory.entries.iter() {
            let folder = registry.locate_folder(&entry.name);
            self.mode(&folder);
            let record = folder.join(RECORD_FOLDER);
            self.mode(&record);
            if !entry.dir.is_dir() {
                self.add(
                    "unavailable_root",
                    &entry.dir,
                    &format!("Restore access or move registration {}.", entry.name),
                );
            }
            let key = entry
                .dir
                .canonicalize()
                .unwrap_or_else(|_| entry.dir.clone());
            if let Some(other) = dirs.insert(key, &entry.name) {
                self.add(
                    "duplicate",
                    &folder,
                    &format!(
                        "Compare roots with {other} and correct the conflicting registration."
                    ),
                );
            }
            for item in fs::read_dir(&record).map_err(|e| Error::unusable(&record, &e))? {
                let item = item.map_err(|e| Error::unusable(&record, &e))?;
                if item
                    .file_name()
                    .to_string_lossy()
                    .starts_with("workspace.pending-")
                {
                    self.add(
                        "pending",
                        &item.path(),
                        "Check the published record before quarantining this move.",
                    );
                }
            }
        }
        for issue in inventory.issues {
            let folder = registry.locate_folder(&issue.name);
            if matches!(fs::symlink_metadata(folder.join(RECORD_FOLDER)),Err(e) if e.kind()==io::ErrorKind::NotFound)
            {
                self.add(
                    "occupied",
                    &folder,
                    "Inspect the existing folder and choose another name.",
                );
            } else {
                self.add(
                    "record",
                    &folder,
                    &format!("Restore the record from backup. {}", issue.error),
                );
            }
        }
        for item in fs::read_dir(root).map_err(|e| Error::unusable(root, &e))? {
            let item = item.map_err(|e| Error::unusable(root, &e))?;
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with(".deleting-") {
                self.add(
                    "cleanup_pending",
                    &item.path(),
                    "Verify the exact leftover and quarantine it. Never retry by name.",
                );
            } else if name.starts_with(".pending-") {
                self.add(
                    "pending",
                    &item.path(),
                    "Inspect this staged registration before quarantine.",
                );
            } else if name != ".registry.lock" {
                if let Some(other) = names.insert(name.to_ascii_lowercase(), name.clone()) {
                    self.add(
                        "case_conflict",
                        &item.path(),
                        &format!("Resolve the case collision with {other} after backup."),
                    );
                }
                if poet_workspace::Name::parse(&name).is_err() {
                    self.add(
                        "occupied",
                        &item.path(),
                        "Check this unrecognized entry before relocating it.",
                    );
                }
            }
        }
        Ok(inventory.entries.len())
    }
}

pub fn run() -> Result<Answer, CliError> {
    let place = poet_workspace_fs::here()?;
    let registry = registry(&place)?;
    let root = registry.root();
    let mut report = Report::default();
    let path = root.join(".registry.lock");
    let _guard = match File::open(&path) {
        Ok(file) => match file.try_lock_shared() {
            Ok(()) => Some(file),
            Err(TryLockError::WouldBlock) => {
                report.add(
                    "busy",
                    &path,
                    "Registry change in progress. Retry after it completes.",
                );
                return Ok(report.finish(0));
            }
            Err(TryLockError::Error(e)) => return Err(Error::unusable(path, &e).into()),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(Error::unusable(path, &e).into()),
    };
    if !root.try_exists()? {
        report.add("absent", root, "Use ensure for the first registration.");
        return Ok(report.finish(0));
    }
    let count = report.scan(&registry)?;
    Ok(report.finish(count))
}
