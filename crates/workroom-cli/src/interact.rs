//! Questions put to the user. They read and write through parameters, so they are tested without a
//! terminal. Prompts go to the error stream, which keeps standard output for results.

use std::io::{self, BufRead, Write};
use std::path::Path;

fn read_answer(input: &mut impl BufRead) -> io::Result<String> {
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(answer.trim().to_string())
}

/// Asks for the workspace name. An empty answer, or the end of the input, keeps the suggestion,
/// which no workspace has.
pub fn ask_name(
    input: &mut impl BufRead,
    out: &mut impl Write,
    dir: &Path,
    suggestion: &str,
) -> io::Result<String> {
    writeln!(out, "Main directory: {}", dir.display())?;
    write!(out, "Workspace name [{suggestion}]: ")?;
    out.flush()?;
    let answer = read_answer(input)?;
    Ok(if answer.is_empty() {
        suggestion.to_string()
    } else {
        answer
    })
}

/// Asks the user to type a workspace's name to confirm deleting it. Only the exact name confirms.
pub fn confirm_by_typing(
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
    Ok(read_answer(input)? == name)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn ask(answer: &str) -> (String, String) {
        let mut out = Vec::new();
        let name = ask_name(
            &mut Cursor::new(answer.to_string()),
            &mut out,
            Path::new("/work/anvil"),
            "anvil",
        )
        .unwrap();
        (name, String::from_utf8(out).unwrap())
    }

    #[test]
    fn an_empty_answer_keeps_the_suggestion_and_the_prompt_shows_it() {
        let (name, prompt) = ask("\n");
        assert_eq!(name, "anvil");
        assert!(prompt.contains("Main directory: /work/anvil"), "{prompt}");
        assert!(prompt.contains("Workspace name [anvil]: "), "{prompt}");
    }

    #[test]
    fn the_end_of_input_keeps_the_suggestion() {
        assert_eq!(ask("").0, "anvil");
    }

    #[test]
    fn a_typed_name_replaces_the_suggestion_and_is_trimmed() {
        assert_eq!(ask("  my-work  \n").0, "my-work");
    }

    #[test]
    fn deleting_needs_the_exact_name() {
        for (answer, expected) in [
            ("anvil\n", true),
            ("Anvil\n", false),
            ("\n", false),
            ("yes\n", false),
            ("anvil2\n", false),
            ("", false),
        ] {
            let mut out = Vec::new();
            let got = confirm_by_typing(
                &mut Cursor::new(answer.to_string()),
                &mut out,
                "anvil",
                Path::new("/data/anvil"),
            )
            .unwrap();
            assert_eq!(got, expected, "{answer:?}");
            let prompt = String::from_utf8(out).unwrap();
            assert!(prompt.contains("EVERY product in /data/anvil"), "{prompt}");
        }
    }
}
