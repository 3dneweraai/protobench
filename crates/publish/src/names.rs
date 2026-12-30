//! The names people give to the versions of a project on GitHub. A name is a
//! tag of the repository, so it shows on its page too, goes along when it is
//! renamed or copied, and a tag someone made by hand is a name here.

use serde_json::{Value, json};

use crate::{
    Account, Problem, Repository,
    github::{JSON, get, read, send, unexpected},
    history::checked,
    http::{Body, Method, Request, Response, Step, encoded},
};

/// How many letters a name has at most. The name of a tag has 255 bytes at
/// most, and one letter may take four.
pub const LONGEST_NAME: usize = 60;
/// How many names GitHub is asked for at a time: as many as it gives.
const PAGE: usize = 100;

/// A version that has a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The version, by the `id` the list of them gives.
    pub version: String,
    /// What it is called.
    pub name: String,
    /// The tag that says so.
    pub tag: String,
}

/// A name as it is kept: on one line, with one space between two words, and
/// no longer than there is room for.
pub fn tidy(name: &str) -> String {
    let visible: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let words: Vec<&str> = visible.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(LONGEST_NAME).collect();
    name.trim_end().to_owned()
}

/// The tag a name is written as. Git takes no space in one, and gives some
/// other signs a meaning: those are written by their numbers, as in the
/// address of a page.
fn tag(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (n, c) in letters.iter().enumerate() {
        let is_letter = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
        let before = n.checked_sub(1).and_then(|n| letters.get(n));
        // Between two letters or digits, as in 1.2. Git keeps the end .lock
        // for itself.
        let is_inner = is_letter(before)
            && is_letter(letters.get(n + 1))
            && !letters[n + 1..]
                .iter()
                .collect::<String>()
                .eq_ignore_ascii_case("lock");
        match c {
            ' ' => out.push('_'),
            '-' if n > 0 => out.push('-'),
            '.' if is_inner => out.push('.'),
            ',' | '(' | ')' | '+' | '!' | '\'' | '=' => out.push(*c),
            c if c.is_ascii_alphanumeric() || !c.is_ascii() => out.push(*c),
            c => out.push_str(&encoded_sign(*c)),
        }
    }
    out
}

/// A sign of ASCII by its number.
fn encoded_sign(c: char) -> String {
    format!("%{:02X}", u32::from(c))
}

/// The name a tag stands for. Any tag has one: what makes no sense as a
/// number is what it is.
fn name_of(tag: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = tag.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        let number = after.get(..2).filter(|_| *first == b'%');
        let number = number.and_then(|pair| std::str::from_utf8(pair).ok());
        let number = number.filter(|pair| pair.bytes().all(|b| b.is_ascii_hexdigit()));
        match number.and_then(|pair| u8::from_str_radix(pair, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None if *first == b'_' => bytes.push(b' '),
            None => bytes.push(*first),
        }
    }
    tidy(&String::from_utf8_lossy(&bytes))
}

/// Asks for the names of the versions of a project, `page` counting from one.
/// Anyone may.
pub fn names(repository: &Repository, account: Option<&Account>, page: usize) -> Request {
    let path = format!("/repos/{repository}/tags?per_page={PAGE}&page={page}");
    get(&path, account.map(|account| account.token.as_str()), JSON)
}

/// The names that came, and whether there may be more on the next page.
pub fn read_names(response: &Response) -> Result<(Vec<Named>, bool), Problem> {
    let value = read(response, 200)?;
    let tags = value.as_array().ok_or_else(|| unexpected(response))?;
    let named = |tag: &Value| {
        let text = |path: &str| tag.pointer(path)?.as_str();
        let tag = text("/name")?;
        Some(Named {
            version: text("/commit/sha")?.to_owned(),
            name: name_of(tag),
            tag: tag.to_owned(),
        })
    };
    let names = tags.iter().filter_map(named);
    let names = names.filter(|named| !named.name.is_empty()).collect();
    Ok((names, tags.len() >= PAGE))
}

/// Gives a version of a project a name, in place of the one it has, or takes
/// its name away. The version is not touched: a name is beside it.
#[derive(Debug)]
pub struct Naming {
    token: String,
    repository: Repository,
    version: String,
    /// The tag that goes, while it has not gone.
    was: Option<String>,
    named: Option<Named>,
}

impl Naming {
    /// Gets ready to call a version `name`, or nothing when that is empty.
    /// `was` is what it is called now. Nothing comes back when that is the
    /// same. Only the owner of a project names its versions.
    pub fn new(
        account: &Account,
        repository: Repository,
        version: &str,
        was: Option<&Named>,
        name: &str,
    ) -> Result<Option<Self>, Problem> {
        if !repository.is_of(&account.login) {
            return Err(Problem::NotYours(repository.to_string()));
        }
        let version = checked(&repository, version)?;
        let name = tidy(name);
        if was.map_or("", |was| was.name.as_str()) == name {
            return Ok(None);
        }
        let named = Named {
            version: version.clone(),
            tag: tag(&name),
            name,
        };
        Ok(Some(Self {
            token: account.token.clone(),
            repository,
            version,
            was: was.map(|was| was.tag.clone()),
            named: Some(named).filter(|named| !named.name.is_empty()),
        }))
    }

    /// The first request.
    pub fn start(&mut self) -> Request {
        // The new one first: if the other does not go, the version has two
        // names, and not none.
        let Some(named) = &self.named else {
            return self.take_away();
        };
        let path = format!("/repos/{}/git/refs", self.repository);
        let there = format!("refs/tags/{}", named.tag);
        let body = json!({ "ref": there, "sha": self.version });
        send(Method::Post, &path, &self.token, &body)
    }

    fn take_away(&mut self) -> Request {
        let tag = self.was.take().unwrap_or_default();
        let path = format!("/repos/{}/git/refs/tags/{}", self.repository, encoded(&tag));
        Request {
            body: None::<Body>,
            ..send(Method::Delete, &path, &self.token, &Value::Null)
        }
    }

    /// Takes the answer to the last request, and says what comes next. It
    /// ends in the name the version has now.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Option<Named>>, Problem> {
        match response.status {
            201 if self.was.is_some() => return Ok(Step::Send(self.take_away())),
            200 | 201 | 204 => return Ok(Step::Done(self.named.clone())),
            _ => {}
        }
        let problem = Problem::of(response);
        let Problem::Unexpected { status: 422, said } = &problem else {
            return Err(problem);
        };
        if said.contains("not exist") {
            // Its owner took it away there. It is gone, which was wanted.
            return Ok(Step::Done(self.named.clone()));
        }
        match &self.named {
            Some(named) if said.contains("already exists") => {
                Err(Problem::Taken(named.name.clone()))
            }
            _ => Err(problem),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Work, fake::GitHub};

    #[test]
    fn any_name_is_written_as_a_tag_and_read_back_as_it_was() {
        for name in [
            "works with the sensor",
            "Funciona com o sensor de água às 14:30",
            "v1.2",
            "led_red",
            "50% done",
            "what? ~ no: [a/b] \\ c^ *",
            "...",
            "-1",
            "door.lock",
            "me@{1}",
            "🎉 it works!",
        ] {
            let tag = tag(name);
            assert_eq!(name_of(&tag), name, "{tag}");
            assert!(crate::fake::is_tag(&tag), "{tag}");
        }
        // What git knows by itself stays easy to read on the page there.
        assert_eq!(tag("works with the sensor"), "works_with_the_sensor");
        assert_eq!(tag("v1.2"), "v1.2");
        // A tag made by hand is whatever it is.
        assert_eq!(name_of("100%"), "100%");
        assert_eq!(name_of("release%zz"), "release%zz");
        assert_eq!(name_of("release/1"), "release/1");
    }

    #[test]
    fn a_name_is_one_line_and_not_endless() {
        assert_eq!(
            tidy("  works\n with\tthe   sensor "),
            "works with the sensor"
        );
        assert_eq!(tidy(" \n "), "");
        assert_eq!(tidy(&"é".repeat(200)).chars().count(), LONGEST_NAME);
        assert!(tag(&tidy(&"🎉".repeat(200))).len() < 255);
    }

    fn account(github: &mut GitHub, login: &str) -> Account {
        Account {
            login: login.to_owned(),
            token: github.connect(login),
            refresh: None,
            expires: None,
        }
    }

    /// A project of Ada's, and the names of its versions, the last first.
    fn published(github: &mut GitHub, ada: &Account) -> (Repository, Vec<String>) {
        let project = include_str!("../../../examples/blink/blink.json");
        let work = Work {
            project: protobench_project::Project::read(project).unwrap(),
            program: vec![0xcfff],
            source: None,
            picture: None,
        };
        let mut publish = crate::Publish::new(ada, work);
        let first = publish.start();
        let (done, _) = github.run(first, |answer| publish.answer(answer));
        let at = done.unwrap().repository;
        let asked = crate::versions(&at, None, &crate::Leaf::default());
        let answer = github.answer(&asked);
        let history = crate::read_versions(&answer, &at, &crate::Leaf::default()).unwrap();
        let ids = history.versions.into_iter().map(|version| version.id);
        (at, ids.collect())
    }

    fn listed(github: &mut GitHub, at: &Repository) -> Vec<(String, String)> {
        let (names, more) = read_names(&github.answer(&names(at, None, 1))).unwrap();
        assert!(!more);
        let names = names.into_iter();
        names.map(|named| (named.version, named.name)).collect()
    }

    fn call(
        github: &mut GitHub,
        by: &Account,
        at: &Repository,
        version: &str,
        was: Option<&Named>,
        name: &str,
    ) -> Result<Option<Named>, Problem> {
        let mut flow = Naming::new(by, at.clone(), version, was, name)?.unwrap();
        let first = flow.start();
        github.run(first, |answer| flow.answer(answer)).0
    }

    #[test]
    fn a_version_is_given_a_name_another_and_none() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let (at, ids) = published(&mut github, &ada);
        let [last, first] = ids.as_slice() else {
            panic!("{ids:?}");
        };
        let sensor = "Works: with the sensor?";
        let named = call(&mut github, &ada, &at, last, None, &format!(" {sensor}\n"));
        let named = named.unwrap().unwrap();
        assert_eq!(named.name, sensor);
        let pair = |id: &str, name: &str| (id.to_owned(), name.to_owned());
        assert_eq!(listed(&mut github, &at), [pair(last, sensor)]);

        // A name is of one version.
        let again = call(&mut github, &ada, &at, first, None, sensor);
        assert_eq!(again, Err(Problem::Taken(sensor.to_owned())));

        let renamed = call(&mut github, &ada, &at, last, Some(&named), "Final");
        let renamed = renamed.unwrap().unwrap();
        assert_eq!(listed(&mut github, &at), [pair(last, "Final")]);
        // The same name again asks for nothing.
        let same = Naming::new(&ada, at.clone(), last, Some(&renamed), "Final ");
        assert!(same.unwrap().is_none());

        let none = call(&mut github, &ada, &at, last, Some(&renamed), " ");
        assert_eq!(none, Ok(None));
        let nothing: [(String, String); 0] = [];
        assert_eq!(listed(&mut github, &at), nothing);
        // Taken away on GitHub meanwhile: it is gone all the same.
        let none = call(&mut github, &ada, &at, last, Some(&renamed), "");
        assert_eq!(none, Ok(None));

        // A tag its owner made by hand is a name, and goes as it was written.
        github.mark(&at.to_string(), last, "release/1_a");
        let (byhand, _) = read_names(&github.answer(&names(&at, None, 1))).unwrap();
        assert_eq!(byhand[0].name, "release/1 a");
        let named = call(&mut github, &ada, &at, last, Some(&byhand[0]), "One");
        assert_eq!(named.unwrap().unwrap().name, "One");
        assert_eq!(listed(&mut github, &at), [pair(last, "One")]);
        // No version came of any of it.
        assert_eq!(github.history(&at.to_string()).len(), 2);
    }

    #[test]
    fn only_the_owner_names_a_version_and_only_one_there_can_be() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let (at, ids) = published(&mut github, &ada);
        let grace = account(&mut github, "grace");
        let hers = Naming::new(&grace, at.clone(), &ids[0], None, "Mine");
        assert!(matches!(hers, Err(Problem::NotYours(_))), "{hers:?}");
        let odd = Naming::new(&ada, at.clone(), "../../x", None, "Mine");
        assert!(matches!(odd, Err(Problem::NotFound(_))), "{odd:?}");
        github.limited = true;
        let busy = call(&mut github, &ada, &at, &ids[0], None, "Mine");
        assert!(matches!(busy, Err(Problem::Busy(_))), "{busy:?}");
    }
}
