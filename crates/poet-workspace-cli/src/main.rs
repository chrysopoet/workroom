//! The `poet-workspace` command: creates, lists, shows, moves, renames and deletes workspaces. It
//! parses arguments, calls the `poet-workspace` library and prints the answer, following the
//! command-line rules of the principles: results on standard output, everything else on standard
//! error, `--json` for scripts, and prompts only on a terminal.

mod doctor;
mod error;
mod navigation;
mod output;
mod review;
mod schema;

use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use poet_workspace::Workspaces;
use poet_workspace_fs::{FsDirectories, FsRegistry, Place};

use error::CliError;
use output::Answer;

/// The exit code when standard output is closed before everything was written.
const EXIT_OUTPUT_CLOSED: u8 = 141;

/// The root help ends with this: what the product is for, and how to start. A test checks that each
/// command in it is a real command, so it cannot go stale unseen.
const START_HERE: &str =
    "Start here: a workspace gives a project one name in every product, and a folder where each
product keeps its data for it. Run these in the project's directory.

  poet-workspace init --name NAME                create the workspace of this directory
  poet-workspace show                            the workspace this directory belongs to
  poet-workspace list                            every workspace

Set POET_WORKSPACE_ROOT to an absolute path to override the default registry root.
`poet-workspace schema` prints the JSON of every --json output, and every error code.";

#[derive(Parser)]
#[command(
    name = "poet-workspace",
    version,
    about = "Workspaces: one name for each project, and a folder for every product's data",
    after_help = START_HERE
)]
struct Cli {
    /// Print the result, or the error, as JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Never prompt, even on a terminal. Supply --name for init and --yes for delete.
    #[arg(long, global = true)]
    non_interactive: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create the workspace for this directory, with a unique name. The proposed main directory is
    /// the nearest directory upwards with a .git, or this directory when there is none; the suggested
    /// name is the main directory's, made unique. On a terminal, each one not given is asked, with
    /// the proposal as its default.
    Init {
        /// The workspace name. Without it, the suggestion is shown and you can type another name.
        /// Needed when there is no terminal to ask on.
        #[arg(long)]
        name: Option<String>,
        /// The main directory. Without it, on a terminal, the proposed one is asked about when it is
        /// not this directory; with no terminal, the proposed one is used.
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Allow a directory that is inside another workspace.
        #[arg(long)]
        nested: bool,
    },
    /// List every workspace, with its main directory. A directory that no longer exists is marked.
    List(navigation::Listing),
    /// Show one workspace: by default, the one this directory belongs to.
    Show {
        /// Look up this directory instead of the current one.
        #[arg(long, conflicts_with = "name")]
        dir: Option<PathBuf>,
        /// Show path resolution and nearest ancestor precedence.
        #[arg(long, conflicts_with = "name")]
        explain: bool,
        /// The workspace to show, instead of this directory's.
        name: Option<String>,
    },
    /// Show ownership or a first-use command without creating anything.
    Propose {
        /// Directory to inspect, defaulting to the current directory.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Reuse an owner or register the project once, without prompting.
    Ensure {
        /// Directory to own.
        #[arg(long)]
        dir: PathBuf,
        /// Require this exact root. Refuse an existing ancestor instead of nesting.
        #[arg(long)]
        exact: bool,
    },
    /// Point a workspace at another main directory, keeping its name and every product's data.
    Move {
        #[command(flatten)]
        options: review::Options,
        /// The workspace to move.
        name: String,
        /// The new main directory. By default, the one `init` would find from here.
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Allow a directory that is inside another workspace.
        #[arg(long)]
        nested: bool,
    },
    /// Rename a workspace, with every product's data. Refused while a product holds it.
    Rename {
        #[command(flatten)]
        options: review::Options,
        /// The workspace's current name.
        old: String,
        /// The new name.
        new: String,
    },
    /// Delete a workspace and every product's data in it. The main directory and its files are not
    /// touched. Refused while a product holds it.
    Delete {
        #[command(flatten)]
        options: review::Options,
        /// The workspace to delete.
        name: String,
        /// Do not ask for the name to be typed. Needed when there is no terminal to ask on.
        #[arg(long, conflicts_with = "dry_run")]
        yes: bool,
    },
    /// Inspect registry health without changing any files.
    Doctor,
    /// Print the JSON Schema of every --json output, with every error code. Always JSON, so a script
    /// or a model can read the interface from the program itself.
    Schema,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return parse_failure(error, wants_json(std::env::args_os())),
    };
    let as_json = cli.json;
    let committed = matches!(
        &cli.command,
        Command::Init { .. }
            | Command::Move { .. }
            | Command::Rename { .. }
            | Command::Delete { .. }
    );
    match run(cli.command, !cli.non_interactive && interactive()) {
        Ok(answer) => deliver(
            &if as_json {
                output::json_text(&answer.json)
            } else {
                answer.text
            },
            as_json,
            (committed && answer.json.get("operation").is_none()) || answer.json["created"] == true,
        ),
        Err(error) => {
            report(&error, as_json);
            ExitCode::from(error.exit_code())
        }
    }
}

/// Writes the result. A closed output, as when piped into `head`, is exit code 141, not a crash.
fn write_out(text: &str) -> ExitCode {
    deliver(text, false, false)
}

fn deliver(text: &str, as_json: bool, committed: bool) -> ExitCode {
    let mut out = io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if !committed && error.kind() == io::ErrorKind::BrokenPipe {
                return ExitCode::from(EXIT_OUTPUT_CLOSED);
            }
            let failure = CliError::Output { committed, error };
            report(&failure, as_json);
            ExitCode::from(failure.exit_code())
        }
    }
}

/// One line on standard error: `poet-workspace: <message>`, or a JSON object with the error's code.
fn report(error: &CliError, as_json: bool) {
    let line = if as_json {
        serde_json::json!({ "error": { "code": error.code(), "message": error.to_string(), "details": error.details() } })
            .to_string()
    } else {
        format!("poet-workspace: {error}")
    };
    let _ = writeln!(io::stderr(), "{line}");
}

/// Whether `--json` appears before `--` on the command line. Read from the arguments, not from
/// clap, so a usage error is reported as JSON even when clap cannot make sense of the rest.
fn wants_json(args: impl Iterator<Item = OsString>) -> bool {
    args.skip(1)
        .take_while(|arg| arg != "--")
        .any(|arg| arg == "--json")
}

/// Help and the version go to standard output with exit code 0. A usage error is reported like any
/// other error: one line, exit code 2.
fn parse_failure(error: clap::Error, as_json: bool) -> ExitCode {
    use clap::error::ErrorKind;
    match error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => write_out(&error.to_string()),
        kind => {
            let rendered = error.to_string();
            let first = rendered
                .lines()
                .next()
                .unwrap_or("")
                .trim_start_matches("error:")
                .trim();
            let message = if kind == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
                || first.is_empty()
            {
                "a command is needed; see --help".to_string()
            } else {
                rendered
                    .lines()
                    .take_while(|line| !line.starts_with("For more information"))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim_start_matches("error: ")
                    .to_string()
            };
            report(&CliError::Usage(message), as_json);
            ExitCode::from(2)
        }
    }
}

/// Whether the user can be asked a question: standard input and standard error are both a terminal.
fn interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

type Store = Workspaces<FsRegistry, FsDirectories>;

/// The registry for `place`, honoring `POET_WORKSPACE_ROOT`.
pub(crate) fn registry(place: &Place) -> Result<FsRegistry, CliError> {
    Ok(FsRegistry::from_env_or_home(&place.home)?)
}

/// Where the program runs, and the workspaces of its configured registry root.
fn open() -> Result<(Place, Store), CliError> {
    let place = poet_workspace_fs::here()?;
    let workspaces = poet_workspace_fs::workspaces_with(&place, registry(&place)?);
    Ok((place, workspaces))
}

fn run(command: Command, prompt: bool) -> Result<Answer, CliError> {
    match command {
        Command::Schema => {
            let document = schema::document();
            Ok(Answer {
                text: output::pretty_json_text(&document),
                json: document,
            })
        }
        Command::Init { name, dir, nested } => {
            let (place, room) = open()?;
            init(&room, &place, name, dir, nested, prompt)
        }
        Command::List(options) => navigation::list(options),
        Command::Show { name, dir, explain } => navigation::show(name, dir, explain),
        Command::Ensure { dir, exact } => navigation::ensure(dir, exact),
        Command::Propose { dir } => navigation::propose(dir),
        Command::Doctor => doctor::run(),
        Command::Move {
            name,
            dir,
            nested,
            options,
        } => {
            let (place, room) = open()?;
            let dir = match dir {
                Some(dir) => dir,
                None => room.find_main_dir(&place.working_dir)?,
            };
            review::run(
                &room,
                &name,
                poet_workspace::Change::Move(&dir, nested),
                options,
                false,
                prompt,
            )
        }
        Command::Rename { old, new, options } => review::run(
            &open()?.1,
            &old,
            poet_workspace::Change::Rename(&new),
            options,
            false,
            prompt,
        ),
        Command::Delete { name, yes, options } => review::run(
            &open()?.1,
            &name,
            poet_workspace::Change::Delete,
            options,
            !yes,
            prompt,
        ),
    }
}

/// Creates a workspace (ADR bnsa). On a terminal, questions ask for whatever was not given, with
/// the proposal as each default. With no terminal, `--name` is needed and the main directory is
/// `--dir` or the proposed one. A refusal creates nothing.
fn init(
    workspaces: &Store,
    place: &Place,
    name: Option<String>,
    dir: Option<PathBuf>,
    nested: bool,
    prompt: bool,
) -> Result<Answer, CliError> {
    let (dir, name) = if prompt {
        let choice = poet_workspace_prompt::ask_new_workspace(
            workspaces,
            dir.as_deref().unwrap_or(&place.working_dir),
            dir.as_deref(),
            name.as_deref(),
            &mut io::stdin().lock(),
            &mut io::stderr(),
        )?;
        (choice.dir, choice.name)
    } else {
        let name = name.ok_or(CliError::NoTerminal("--name"))?;
        let dir = match dir {
            Some(dir) => dir,
            None => workspaces.propose(&place.working_dir)?.main_dir,
        };
        (dir, name)
    };
    Ok(output::created(&workspaces.create(&name, &dir, nested)?))
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    /// Every command the start-here text shows parses: its command names and its flags exist.
    #[test]
    fn the_start_here_text_shows_real_commands() {
        let commands: Vec<&str> = START_HERE
            .lines()
            .filter(|line| line.trim_start().starts_with("poet-workspace "))
            // A command ends where its explanation begins: after two spaces.
            .map(|line| line.trim_start().split("  ").next().unwrap())
            .collect();
        assert!(commands.len() >= 3, "{commands:?}");
        for command in commands {
            let parsed = Cli::command().try_get_matches_from(command.split_whitespace());
            assert!(parsed.is_ok(), "'{command}' does not parse: {parsed:?}");
        }
    }

    #[test]
    fn guide_commands_match_the_parser_and_schema() {
        let document = schema::document();
        let mut count = 0;
        for guide in [
            include_str!("../../../docs/cli.md"),
            include_str!("../../../docs/automation.md"),
        ] {
            for line in guide
                .lines()
                .filter(|line| line.starts_with("poet-workspace "))
            {
                let args = line.split('>').next().unwrap().split_whitespace();
                let parsed = Cli::command().try_get_matches_from(args).unwrap();
                let name = parsed.subcommand_name().unwrap();
                assert!(document["commands"][name].is_object(), "{line}");
                count += 1;
            }
        }
        assert_eq!(count, 12);
    }

    #[test]
    fn the_root_help_ends_with_the_start_here_text() {
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("Start here:"), "{help}");
        assert!(help.trim_end().ends_with("every error code."), "{help}");
    }

    /// Every command and flag has help text.
    #[test]
    fn every_command_and_argument_has_help_text() {
        fn check(command: &clap::Command, path: &str) {
            assert!(
                command.get_about().is_some(),
                "command '{path}' has no help text"
            );
            for arg in command.get_arguments() {
                let id = arg.get_id().as_str();
                if id == "help" || id == "version" {
                    continue;
                }
                assert!(arg.get_help().is_some(), "'{path} {id}' has no help text");
            }
            for sub in command.get_subcommands() {
                check(sub, &format!("{path} {}", sub.get_name()));
            }
        }
        check(&Cli::command(), "poet-workspace");
    }

    #[test]
    fn the_command_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
