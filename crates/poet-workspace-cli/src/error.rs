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
    Workroom(Error),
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
    CliError::Workroom(Error::NoHome) => "no_home", CliError::Workroom(Error::NoHome);
    CliError::Workroom(Error::NoWorkspace) => "no_workspace", CliError::Workroom(Error::NoWorkspace);
    CliError::Workroom(Error::NoSuchWorkspace(_)) => "no_such_workspace", CliError::Workroom(Error::NoSuchWorkspace("x".into()));
    CliError::Workroom(Error::NameTaken(_)) => "name_taken", CliError::Workroom(Error::NameTaken("x".into()));
    CliError::Workroom(Error::InvalidName(_)) => "invalid_name", CliError::Workroom(Error::InvalidName("x".into()));
    CliError::Workroom(Error::InvalidProduct(_)) => "invalid_product", CliError::Workroom(Error::InvalidProduct("x".into()));
    CliError::Workroom(Error::DirectoryTaken { .. }) => "directory_taken", CliError::Workroom(Error::DirectoryTaken { dir: "x".into(), workspace: name() });
    CliError::Workroom(Error::InsideWorkspace { .. }) => "inside_workspace", CliError::Workroom(Error::InsideWorkspace { workspace: name(), dir: "x".into() });
    CliError::Workroom(Error::NoSuchDirectory(_)) => "no_such_directory", CliError::Workroom(Error::NoSuchDirectory("x".into()));
    CliError::Workroom(Error::RefusedDirectory(_)) => "refused_directory", CliError::Workroom(Error::RefusedDirectory("/".into()));
    CliError::Workroom(Error::NotConfirmed(_)) => "not_confirmed", CliError::Workroom(Error::NotConfirmed(name()));
    CliError::Workroom(Error::InUse { .. }) => "in_use", CliError::Workroom(Error::InUse { workspace: name(), product: "x".into() });
    CliError::Workroom(Error::Unusable { committed:true,.. }) => "cleanup_pending", CliError::Workroom(Error::Unusable{committed:true,path:"x".into(),kind:io::ErrorKind::Other,detail:"x".into()});
    CliError::Workroom(Error::Unusable { committed:false,.. }) => "unusable", CliError::Workroom(Error::unusable("x", &io::Error::other("x")));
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
            Self::Workroom(error) => match error {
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
            | Self::Workroom(Error::NoHome | Error::Unusable { .. }) => 1,
            Self::Usage(_) | Self::NoTerminal(_) | Self::Workroom(_) => 2,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Output { committed: true, error } => write!(f, "change committed but output failed ({error}). Inspect poet-workspace list before retrying"),
            Self::Output { committed: false, error } => write!(f, "cannot write result: {error}"),
            Self::Workroom(error @ Error::DirectoryTaken { workspace, .. }) => write!(f, "{error}; see it with `poet-workspace show {workspace}`"),
            Self::Usage(detail) => write!(f, "{detail}"),
            Self::Prompt(error) => write!(f, "could not ask on the terminal: {error}"),
            Self::NoTerminal(flag) => write!(f, "there is no terminal to ask on; pass {flag}"),
            Self::Workroom(error) => write!(f, "{error}{}", next_step(error)),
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
        Self::Workroom(error)
    }
}

impl From<poet_workspace_prompt::AskError> for CliError {
    fn from(error: poet_workspace_prompt::AskError) -> Self {
        match error {
            poet_workspace_prompt::AskError::Io(error) => Self::Prompt(error),
            poet_workspace_prompt::AskError::Workroom(error) => Self::Workroom(error),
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
            CliError::Workroom(Error::NameTaken("a".into())).exit_code(),
            2
        );
        assert_eq!(CliError::NoTerminal("--name").exit_code(), 2);
        assert_eq!(
            CliError::Workroom(Error::InUse {
                workspace: name(),
                product: "x".into()
            })
            .exit_code(),
            2
        );
        assert_eq!(CliError::Workroom(Error::NoHome).exit_code(), 1);
        assert_eq!(
            CliError::Workroom(Error::unusable("x", &io::Error::other("disk"))).exit_code(),
            1
        );
    }

    #[test]
    fn the_command_adds_what_to_do_next() {
        let message = CliError::Workroom(Error::NoWorkspace).to_string();
        assert!(
            message.ends_with("run `poet-workspace init` to create one"),
            "{message}"
        );
    }
}
