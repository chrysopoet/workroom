//! Workspace names and product names. Both become folder names on every supported system, so both
//! are limited to what is safe in all of them.

use std::fmt;

use crate::Error;

/// The longest workspace or product name.
pub const MAX_NAME_LEN: usize = 64;

/// The folder inside a workspace folder that holds workspace metadata. No product may use it.
pub const RECORD_FOLDER: &str = "meta";

/// The name a suggestion falls back to when a directory's name cannot be made valid.
const FALLBACK: &str = "workspace";

/// Names that Windows keeps for devices, with or without an extension. A folder with one of them
/// cannot be created there.
const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

fn allowed(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Whether a string is safe as a folder name everywhere: 1 to 64 ASCII letters, digits, `_`, `-` and
/// `.`; it starts with a letter or a digit, does not end with `.`, and is not a device name.
fn is_valid(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name.chars().all(allowed)
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !name.ends_with('.')
        && !RESERVED.contains(&stem.as_str())
}

/// A valid workspace name. Two names are the same workspace whatever their letter case, because on
/// some systems `App` and `app` are one folder; [`Name::matches`] compares them so.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    /// Checks a name. An invalid one is [`Error::InvalidName`].
    pub fn parse(name: &str) -> Result<Name, Error> {
        if is_valid(name) {
            Ok(Name(name.to_string()))
        } else {
            Err(Error::InvalidName(name.to_string()))
        }
    }

    /// A valid name made from a directory's name: other characters become `-`, and what cannot start
    /// or end a name is cut. A name that cannot be made valid becomes `workspace`.
    pub fn from_dir_name(dir_name: &str) -> Name {
        let mapped: String = dir_name
            .chars()
            .map(|c| if allowed(c) { c } else { '-' })
            .collect();
        let trimmed = mapped
            .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
            .trim_end_matches('.');
        let cut: String = trimmed.chars().take(MAX_NAME_LEN).collect();
        let cut = cut.trim_end_matches('.');
        Name::parse(cut).unwrap_or_else(|_| Name(FALLBACK.to_string()))
    }

    /// The name with `-<n>` added, cut so that it still fits. `None` when that is not a valid name.
    pub(crate) fn numbered(&self, n: usize) -> Option<Name> {
        let suffix = format!("-{n}");
        let keep = MAX_NAME_LEN.checked_sub(suffix.len())?;
        let base: String = self.0.chars().take(keep).collect();
        Name::parse(&format!("{base}{suffix}")).ok()
    }

    /// Whether `other` is this name, whatever its letter case.
    pub fn matches(&self, other: &str) -> bool {
        self.0.eq_ignore_ascii_case(other)
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Name {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A product's name: the folder in which it keeps its data inside a workspace folder. It follows the
/// rules of a workspace name, and is not `meta`, which is the folder of workspace metadata.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Product(String);

impl Product {
    /// Checks a product name. An invalid one is [`Error::InvalidProduct`].
    pub fn parse(name: &str) -> Result<Product, Error> {
        if is_valid(name) && !name.eq_ignore_ascii_case(RECORD_FOLDER) {
            Ok(Product(name.to_string()))
        } else {
            Err(Error::InvalidProduct(name.to_string()))
        }
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Product {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_names_are_valid() {
        let longest = "x".repeat(MAX_NAME_LEN);
        for name in ["anvil", "my-app", "app_2", "v1.2", "A", longest.as_str()] {
            assert_eq!(Name::parse(name).map(|n| n.0), Ok(name.to_string()));
        }
    }

    #[test]
    fn bad_names_are_refused() {
        let too_long = "x".repeat(MAX_NAME_LEN + 1);
        for name in [
            "",
            ".",
            "..",
            ".hidden",
            "-dash",
            "has space",
            "a/b",
            "a\\b",
            "name.",
            "ünï",
            "nul",
            "NUL",
            "Nul.txt",
            "com1",
            "lpt9",
            too_long.as_str(),
        ] {
            assert_eq!(
                Name::parse(name),
                Err(Error::InvalidName(name.to_string())),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_name_from_a_directory_is_always_valid() {
        let cases = [
            ("anvil", "anvil"),
            ("My App", "My-App"),
            ("..weird", "weird"),
            ("über", "ber"),
            ("nul", "workspace"),
            ("%%%", "workspace"),
        ];
        for (raw, expected) in cases {
            assert_eq!(Name::from_dir_name(raw).as_str(), expected, "{raw}");
        }
        let long = format!("{}.{}", "a".repeat(MAX_NAME_LEN - 1), "b");
        for raw in ["a b", "c++", "x.", "日本", "-", "com1.txt", long.as_str()] {
            assert!(is_valid(Name::from_dir_name(raw).as_str()), "{raw}");
        }
    }

    #[test]
    fn a_numbered_name_fits_and_is_valid() {
        let name = Name::parse("anvil").unwrap();
        assert_eq!(name.numbered(2).unwrap().as_str(), "anvil-2");
        let long = Name::parse(&"x".repeat(MAX_NAME_LEN)).unwrap();
        let numbered = long.numbered(12).unwrap();
        assert_eq!(numbered.as_str().len(), MAX_NAME_LEN);
        assert!(numbered.as_str().ends_with("-12"));
    }

    #[test]
    fn names_match_whatever_their_letter_case() {
        let name = Name::parse("App").unwrap();
        assert!(name.matches("app") && name.matches("APP") && !name.matches("apps"));
    }

    #[test]
    fn a_product_follows_the_name_rules_and_is_not_meta() {
        assert!(Product::parse("ledgerbook").is_ok());
        assert!(Product::parse("workroom").is_ok());
        for name in ["meta", "Meta", "", "a/b", ".x"] {
            assert_eq!(
                Product::parse(name),
                Err(Error::InvalidProduct(name.to_string())),
                "{name:?}"
            );
        }
    }
}
