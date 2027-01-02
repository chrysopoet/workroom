//! The command's errors. Each has a stable code, for `--json`, and an exit code: 2 when the request
//! was wrong or refused, 1 when something outside the request failed.

use std::fmt;
use std::io;

use poet_workspace::Error;
#[cfg(test)]
use poet_workspace::Name;

include!("../../../shared/error_codes.rs");

#[derive(Debug)]
pub enum CliError {
    Usage(String),
    Output {
        committed: bool,
        error: io::Error,
    },
    /// A prompt could not be read or written.
    Prompt(io::Error),
    /// A question would be needed, but there is no terminal to ask on. The flag that answers it.
    NoTerminal(&'static str),
    Workspace(Error),
}

#[cfg(test)]
fn name() -> Name {
    Name::parse("x").expect("a valid name")
}

error_codes! {
    CliError;
    CliError::Output { .. } => "output", CliError::Output { committed: true, error: io::Error::other("x") };
    CliError::Usage(_) => "usage", CliError::Usage("x".into());
    CliError::Prompt(_) => "prompt", CliError::Prompt(io::Error::other("x"));
    CliError::NoTerminal(_) => "no_terminal", CliError::NoTerminal("--yes");
    CliError::Workspace(Error::NoHome) => "no_home", CliError::Workspace(Error::NoHome);
    CliError::Workspace(Error::NoWorkspace) => "no_workspace", CliError::Workspace(Error::NoWorkspace);
    CliError::Workspace(Error::NoSuchWorkspace(_)) => "no_such_workspace", CliError::Workspace(Error::NoSuchWorkspace("x".into()));
    CliError::Workspace(Error::NameTaken(_)) => "name_taken", CliError::Workspace(Error::NameTaken("x".into()));
    CliError::Workspace(Error::InvalidName(_)) => "invalid_name", CliError::Workspace(Error::InvalidName("x".into()));
    CliError::Workspace(Error::InvalidProduct(_)) => "invalid_product", CliError::Workspace(Error::InvalidProduct("x".into()));
    CliError::Workspace(Error::DirectoryTaken { .. }) => "directory_taken", CliError::Workspace(Error::DirectoryTaken { dir: "x".into(), workspace: name() });
    CliError::Workspace(Error::InsideWorkspace { .. }) => "inside_workspace", CliError::Workspace(Error::InsideWorkspace { workspace: name(), dir: "x".into() });
    CliError::Workspace(Error::NoSuchDirectory(_)) => "no_such_directory", CliError::Workspace(Error::NoSuchDirectory("x".into()));
    CliError::Workspace(Error::RefusedDirectory(_)) => "refused_directory", CliError::Workspace(Error::RefusedDirectory("/".into()));
    CliError::Workspace(Error::NotConfirmed(_)) => "not_confirmed", CliError::Workspace(Error::NotConfirmed(name()));
    CliError::Workspace(Error::InUse { .. }) => "in_use", CliError::Workspace(Error::InUse { workspace: name(), product: "x".into() });
    CliError::Workspace(Error::Unusable { committed:true,.. }) => "cleanup_pending", CliError::Workspace(Error::Unusable{committed:true,path:"x".into(),kind:io::ErrorKind::Other,detail:"x".into()});
    CliError::Workspace(Error::Unusable { committed:false,.. }) => "unusable", CliError::Workspace(Error::unusable("x", &io::Error::other("x")));
}

impl CliError {
    pub fn details(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Self::NoTerminal(flag) => json!({"flag":flag}),
            Self::Usage(message) => json!({"usage":message}),
            Self::Output { committed, .. } => {
                json!({"committed":committed,"operation":"write_stdout"})
            }
            Self::Prompt(_) => json!({"operation":"prompt"}),
            Self::Workspace(error) => match error {
                Error::NameTaken(name) | Error::NoSuchWorkspace(name) => json!({"name":name}),
                Error::InvalidName(name) | Error::InvalidProduct(name) => json!({
                    "name":name,"suggestion":poet_workspace::Name::from_dir_name(name).as_str(),
                    "rule":"portable_name","max_length":poet_workspace::MAX_NAME_LEN
                }),
                Error::NoSuchDirectory(dir) => json!({"directory":dir.display().to_string()}),
                Error::RefusedDirectory(dir) => {
                    json!({"directory":dir.display().to_string(),"rule":"protected_root"})
                }
                Error::DirectoryTaken { workspace, dir } => {
                    json!({"name":workspace.as_str(),"directory":dir.display().to_string(),"suggestion":format!("poet-workspace show {workspace}")})
                }
                Error::InsideWorkspace { workspace, dir } => {
                    json!({"parent":workspace.as_str(),"directory":dir.display().to_string(),"flag":"--nested"})
                }
                Error::InUse { workspace, product } => {
                    json!({"name":workspace.as_str(),"holder":product})
                }
                Error::NotConfirmed(name) => {
                    json!({"name":name.as_str(),"rule":"exact_confirmation"})
                }
                Error::Unusable {
                    path,
                    kind,
                    committed,
                    ..
                } => {
                    json!({"path":path.display().to_string(),"reason":format!("{kind:?}"),"committed":committed})
                }
                Error::NoHome | Error::NoWorkspace => json!({}),
            },
        }
    }

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Output { error, .. } if error.kind() == io::ErrorKind::BrokenPipe => 141,
            Self::Output { .. }
            | Self::Prompt(_)
            | Self::Workspace(Error::NoHome | Error::Unusable { .. }) => 1,
            Self::Usage(_) | Self::NoTerminal(_) | Self::Workspace(_) => 2,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Output { committed: true, error } => write!(f, "change committed but output failed ({error}). Inspect poet-workspace list before retrying"),
            Self::Output { committed: false, error } => write!(f, "cannot write result: {error}"),
            Self::Workspace(error @ Error::DirectoryTaken { workspace, .. }) => write!(f, "{error}; see it with `poet-workspace show {workspace}`"),
            Self::Usage(detail) => write!(f, "{detail}"),
            Self::Prompt(error) => write!(f, "could not ask on the terminal: {error}"),
            Self::NoTerminal(flag) => write!(f, "there is no terminal to ask on; pass {flag}"),
            Self::Workspace(error) => write!(f, "{error}{}", next_step(error)),
        }
    }
}

/// What to do next, in the words of this command. The library's errors do not say it.
fn next_step(error: &Error) -> &'static str {
    match error {
        Error::NoWorkspace => "; run `poet-workspace init` to create one",
        Error::InsideWorkspace { .. } => "; use --nested to make a separate workspace here",
        Error::NameTaken(_) => "; choose another name",
        Error::InUse { .. } => "; stop it and try again",
        Error::RefusedDirectory(_) => "; run it in a project's folder, or name one with --dir",
        _ => "",
    }
}

impl From<Error> for CliError {
    fn from(error: Error) -> Self {
        Self::Workspace(error)
    }
}

impl From<poet_workspace_prompt::AskError> for CliError {
    fn from(error: poet_workspace_prompt::AskError) -> Self {
        match error {
            poet_workspace_prompt::AskError::Io(error) => Self::Prompt(error),
            poet_workspace_prompt::AskError::Workspace(error) => Self::Workspace(error),
        }
    }
}

impl From<io::Error> for CliError {
    fn from(error: io::Error) -> Self {
        Self::Prompt(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_returns_its_row_code() {
        for (error, code) in examples() {
            assert_eq!(error.code(), code);
        }
    }

    #[test]
    fn the_listed_codes_are_unique_lower_snake_case_and_are_the_rows() {
        let mut sorted = CODES.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), CODES.len(), "a code appears twice");
        assert_eq!(examples().len(), CODES.len());
        for code in CODES {
            assert!(
                !code.is_empty() && code.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{code}"
            );
        }
    }

    #[test]
    fn a_refused_request_exits_2_and_an_outside_failure_exits_1() {
        assert_eq!(
            CliError::Workspace(Error::NameTaken("a".into())).exit_code(),
            2
        );
        assert_eq!(CliError::NoTerminal("--name").exit_code(), 2);
        assert_eq!(
            CliError::Workspace(Error::InUse {
                workspace: name(),
                product: "x".into()
            })
            .exit_code(),
            2
        );
        assert_eq!(CliError::Workspace(Error::NoHome).exit_code(), 1);
        assert_eq!(
            CliError::Workspace(Error::unusable("x", &io::Error::other("disk"))).exit_code(),
            1
        );
    }

    #[test]
    fn the_command_adds_what_to_do_next() {
        let message = CliError::Workspace(Error::NoWorkspace).to_string();
        assert!(
            message.ends_with("run `poet-workspace init` to create one"),
            "{message}"
        );
    }
}
