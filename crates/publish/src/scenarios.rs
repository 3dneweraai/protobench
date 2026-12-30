//! The scenarios a repository keeps beside its project, in the folder
//! `tests`.

use serde_json::Value;

use crate::{
    Account, Method, Problem, Repository, Request, Response, Step,
    address::is_plain,
    github::{JSON, get, read, unexpected},
    http::FILES,
};

/// The folder they are in.
const FOLDER: &str = "tests";
/// The most of them that are read, and how long one gets, in bytes: whoever
/// wrote them is anyone.
const MOST: usize = 50;
const LONGEST: u64 = 256 * 1024;

/// Reads the scenarios of a repository. Anyone may, with no account.
#[derive(Debug)]
pub struct Scenarios {
    repository: Repository,
    token: Option<String>,
    /// The ones to read, the next at the end. `None` before they were listed.
    left: Option<Vec<String>>,
    read: Vec<(String, String)>,
}

impl Scenarios {
    /// Gets ready to read those at that address.
    pub fn new(repository: Repository, account: Option<&Account>) -> Self {
        Self {
            repository,
            token: account.map(|account| account.token.clone()),
            left: None,
            read: Vec::new(),
        }
    }

    /// The first request.
    pub fn start(&mut self) -> Request {
        self.left = None;
        self.read.clear();
        let path = format!("/repos/{}/contents/{FOLDER}", self.repository);
        get(&path, self.token.as_deref(), JSON)
    }

    /// Takes the answer to the last request, and says what comes next: in the
    /// end each file, by its path in the repository, and its text.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Vec<(String, String)>>, Problem> {
        if let Some(left) = &mut self.left {
            let name = left.pop().ok_or_else(|| unexpected(response))?;
            if response.status != 200 {
                return Err(Problem::of(response));
            }
            let path = format!("{FOLDER}/{name}");
            self.read.push((path, response.body.clone()));
        } else {
            // A repository with no such folder has none.
            if response.status == 404 {
                return Ok(Step::Done(Vec::new()));
            }
            self.left = Some(listed(response)?);
        }
        let next = self.left.as_ref().and_then(|left| left.last());
        let Some(name) = next else {
            return Ok(Step::Done(std::mem::take(&mut self.read)));
        };
        Ok(Step::Send(Request {
            method: Method::Get,
            url: format!("{FILES}/{}/HEAD/{FOLDER}/{name}", self.repository),
            token: None,
            accept: "*/*",
            body: None,
        }))
    }
}

/// The names of the files that may be scenarios, the last one first.
fn listed(response: &Response) -> Result<Vec<String>, Problem> {
    let all = read(response, 200)?;
    let all = all.as_array().ok_or_else(|| unexpected(response))?;
    let name = |entry: &Value| {
        let name = entry.get("name")?.as_str()?;
        let is_file = entry.get("type")?.as_str()? == "file";
        let fits = entry.get("size")?.as_u64()? <= LONGEST;
        let ending = name.rsplit_once('.')?.1;
        let is_one = matches!(ending, "yaml" | "yml");
        (is_file && fits && is_one && is_plain(name)).then(|| name.to_owned())
    };
    let mut names: Vec<String> = all.iter().filter_map(name).collect();
    names.sort_unstable();
    names.truncate(MOST);
    names.reverse();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::GitHub;
    use crate::{Publish, Work};

    fn published(github: &mut GitHub) -> Repository {
        let token = github.connect("ada");
        let account = Account {
            login: "ada".to_owned(),
            token,
            refresh: None,
            expires: None,
        };
        let project = include_str!("../../../examples/blink/blink.json");
        let work = Work {
            project: protobench_project::Project::read(project).unwrap(),
            program: vec![0xcfff],
            source: None,
            picture: None,
        };
        let mut publish = Publish::new(&account, work);
        let first = publish.start();
        let done = github
            .run(first, |answer| publish.answer(answer))
            .0
            .unwrap();
        done.repository
    }

    #[test]
    fn the_scenarios_of_a_repository_are_read_in_order_and_nothing_else_is() {
        let mut github = GitHub::new();
        let at = published(&mut github);
        let address = at.to_string();
        let mut scenarios = Scenarios::new(at.clone(), None);
        let first = scenarios.start();
        let none = github.run(first, |answer| scenarios.answer(answer));
        assert_eq!(none.0.unwrap(), []);

        github.push(&address, "tests/b.yml", "steps: []\n");
        github.push(&address, "tests/a.yaml", "steps: [1]\n");
        github.push(&address, "tests/notes.md", "no");
        github.push(&address, "tests/deep/c.yaml", "no");
        let first = scenarios.start();
        let read = github.run(first, |answer| scenarios.answer(answer));
        let kept = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        assert_eq!(
            read.0.unwrap(),
            [
                kept("tests/a.yaml", "steps: [1]\n"),
                kept("tests/b.yml", "steps: []\n")
            ]
        );
    }

    #[test]
    fn a_name_that_leads_elsewhere_is_not_followed() {
        let entry = |name: &str, size: u64| serde_json::json!({ "name": name, "type": "file", "size": size });
        let all = serde_json::json!([
            entry("../../other.yaml", 1),
            entry("a b.yaml", 1),
            entry("large.yaml", LONGEST + 1),
            entry("fine.yaml", 1),
        ]);
        let response = Response {
            status: 200,
            body: all.to_string(),
            again: None,
        };
        assert_eq!(listed(&response).unwrap(), ["fine.yaml"]);
    }
}
