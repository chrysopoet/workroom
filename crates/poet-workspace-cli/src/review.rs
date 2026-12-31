//! Bind consent to a registration and its visible product folders.
use crate::{output, Answer, CliError, Room};
use poet_workspace::{Change, Error, Renamed, Review};
use serde_json::{json, Value};
use std::{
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

fn describe(review: &Review, change: Change<'_>) -> Result<Value, Error> {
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
    let mut products = vec![];
    let fail = |e: io::Error| Error::unusable(folder, &e);
    for entry in fs::read_dir(folder).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        if entry.file_name() != poet_workspace::RECORD_FOLDER
            && entry.file_type().map_err(fail)?.is_dir()
        {
            products.push(
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| fail(io::Error::other("non-UTF-8 product name")))?,
            );
        }
    }
    products.sort();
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
    Ok(
        json!({"operation":operation,"effect":effect,"record":stamp,"products":products,
        "name":before.workspace.name.as_str(),"root":before.workspace.dir,"folder":folder,
        "new_name":review.after.as_ref().map(|d|d.workspace.name.as_str()),
        "new_root":review.after.as_ref().map(|d|&d.workspace.dir),
        "new_folder":review.after.as_ref().map(|d|&d.folder)}),
    )
}

pub fn run(
    room: &Room,
    name: &str,
    change: Change<'_>,
    options: Options,
    confirm: bool,
    prompt: bool,
) -> Result<Answer, CliError> {
    let review = room.preview(name, change)?;
    let json = describe(&review, change)?;
    let text = format!(
        "{} {}\n{}\nProject files kept at {}\nData folder: {}\nProducts: {}\n",
        json["operation"].as_str().unwrap_or_default(),
        json["name"],
        json["effect"].as_str().unwrap_or_default(),
        json["root"],
        json["folder"],
        json["products"]
    );
    let text = if review.after.is_some() {
        format!(
            "{text}Proposed name: {}\nProposed root: {}\nProposed data folder: {}\n",
            json["new_name"], json["new_root"], json["new_folder"]
        )
    } else {
        text
    };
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
    let result = room.apply(name, change, |current| {
        if describe(current, change)? != json {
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
