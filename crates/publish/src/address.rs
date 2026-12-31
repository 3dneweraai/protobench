use std::fmt::{self, Write as _};

use crate::Problem;

/// Where Protobench runs in a browser. A link to a project is this, with
/// `?open=owner/name` after it.
pub const PAGE: &str = "https://3dneweraai.github.io/protobench/";

/// Where it ran before: what was written then has links that go there.
pub(crate) const PAGES_BEFORE: [&str; 2] = [
    "https://paginas.leandroferreira.me/protobench/",
    "https://3dneweraai.github.io/protobench/",
];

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

    /// The link that opens it in a browser, with nothing to install.
    pub fn link(&self) -> String {
        format!("{PAGE}?open={self}")
    }

    /// Its public page, for anyone: what it is, what it takes, how it is
    /// wired, and the bench to run it. It is `web/p/`.
    pub fn shared(&self) -> String {
        format!("{PAGE}p/?{self}")
    }

    /// The link to give to somebody: it goes on to its public page, and where
    /// it is shared it shows the name and the picture of the project, which
    /// that page cannot. It is `functions/s/`.
    pub fn to_share(&self) -> String {
        format!("{PAGE}s/{self}")
    }

    /// What puts its bench in another page: the same HTML that its public
    /// page gives. `name` is what the project is called, by whoever made it,
    /// and stays a name there.
    pub fn embed(&self, name: &str) -> String {
        let mut title = String::new();
        for letter in name.chars() {
            match letter {
                '&' | '<' | '>' | '"' | '\'' | '`' => {
                    let _ = write!(title, "&#{};", u32::from(letter));
                }
                _ if letter.is_control() => title.push(' '),
                _ => title.push(letter),
            }
        }
        format!(
            "<iframe src=\"{PAGE}embed/?{self}&amp;inputs\" title=\"{title}\" loading=\"lazy\" \
             allow=\"fullscreen\" style=\"width: 100%; aspect-ratio: 16 / 10; min-height: 340px; \
             border: 0; border-radius: 12px\"></iframe>"
        )
    }

    /// The project a link names, read from the query of its address:
    /// `?open=owner/name`. `None` when the query names none. Anyone writes a
    /// link, so this takes only what GitHub lets an account and a repository
    /// be called, and nothing around it.
    pub fn linked(query: &str) -> Option<Result<Self, Problem>> {
        let query = query.strip_prefix('?').unwrap_or(query);
        let mut pairs = query.split('&');
        let value = pairs.find_map(|pair| pair.strip_prefix("open="))?;
        let wrong = || Problem::NotAnAddress(value.chars().take(80).collect());
        // Whatever made the link may have written the slash as it goes in a
        // query. Nothing else in a name needs writing another way.
        let plain = value.replacen("%2F", "/", 1).replacen("%2f", "/", 1);
        // A name that ends in `.git` is the address of a clone, in any case
        // of its letters, and no repository is called that.
        let is_clone = |name: &str| name.to_ascii_lowercase().ends_with(".git");
        let named = plain
            .split_once('/')
            .filter(|(owner, name)| is_account(owner) && is_plain(name) && !is_clone(name));
        Some(named.map_or_else(
            || Err(wrong()),
            |(owner, name)| {
                Ok(Self {
                    owner: owner.to_owned(),
                    name: name.to_owned(),
                })
            },
        ))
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

/// Whether an account on GitHub may be called that: letters, digits and
/// single hyphens, with no hyphen at either end.
fn is_account(name: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let hyphens = name.starts_with('-') || name.ends_with('-') || name.contains("--");
    !name.is_empty() && name.len() <= 39 && name.chars().all(fits) && !hyphens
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
    fn a_project_has_a_public_page_and_goes_in_another_one() {
        let at = Repository::parse("ada/luz-com-dimmer").unwrap();
        assert_eq!(at.shared(), format!("{PAGE}p/?ada/luz-com-dimmer"));
        assert_eq!(at.to_share(), format!("{PAGE}s/ada/luz-com-dimmer"));
        let code = at.embed("Luz com dimmer");
        let start = format!(
            "<iframe src=\"{PAGE}embed/?ada/luz-com-dimmer&amp;inputs\" title=\"Luz com dimmer\" "
        );
        assert!(code.starts_with(&start), "{code}");
        assert!(code.ends_with("\"></iframe>"), "{code}");
        // A name is only a name, whatever is in it.
        let code = at.embed("\"><script>alert('1')</script>\n&amp;");
        assert_eq!(code.matches('<').count(), 2, "{code}");
        assert_eq!(code.matches('"').count(), at.embed("").matches('"').count());
        assert!(code.contains("&#38;amp;") && !code.contains('\n'), "{code}");
    }

    #[test]
    fn a_link_names_the_project_it_opens() {
        let at = Repository::parse("ada/luz-com-dimmer").unwrap();
        let link = at.link();
        assert_eq!(
            link,
            "https://3dneweraai.github.io/protobench/?open=ada/luz-com-dimmer"
        );
        // What a browser gives the page is all that comes after the address.
        let query = link.strip_prefix(PAGE).unwrap();
        assert_eq!(Repository::linked(query), Some(Ok(at.clone())));
        for query in [
            "open=ada/luz-com-dimmer",
            "?open=ada%2Fluz-com-dimmer",
            "?open=ada%2fluz-com-dimmer",
            "?utm_source=x&open=ada/luz-com-dimmer&lang=pt",
        ] {
            assert_eq!(Repository::linked(query), Some(Ok(at.clone())), "{query}");
        }
        let dotted = Repository::linked("?open=Ada-1/Blink_2.0")
            .unwrap()
            .unwrap();
        assert_eq!(dotted.to_string(), "Ada-1/Blink_2.0");
        // A page opened with no link asks for nothing.
        for query in ["", "?", "?lang=pt", "?reopen=ada/dimmer", "?open"] {
            assert_eq!(Repository::linked(query), None, "{query}");
        }
    }

    #[test]
    fn a_link_takes_only_what_a_repository_can_be_called() {
        let long = format!("?open={}/dimmer", "a".repeat(40));
        for query in [
            "?open=",
            "?open=ada",
            "?open=ada/",
            "?open=/dimmer",
            "?open=ada/dimmer/tree",
            "?open=ada/dimmer/",
            "?open=ada/..",
            "?open=ada/.git",
            "?open=ada/dimmer.git",
            "?open=ada/dimmer.GIT",
            "?open=-ada/dimmer",
            "?open=ada-/dimmer",
            "?open=a--da/dimmer",
            "?open=a_da/dimmer",
            "?open=a.da/dimmer",
            "?open=ada/dim mer",
            "?open=ada/dim+mer",
            "?open=ada/dim%20mer",
            "?open=ada/dimmer%00",
            "?open=ada%2Fdimmer%2Fx",
            "?open=ada%252Fdimmer",
            "?open=ada/<script>",
            "?open=ada/dimmer\"onload=\"x",
            "?open=ação/dimmer",
            "?open=https://github.com/ada/dimmer",
            "?open=github.com/ada/dimmer",
            "?open= ada/dimmer",
            long.as_str(),
        ] {
            let read = Repository::linked(query);
            assert!(
                matches!(read, Some(Err(Problem::NotAnAddress(_)))),
                "{query}"
            );
        }
        // The first one named is the one, and it is not mended by the next.
        let twice = Repository::linked("?open=ada/..&open=ada/dimmer");
        assert!(matches!(twice, Some(Err(_))));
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
