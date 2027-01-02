//! The questions `poet-workspace` puts to a user (ADR bnsa), so every product that makes a
//! workspace asks the same ones. They read and write through parameters, so they are tested without
//! a terminal; whether there is a terminal to ask on is the caller's decision. A caller writes the
//! questions to its error stream, which keeps standard output for results.

// Every public item is documented: a product that depends on poet-workspace reads this API in rustdoc.
#![warn(missing_docs)]

use std::fmt;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use poet_workspace::{Directories, Registry, Workspaces};

/// What the user chose for a new workspace. Nothing is created yet: the caller passes it to
/// [`Workspaces::create`], which checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The main directory.
    pub dir: PathBuf,
    /// The name, as given or typed.
    pub name: String,
}

/// Why a question could not be asked.
#[derive(Debug)]
pub enum AskError {
    /// The question could not be written, or its answer read.
    Io(io::Error),
    /// `poet-workspace` refused what it was asked to propose, such as a directory that does not exist.
    Workspace(poet_workspace::Error),
}

impl fmt::Display for AskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AskError::Io(error) => write!(f, "{error}"),
            AskError::Workspace(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for AskError {}

impl From<io::Error> for AskError {
    fn from(error: io::Error) -> Self {
        AskError::Io(error)
    }
}

impl From<poet_workspace::Error> for AskError {
    fn from(error: poet_workspace::Error) -> Self {
        AskError::Workspace(error)
    }
}

fn read_answer(input: &mut impl BufRead) -> io::Result<String> {
    let mut answer = String::new();
    if input.read_line(&mut answer)? == 0 || !answer.ends_with('\n') {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "input ended before confirmation",
        ));
    }
    answer.pop();
    if answer.ends_with('\r') {
        answer.pop();
    }
    Ok(answer)
}

/// Asks for what a new workspace started from `start` gets, with `poet-workspace`'s proposal as each
/// default, and asks only what was not given:
///
/// - **The main directory,** when `dir` is `None` and the proposed main directory is not `start`.
///   Enter keeps the proposal; `.` is `start`; a relative path
///   is taken from `start`. Otherwise the main directory is shown, not asked.
/// - **The name,** when `name` is `None`. Enter keeps the
///   suggestion for the chosen directory, which no workspace has.
pub fn ask_new_workspace<R: Registry, D: Directories>(
    workspaces: &Workspaces<R, D>,
    start: &Path,
    dir: Option<&Path>,
    name: Option<&str>,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<Choice, AskError> {
    let proposal = workspaces.propose(start)?;
    let asks_dir = dir.is_none() && proposal.main_dir != proposal.start;
    let dir = match dir {
        Some(dir) => dir.to_path_buf(),
        None if asks_dir => {
            write!(
                out,
                "Main directory [{}] ('.' for {}, or a path): ",
                proposal.main_dir.display(),
                proposal.start.display()
            )?;
            out.flush()?;
            let answer = read_answer(input)?;
            match answer.as_str() {
                "" => proposal.main_dir,
                "." => proposal.start,
                path => proposal.start.join(path),
            }
        }
        None => proposal.main_dir,
    };
    let name = match name {
        Some(name) => name.to_string(),
        None => {
            let suggestion = workspaces.suggest(&dir)?;
            if !asks_dir {
                writeln!(out, "Main directory: {}", dir.display())?;
            }
            write!(out, "Workspace name [{suggestion}]: ")?;
            out.flush()?;
            let answer = read_answer(input)?;
            if answer.is_empty() {
                suggestion.to_string()
            } else {
                answer.trim().to_string()
            }
        }
    };
    Ok(Choice { dir, name })
}

/// Asks the user to type a workspace's name to confirm deleting it, with every product's data in
/// `folder`. Only the exact name confirms.
pub fn confirm_deletion(
    input: &mut impl BufRead,
    out: &mut impl Write,
    name: &str,
    folder: &Path,
) -> io::Result<bool> {
    write!(
        out,
        "This deletes workspace '{name}' and the data of EVERY product in {}.\nType the workspace name to confirm: ",
        folder.display()
    )?;
    out.flush()?;
    match read_answer(input) {
        Ok(answer) => Ok(answer == name),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}
