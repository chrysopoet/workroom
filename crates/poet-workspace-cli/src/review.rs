//! Bind consent to a registration and its visible product folders.
use crate::{output, Answer, CliError, Store};
use poet_workspace::{Change, Error, Renamed, Review};
use serde_json::{json, Value};
use std::{
    fmt::Write as _,
    fs,
    io::{self, Write},
    path::PathBuf,
};

#[derive(clap::Args)]
pub struct Options {
    /// Validate and describe the change without applying it.
    #[arg(long, conflicts_with = "expect")]
    dry_run: bool,
    /// Require the saved JSON dry run to match before committing.
    #[arg(long, value_name = "FILE")]
    expect: Option<PathBuf>,
}

#[derive(PartialEq, Eq)]
struct Preview {
    operation: &'static str,
    effect: &'static str,
    record: String,
    products: Vec<String>,
    name: String,
    root: PathBuf,
    folder: PathBuf,
    new_name: Option<String>,
    new_root: Option<PathBuf>,
    new_folder: Option<PathBuf>,
}

impl Preview {
    fn to_json(&self) -> Value {
        json!({
            "operation": self.operation,
            "effect": self.effect,
            "record": self.record,
            "products": self.products,
            "name": self.name,
            "root": self.root,
            "folder": self.folder,
            "new_name": self.new_name,
            "new_root": self.new_root,
            "new_folder": self.new_folder,
        })
    }

    fn to_text(&self) -> String {
        let products = if self.products.is_empty() {
            "none".to_string()
        } else {
            self.products.join(", ")
        };
        let mut text = format!(
            "{} {}\n{}\nProject files kept at {}\nData folder: {}\nProducts: {products}\n",
            self.operation,
            self.name,
            self.effect,
            self.root.display(),
            self.folder.display(),
        );
        if let (Some(new_name), Some(new_root), Some(new_folder)) =
            (&self.new_name, &self.new_root, &self.new_folder)
        {
            let _ = write!(
                text,
                "Proposed name: {new_name}\nProposed root: {}\nProposed data folder: {}\n",
                new_root.display(),
                new_folder.display(),
            );
        }
        text
    }
}

fn describe(review: &Review, change: Change<'_>) -> Result<Preview, Error> {
    let before = &review.before;
    let folder = &before.folder;
    let record = folder
        .join(poet_workspace::RECORD_FOLDER)
        .join(poet_workspace_fs::RECORD_FILE);
    let meta = fs::metadata(&record).map_err(|e| Error::unusable(&record, &e))?;
    let stamp = format!("{:?}/{:?}", meta.created().ok(), meta.modified().ok());
    #[cfg(unix)]
    let stamp = {
        use std::os::unix::fs::MetadataExt;
        format!("{stamp}/{}/{}", meta.dev(), meta.ino())
    };
    let products = poet_workspace_fs::product_folders(folder)?;
    let (operation, effect) = match change {
        Change::Move(..) => (
            "move",
            "Change registration only. Keep project files and data in place.",
        ),
        Change::Rename(_) => ("rename", "Rename the data folder. Preserve project files."),
        Change::Delete => (
            "delete",
            "Remove the entire data folder. Preserve project files.",
        ),
    };
    Ok(Preview {
        operation,
        effect,
        record: stamp,
        products,
        name: before.workspace.name.to_string(),
        root: before.workspace.dir.clone(),
        folder: folder.clone(),
        new_name: review.after.as_ref().map(|d| d.workspace.name.to_string()),
        new_root: review.after.as_ref().map(|d| d.workspace.dir.clone()),
        new_folder: review.after.as_ref().map(|d| d.folder.clone()),
    })
}

pub fn run(
    workspaces: &Store,
    name: &str,
    change: Change<'_>,
    options: Options,
    confirm: bool,
    prompt: bool,
) -> Result<Answer, CliError> {
    let review = workspaces.preview(name, change)?;
    let preview = describe(&review, change)?;
    let json = preview.to_json();
    let text = preview.to_text();
    if options.dry_run {
        return Ok(Answer { text, json });
    }
    let stale =
        || CliError::Usage("workspace changed. Review a new --dry-run before retrying".into());
    if let Some(file) = options.expect {
        let saved = fs::read(&file).map_err(|e| Error::unusable(file, &e))?;
        if serde_json::from_slice::<Value>(&saved).ok().as_ref() != Some(&json) {
            return Err(stale());
        }
    }
    let old = review.before.workspace.name;
    if confirm {
        if !prompt {
            return Err(CliError::NoTerminal("--yes"));
        }
        io::stderr().write_all(text.as_bytes())?;
        if !poet_workspace_prompt::confirm_deletion(
            &mut io::stdin().lock(),
            &mut io::stderr(),
            old.as_str(),
            &review.before.folder,
        )? {
            return Err(Error::NotConfirmed(old).into());
        }
    }
    let mut changed = false;
    let result = workspaces.apply(name, change, |current| {
        if describe(current, change)? != preview {
            changed = true;
            return Err(Error::NotConfirmed(current.before.workspace.name.clone()));
        }
        Ok(())
    });
    if changed {
        return Err(stale());
    }
    let details = result?;
    Ok(match change {
        Change::Move(..) => output::moved(&details),
        Change::Rename(_) => output::renamed(&Renamed { old, details }),
        Change::Delete => output::deleted(&details),
    })
}
