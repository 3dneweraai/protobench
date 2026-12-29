use std::fmt;

use crate::Problem;

/// A repository on GitHub: whose it is, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// The account it is in.
    pub owner: String,
    /// Its name there.
    pub name: String,
}

impl Repository {
    /// Reads `owner/name`, or the address of its page.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let wrong = || Problem::NotAnAddress(text.trim().chars().take(80).collect());
        let mut rest = text.trim();
        for prefix in ["https://", "http://", "www.", "github.com/"] {
            rest = rest.strip_prefix(prefix).unwrap_or(rest);
        }
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let mut pieces = rest.split('/');
        let (Some(owner), Some(name)) = (pieces.next(), pieces.next()) else {
            return Err(wrong());
        };
        let name = name.strip_suffix(".git").unwrap_or(name);
        let owner_fits = !owner.is_empty()
            && owner.len() <= 39
            && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !owner_fits || !is_plain(name) || name.len() > 100 {
            return Err(wrong());
        }
        Ok(Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    }

    /// Its page.
    pub fn page(&self) -> String {
        format!("https://github.com/{self}")
    }

    /// Whether it is in that account. GitHub does not tell `Ada` from `ada`.
    pub fn is_of(&self, login: &str) -> bool {
        self.owner.eq_ignore_ascii_case(login)
    }
}

impl fmt::Display for Repository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

/// Whether a name is only a name: nothing in it leads out of the repository
/// or means something in an address.
pub(crate) fn is_plain(name: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    !name.is_empty() && name.len() <= 100 && !name.starts_with('.') && name.chars().all(fits)
}

/// A name for a repository, from the name of a project: `Luz com dimmer`
/// becomes `luz-com-dimmer`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for letter in name.chars().flat_map(char::to_lowercase) {
        let plain = match letter {
            'a'..='z' | '0'..='9' => letter,
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            _ => '-',
        };
        if plain != '-' || !(out.is_empty() || out.ends_with('-')) {
            out.push(plain);
        }
    }
    out.truncate(60);
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "project".to_owned()
    } else {
        out.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_however_it_is_written() {
        for text in [
            "ada/dimmer",
            " ada/dimmer ",
            "github.com/ada/dimmer",
            "https://github.com/ada/dimmer",
            "https://www.github.com/ada/dimmer.git",
            "https://github.com/ada/dimmer/tree/main/src?tab=readme#top",
        ] {
            let repository = Repository::parse(text).unwrap();
            assert_eq!(repository.to_string(), "ada/dimmer", "{text}");
        }
        assert_eq!(
            Repository::parse("ada/dimmer").unwrap().page(),
            "https://github.com/ada/dimmer"
        );
    }

    #[test]
    fn what_is_not_an_address_is_refused() {
        for text in [
            "",
            "dimmer",
            "ada/",
            "/dimmer",
            "ada/..",
            "ada/.git",
            "a da/dimmer",
            "ada/dim mer",
            "ada/dimmer%2F..",
            "https://example.org/",
        ] {
            let read = Repository::parse(text);
            assert!(matches!(read, Err(Problem::NotAnAddress(_))), "{text}");
        }
    }

    #[test]
    fn a_name_becomes_one_a_repository_can_have() {
        assert_eq!(slug("Luz com dimmer"), "luz-com-dimmer");
        assert_eq!(slug("Semáforo com pedestre"), "semaforo-com-pedestre");
        assert_eq!(slug("  Ação & reação!  "), "acao-reacao");
        assert_eq!(slug("R2-D2"), "r2-d2");
        assert_eq!(slug("日本"), "project");
        assert_eq!(slug(""), "project");
        assert!(slug(&"long name ".repeat(20)).len() <= 60);
        assert!(is_plain(&slug(&"x y".repeat(40))));
    }

    #[test]
    fn a_name_that_leads_elsewhere_is_not_plain() {
        for name in ["blink.hex", "main.c", "a-b_c.1"] {
            assert!(is_plain(name), "{name}");
        }
        for name in [
            "", ".", "..", ".git", "a/b", "a\\b", "a b", "a?b", "a#b", "é.hex",
        ] {
            assert!(!is_plain(name), "{name}");
        }
    }
}
