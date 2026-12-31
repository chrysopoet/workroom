//! Directory discovery, read-only inspection and opt-in initialization.
use crate::{open, output, registry, Answer, CliError};
use poet_workspace::{Details, Directories, DirectoryState, Error, Registry};
use poet_workspace_fs::FsDirectories;
use serde_json::json;
use std::fmt::Write;
use std::path::{Path, PathBuf};

#[derive(clap::Args)]
pub struct Listing {
    /// Only confirmed missing directories.
    #[arg(long)]
    missing: bool,
    /// Only workspaces with a holder. Checks product locks.
    #[arg(long)]
    in_use: bool,
    /// Print names only in text.
    #[arg(long,conflicts_with_all=["long","tree"])]
    names: bool,
    /// Include data folders and holders. Checks product locks.
    #[arg(long)]
    long: bool,
    /// Sort by main directory and indent nested workspaces.
    #[arg(long)]
    tree: bool,
}

fn ancestors<'a>(all: &'a [Details], dir: &Path) -> Vec<&'a str> {
    dir.ancestors()
        .skip(1)
        .filter_map(|path| {
            all.iter()
                .find(|e| e.workspace.dir == path)
                .map(|e| e.workspace.name.as_str())
        })
        .collect()
}

pub fn list(options: Listing) -> Result<Answer, CliError> {
    let (place, room) = open()?;
    let (mut entries, issues) = room.inspect()?;
    let registry = registry(&place)?;
    if options.tree {
        entries.sort_by(|a, b| a.workspace.dir.cmp(&b.workspace.dir));
    }
    let current = entries
        .iter()
        .filter(|e| place.working_dir.starts_with(&e.workspace.dir))
        .max_by_key(|e| e.workspace.dir.components().count());
    let mut answer = output::diagnostics(&issues);
    let diagnostics = answer.text;
    let mut text = String::new();
    let mut rows = Vec::new();
    for entry in &entries {
        if options.missing && entry.state != DirectoryState::Missing {
            continue;
        }
        let name = &entry.workspace.name;
        let scanned = options.in_use || options.long;
        let holder = if scanned {
            registry.find_holder(name)?
        } else {
            None
        };
        if options.in_use && holder.is_none() {
            continue;
        }
        let parents = ancestors(&entries, &entry.workspace.dir);
        let here = current.is_some_and(|e| e.workspace.name == *name);
        let mut row = output::workspace_json(entry);
        row["current"] = json!(here);
        row["parent"] = json!(parents.first());
        if scanned {
            row["holder"] = json!(holder);
        }
        if options.names {
            let _ = writeln!(text, "{name}");
        } else {
            if options.tree {
                text.push_str(&"  ".repeat(parents.len()));
            }
            let _ = write!(
                text,
                "{}{}\t{}",
                if here { "* " } else { "" },
                name,
                entry.workspace.dir.display()
            );
            if let Some(parent) = parents.first() {
                let _ = write!(text, " (inside {parent})");
            }
            if !entry.dir_exists {
                let _ = write!(text, " ({})", output::state(entry));
            }
            if options.long {
                let _ = write!(
                    text,
                    " folder={} holder={}",
                    entry.folder.display(),
                    holder.as_deref().unwrap_or("-")
                );
            }
            text.push('\n');
        }
        rows.push(row);
    }
    if !options.names {
        if rows.is_empty() {
            text.push_str("no workspaces match\n");
        }
        let _ = writeln!(text, "{} workspaces", rows.len());
        text.push_str(&diagnostics);
    }
    answer.json["count"] = json!(rows.len());
    answer.json["workspaces"] = json!(rows);
    answer.text = text;
    Ok(answer)
}

pub fn show(name: Option<String>, dir: Option<PathBuf>, explain: bool) -> Result<Answer, CliError> {
    let (place, room) = open()?;
    let requested = dir.unwrap_or(place.working_dir);
    let Some(name) = name else {
        let resolved = FsDirectories.resolve(&requested)?;
        let owner = room.locate(&resolved)?;
        let mut out = output::shown(&room.show(owner.name.as_str())?);
        if explain {
            let all = room.list()?;
            let parents = ancestors(&all, &owner.dir);
            let mode = if resolved == owner.dir {
                "exact"
            } else {
                "ancestor"
            };
            out.json["resolution"] = json!({"requested":requested,"resolved":resolved,"selected":owner.dir,"match":mode,
                "parent":parents.first(),"precedence":"nearest registered ancestor including self"});
            let _=writeln!(out.text,"requested={} resolved={} match={mode} parent={}\nThe nearest registered directory wins. Use init --nested for a separate child.",requested.display(),resolved.display(),parents.first().unwrap_or(&"-"));
        }
        return Ok(out);
    };
    Ok(output::shown(&room.show(&name)?))
}

pub fn propose(dir: Option<PathBuf>) -> Result<Answer, CliError> {
    let (place, room) = open()?;
    let start = dir.unwrap_or(place.working_dir);
    match room.locate(&start) {
        Ok(found) => Ok(Answer {
            text: format!(
                "already owned by {} at {}\n",
                found.name,
                found.dir.display()
            ),
            json: json!({"name":found.name.as_str(),"dir":found.dir,"reason":"registered","command":null}),
        }),
        Err(Error::NoWorkspace) => {
            let p = room.propose(&start)?;
            let reason = if FsDirectories.is_repository_root(&p.main_dir) {
                "git"
            } else {
                "directory"
            };
            let quoted = p.main_dir.display().to_string().replace('\'', "'\"'\"'");
            let command = format!("poet-workspace init --name {} --dir '{quoted}'", p.name);
            Ok(Answer {
                text: format!("{reason}: {}\n{command}\n", p.main_dir.display()),
                json: json!({"name":p.name.as_str(),"dir":p.main_dir,"reason":reason,"command":["poet-workspace","init","--name",p.name.as_str(),"--dir",p.main_dir]}),
            })
        }
        Err(error) => Err(error.into()),
    }
}

pub fn ensure(dir: PathBuf, exact: bool) -> Result<Answer, CliError> {
    let room = open()?.1;
    let found = if exact {
        room.ensure_exact(&dir)?
    } else {
        room.locate_or_create(&dir)?
    };
    let status = if found.created { "created" } else { "reused" };
    Ok(Answer {
        text: format!(
            "{status} {} for {}\n",
            found.details.workspace.name,
            found.details.workspace.dir.display()
        ),
        json: json!({"created":found.created,"workspace":output::workspace_json(&found.details)}),
    })
}
