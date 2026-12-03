//! What each command prints: text for people, and JSON for scripts. The JSON shapes are described by
//! `workroom schema` (see `schema.rs`), and the tests check real output against them.

use std::fmt::Write as _;
use std::path::Path;

use serde_json::{json, Value as Json};
use workroom::{Details, Renamed};

/// A command's answer, as text and as JSON.
pub struct Answer {
    pub text: String,
    pub json: Json,
}

fn path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// A workspace as `show` and `list` print it in JSON.
fn workspace_json(details: &Details) -> Json {
    json!({
        "name": details.workspace.name.as_str(),
        "dir": path(&details.workspace.dir),
        "exists": details.dir_exists,
        "folder": path(&details.folder),
    })
}

pub fn json_text(value: &Json) -> String {
    format!(
        "{}\n",
        serde_json::to_string_pretty(value).unwrap_or_default()
    )
}

pub fn created(details: &Details) -> Answer {
    Answer {
        text: format!(
            "workspace '{}' created for {}\nfolder: {}\n",
            details.workspace.name,
            details.workspace.dir.display(),
            details.folder.display()
        ),
        json: workspace_json(details),
    }
}

/// One line per workspace: its name and main directory, and `(missing)` when the directory is gone.
pub fn listed(all: &[Details]) -> Answer {
    let mut text = String::new();
    if all.is_empty() {
        text.push_str("no workspaces; create one with `workroom init`\n");
    }
    for details in all {
        let note = if details.dir_exists {
            ""
        } else {
            "\t(missing)"
        };
        let _ = writeln!(
            text,
            "{}\t{}{note}",
            details.workspace.name,
            details.workspace.dir.display()
        );
    }
    Answer {
        text,
        json: json!({ "workspaces": all.iter().map(workspace_json).collect::<Vec<_>>() }),
    }
}

pub fn shown(details: &Details) -> Answer {
    let missing = if details.dir_exists { "" } else { " (missing)" };
    Answer {
        text: format!(
            "name: {}\nmain directory: {}{missing}\nfolder: {}\n",
            details.workspace.name,
            details.workspace.dir.display(),
            details.folder.display()
        ),
        json: workspace_json(details),
    }
}

pub fn moved(details: &Details) -> Answer {
    Answer {
        text: format!(
            "workspace '{}' now belongs to {}\n",
            details.workspace.name,
            details.workspace.dir.display()
        ),
        json: workspace_json(details),
    }
}

pub fn renamed(renamed: &Renamed) -> Answer {
    Answer {
        text: format!(
            "workspace '{}' is now named '{}'\n",
            renamed.old, renamed.details.workspace.name
        ),
        json: json!({
            "old": renamed.old.as_str(),
            "workspace": workspace_json(&renamed.details),
        }),
    }
}

pub fn deleted(details: &Details) -> Answer {
    Answer {
        text: format!(
            "workspace '{}' deleted, with its folder {}; {} was not touched\n",
            details.workspace.name,
            details.folder.display(),
            details.workspace.dir.display()
        ),
        json: workspace_json(details),
    }
}
