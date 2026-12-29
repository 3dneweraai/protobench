//! What is asked of GitHub, and what its answers mean. Nothing here sends
//! anything: each flow hands out a request and is given the answer.

use std::fmt::Write as _;

use protobench_engine_avr::parse_hex;
use protobench_project::Project;
use serde_json::{Value, json};

use crate::{
    Account, Problem, Repository,
    address::{is_plain, slug},
    files::{PROJECT, TOPIC, Work, description},
    http::{Body, FILES, Method, Request, Response, Step, encoded},
};

const API: &str = "https://api.github.com";
const JSON: &str = "application/vnd.github+json";
const RAW: &str = "application/vnd.github.raw+json";
/// How many names are tried for a new repository: `dimmer`, `dimmer-2`, …
const NAMES: u32 = 20;
/// How many times a repository just made is asked for its branch.
const TRIES: u32 = 6;

fn get(path: &str, token: Option<&str>, accept: &'static str) -> Request {
    Request {
        method: Method::Get,
        url: format!("{API}{path}"),
        token: token.map(str::to_owned),
        accept,
        body: None,
    }
}

fn send(method: Method, path: &str, token: &str, body: &Value) -> Request {
    Request {
        method,
        url: format!("{API}{path}"),
        token: Some(token.to_owned()),
        accept: JSON,
        body: Some(Body::Json(body.to_string())),
    }
}

/// The answer, when it is the one hoped for.
fn read(response: &Response, hoped: u16) -> Result<Value, Problem> {
    if response.status != hoped {
        return Err(Problem::of(response));
    }
    serde_json::from_str(&response.body).map_err(|_| unexpected(response))
}

fn unexpected(response: &Response) -> Problem {
    Problem::Unexpected {
        status: response.status,
        said: response.body.chars().take(160).collect(),
    }
}

/// A text some way into an answer.
fn text(value: &Value, path: &[&str], response: &Response) -> Result<String, Problem> {
    let found = path.iter().try_fold(value, |value, key| value.get(key));
    let found = found.and_then(Value::as_str);
    found.map(str::to_owned).ok_or_else(|| unexpected(response))
}

/// Asks whose a token is.
pub fn who(token: &str) -> Request {
    get("/user", Some(token), JSON)
}

/// The name of the account a token is of.
pub fn read_who(response: &Response) -> Result<String, Problem> {
    let value = read(response, 200)?;
    text(&value, &["login"], response)
}

/// What publishing left on GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct Published {
    /// Where the project is kept.
    pub repository: Repository,
    /// The project as it is written there: it names that repository.
    pub project: Project,
    /// Whether the repository was made now.
    pub is_new: bool,
    /// Whether anything was different from what was there.
    pub changed: bool,
}

#[derive(Debug)]
enum Stage {
    /// Asking for the repository the project names.
    Known,
    /// Asking whether the nth name is free.
    Looking(u32),
    Creating,
    Tagging,
    /// Asking for the branch, for the nth time.
    Branch(u32),
    Tree,
    Commit,
    Moving,
}

/// Puts a project in its repository, in the account that was connected.
///
/// A project that names a repository of that account goes there. Any other
/// gets a new one, called after it: nothing that is there is ever written
/// over by a project that did not come from it.
#[derive(Debug)]
pub struct Publish {
    login: String,
    token: String,
    work: Work,
    stage: Stage,
    target: Option<Repository>,
    is_new: bool,
    branch: String,
    head: String,
    tree: String,
    project: Option<Project>,
}

impl Publish {
    /// Gets ready to publish.
    pub fn new(account: &Account, work: Work) -> Self {
        Self {
            login: account.login.clone(),
            token: account.token.clone(),
            work,
            stage: Stage::Known,
            target: None,
            is_new: false,
            branch: String::new(),
            head: String::new(),
            tree: String::new(),
            project: None,
        }
    }

    /// The first request.
    pub fn start(&mut self) -> Request {
        let named = self.work.project.repository.as_deref();
        let own = named.and_then(|text| Repository::parse(text).ok());
        if let Some(own) = own.filter(|own| own.is_of(&self.login)) {
            self.stage = Stage::Known;
            let request = self.ask(&format!("/repos/{own}"));
            self.target = Some(own);
            request
        } else {
            self.stage = Stage::Looking(1);
            self.look(1)
        }
    }

    fn ask(&self, path: &str) -> Request {
        get(path, Some(&self.token), JSON)
    }

    /// The nth name a new repository could have.
    fn name(&self, n: u32) -> String {
        let name = slug(&self.work.project.name);
        if n == 1 { name } else { format!("{name}-{n}") }
    }

    fn look(&self, n: u32) -> Request {
        self.ask(&format!("/repos/{}/{}", self.login, self.name(n)))
    }

    fn create(&mut self, name: &str) -> Request {
        self.stage = Stage::Creating;
        let body = json!({
            "name": name,
            "description": description(&self.work.project),
            // A first commit, with the text of the license in it.
            "auto_init": true,
            "license_template": self.work.project.license.spdx().to_lowercase(),
        });
        send(Method::Post, "/user/repos", &self.token, &body)
    }

    /// Where the project goes, once that is known.
    fn target(&self) -> Result<&Repository, Problem> {
        let none = || Problem::NoName(self.name(1));
        self.target.as_ref().ok_or_else(none)
    }

    fn settle(&mut self, value: &Value, response: &Response) -> Result<(), Problem> {
        let full = text(value, &["full_name"], response)?;
        self.target = Some(Repository::parse(&full)?);
        self.branch = text(value, &["default_branch"], response)?;
        if !is_plain(&self.branch) {
            return Err(unexpected(response));
        }
        Ok(())
    }

    fn branch(&mut self, tries: u32) -> Result<Request, Problem> {
        self.stage = Stage::Branch(tries);
        let path = format!("/repos/{}/branches/{}", self.target()?, self.branch);
        Ok(self.ask(&path))
    }

    /// Takes the answer to the last request, and says what comes next.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Published>, Problem> {
        match self.stage {
            Stage::Known => {
                if response.status == 404 {
                    // It was deleted: it is made again, under its name.
                    let name = self.target()?.name.clone();
                    return Ok(Step::Send(self.create(&name)));
                }
                let value = read(response, 200)?;
                self.settle(&value, response)?;
                Ok(Step::Send(self.branch(1)?))
            }
            Stage::Looking(n) => match response.status {
                404 => Ok(Step::Send(self.create(&self.name(n)))),
                200 if n < NAMES => {
                    self.stage = Stage::Looking(n + 1);
                    Ok(Step::Send(self.look(n + 1)))
                }
                200 => Err(Problem::NoName(self.name(1))),
                _ => Err(Problem::of(response)),
            },
            Stage::Creating => {
                let value = read(response, 201)?;
                self.settle(&value, response)?;
                self.is_new = true;
                self.stage = Stage::Tagging;
                let path = format!("/repos/{}/topics", self.target()?);
                let body = json!({ "names": [TOPIC] });
                Ok(Step::Send(send(Method::Put, &path, &self.token, &body)))
            }
            Stage::Tagging => {
                read(response, 200)?;
                Ok(Step::Send(self.branch(1)?))
            }
            Stage::Branch(tries) => {
                // Just made, a repository takes a moment to have its branch.
                if self.is_new && matches!(response.status, 404 | 409) && tries < TRIES {
                    return Ok(Step::Wait(1, self.branch(tries + 1)?));
                }
                let value = read(response, 200)?;
                self.head = text(&value, &["commit", "sha"], response)?;
                self.tree = text(&value, &["commit", "commit", "tree", "sha"], response)?;
                let target = self.target()?.clone();
                let (project, files) = self.work.files(&target, self.is_new)?;
                self.project = Some(project);
                let entry = |file: &crate::File| json!({ "path": file.path, "mode": "100644", "type": "blob", "content": file.text });
                let entries: Vec<Value> = files.iter().map(entry).collect();
                // Over what is there: a file someone added by hand stays.
                let body = json!({ "base_tree": self.tree, "tree": entries });
                self.stage = Stage::Tree;
                let path = format!("/repos/{target}/git/trees");
                Ok(Step::Send(send(Method::Post, &path, &self.token, &body)))
            }
            Stage::Tree => {
                let value = read(response, 201)?;
                let tree = text(&value, &["sha"], response)?;
                if tree == self.tree {
                    // It is all there already: no commit says nothing.
                    return self.done(false);
                }
                let name = &self.work.project.name;
                let message = if self.is_new {
                    format!("{name}, from Protobench")
                } else {
                    format!("{name}, changed in Protobench")
                };
                let body = json!({ "message": message, "tree": tree, "parents": [self.head] });
                self.stage = Stage::Commit;
                let path = format!("/repos/{}/git/commits", self.target()?);
                Ok(Step::Send(send(Method::Post, &path, &self.token, &body)))
            }
            Stage::Commit => {
                let value = read(response, 201)?;
                let commit = text(&value, &["sha"], response)?;
                // Not forced: what someone pushed meanwhile is not lost.
                let body = json!({ "sha": commit, "force": false });
                self.stage = Stage::Moving;
                let path = format!("/repos/{}/git/refs/heads/{}", self.target()?, self.branch);
                Ok(Step::Send(send(Method::Patch, &path, &self.token, &body)))
            }
            Stage::Moving => {
                read(response, 200)?;
                self.done(true)
            }
        }
    }

    fn done(&mut self, changed: bool) -> Result<Step<Published>, Problem> {
        let repository = self.target()?.clone();
        let project = self.project.take();
        Ok(Step::Done(Published {
            repository,
            project: project.unwrap_or_else(|| self.work.project.clone()),
            is_new: self.is_new,
            changed,
        }))
    }
}

/// A project that was opened from GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct Fetched {
    /// The project. It names the repository it came from.
    pub project: Project,
    /// Its firmware, in 16-bit words.
    pub program: Vec<u16>,
    /// What the firmware was made from, if the repository has it.
    pub source: Option<String>,
}

#[derive(Debug)]
enum Reading {
    Project,
    Firmware,
    Source,
}

/// Opens the project a repository holds. Anyone may: it takes no account,
/// though with one GitHub answers more often. With none the API answers an
/// address sixty times an hour, and a whole classroom may be behind one: when
/// it asks to wait, the files are read from where GitHub serves them as they
/// are, which counts nothing and may be five minutes behind.
#[derive(Debug)]
pub struct Fetch {
    repository: Repository,
    token: Option<String>,
    /// Whether the files are read as they are, not through the API.
    plain: bool,
    reading: Reading,
    project: Option<Project>,
    program: Vec<u16>,
}

impl Fetch {
    /// Gets ready to open what is at that address.
    pub fn new(repository: Repository, account: Option<&Account>) -> Self {
        Self {
            repository,
            token: account.map(|account| account.token.clone()),
            plain: false,
            reading: Reading::Project,
            project: None,
            program: Vec::new(),
        }
    }

    /// The repository it opens.
    pub fn repository(&self) -> &Repository {
        &self.repository
    }

    fn file(&self, name: &str) -> Request {
        if self.plain {
            return Request {
                method: Method::Get,
                url: format!("{FILES}/{}/HEAD/{name}", self.repository),
                token: None,
                accept: "*/*",
                body: None,
            };
        }
        let path = format!("/repos/{}/contents/{name}", self.repository);
        get(&path, self.token.as_deref(), RAW)
    }

    /// The file being read now, asked for again.
    fn again(&self) -> Request {
        let project = self.project.as_ref();
        let name = match self.reading {
            Reading::Project => Some(PROJECT),
            Reading::Firmware => project.map(|project| project.firmware.as_str()),
            Reading::Source => project.and_then(|project| project.source.as_deref()),
        };
        self.file(name.unwrap_or(PROJECT))
    }

    /// The first request.
    pub fn start(&mut self) -> Request {
        self.reading = Reading::Project;
        self.file(PROJECT)
    }

    /// Takes the answer to the last request, and says what comes next.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Fetched>, Problem> {
        let waits = matches!(response.status, 403 | 429) && Problem::of(response) == Problem::Busy;
        if waits && self.token.is_none() && !self.plain {
            // Nobody signed this, and the API has answered this address
            // enough for now. The files are public: they are read as they are.
            self.plain = true;
            return Ok(Step::Send(self.again()));
        }
        let missing = response.status == 404;
        let wrong = |why: String| Problem::NotAProject(why);
        match self.reading {
            Reading::Project if missing => Err(Problem::NotFound(self.repository.to_string())),
            Reading::Project => {
                let body = Self::body(response)?;
                let mut project = Project::read(body).map_err(|e| wrong(e.to_string()))?;
                // Whatever the file says, this is where it came from.
                project.repository = Some(self.repository.to_string());
                if !is_plain(&project.firmware) {
                    return Err(wrong(format!(
                        "its program cannot be called {}",
                        project.firmware
                    )));
                }
                let request = self.file(&project.firmware);
                self.project = Some(project);
                self.reading = Reading::Firmware;
                Ok(Step::Send(request))
            }
            Reading::Firmware => {
                let project = self.project.as_ref().ok_or_else(|| unexpected(response))?;
                let name = &project.firmware;
                if missing {
                    return Err(wrong(format!("its program, {name}, is not there")));
                }
                let body = Self::body(response)?;
                self.program = parse_hex(body).map_err(|e| wrong(format!("{name}: {e}")))?;
                match project.source.as_deref().filter(|name| is_plain(name)) {
                    Some(source) => {
                        let request = self.file(source);
                        self.reading = Reading::Source;
                        Ok(Step::Send(request))
                    }
                    None => self.done(None),
                }
            }
            // A project runs without its source.
            Reading::Source if missing => self.done(None),
            Reading::Source => {
                let source = Self::body(response)?.to_owned();
                self.done(Some(source))
            }
        }
    }

    fn body(response: &Response) -> Result<&str, Problem> {
        if response.status == 200 {
            Ok(&response.body)
        } else {
            Err(Problem::of(response))
        }
    }

    fn done(&mut self, source: Option<String>) -> Result<Step<Fetched>, Problem> {
        let mut project = self.project.take().ok_or(Problem::Unexpected {
            status: 0,
            said: "nothing was read".to_owned(),
        })?;
        if source.is_none() {
            project.source = None;
        }
        Ok(Step::Done(Fetched {
            project,
            program: std::mem::take(&mut self.program),
            source,
        }))
    }
}

/// A published project, as GitHub lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Where it is.
    pub repository: Repository,
    /// What it says it is.
    pub about: String,
    /// How many people starred it.
    pub stars: u64,
}

/// Asks for the published projects, the ones last changed first: of one
/// account or of everyone, with these words in them or any.
pub fn explore(account: Option<&Account>, of: Option<&str>, words: &str) -> Request {
    let mut query = format!("topic:{TOPIC}");
    if let Some(login) = of {
        let _ = write!(query, " user:{login}");
    }
    for word in words.split_whitespace().take(8) {
        // A word with a colon in it would be an instruction to the search.
        let word: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
        if !word.is_empty() {
            let _ = write!(query, " {word}");
        }
    }
    let path = format!(
        "/search/repositories?q={}&sort=updated&order=desc&per_page=30",
        encoded(&query)
    );
    get(&path, account.map(|account| account.token.as_str()), JSON)
}

/// The projects a search found.
pub fn read_found(response: &Response) -> Result<Vec<Found>, Problem> {
    // A search for an account with nothing public answers 422.
    if response.status == 422 {
        return Ok(Vec::new());
    }
    let value = read(response, 200)?;
    let items = value.get("items").and_then(Value::as_array);
    let items = items.ok_or_else(|| unexpected(response))?;
    let found = |item: &Value| {
        let name = item.get("full_name")?.as_str()?;
        let about = item.get("description").and_then(Value::as_str);
        let stars = item.get("stargazers_count").and_then(Value::as_u64);
        Some(Found {
            repository: Repository::parse(name).ok()?,
            about: about.unwrap_or_default().chars().take(200).collect(),
            stars: stars.unwrap_or(0),
        })
    };
    Ok(items.iter().filter_map(found).collect())
}

#[cfg(test)]
mod tests {
    use protobench_project::{Kind, Part, Terminal};

    use super::*;
    use crate::fake::GitHub;

    fn blink() -> Work {
        let mut project =
            Project::read(include_str!("../../../examples/blink/blink.json")).unwrap();
        project.name = "Blink".to_owned();
        project.source = Some("blink.c".to_owned());
        Work {
            project,
            program: parse_hex(include_str!("../../../examples/blink/blink.hex")).unwrap(),
            source: Some(include_str!("../../../examples/blink/blink.c").to_owned()),
        }
    }

    fn account(github: &mut GitHub, login: &str) -> Account {
        Account {
            login: login.to_owned(),
            token: github.connect(login),
            refresh: None,
            expires: None,
        }
    }

    fn publish(github: &mut GitHub, account: &Account, work: &Work) -> Result<Published, Problem> {
        let mut flow = Publish::new(account, work.clone());
        let first = flow.start();
        github.run(first, |response| flow.answer(response)).0
    }

    fn fetch(github: &mut GitHub, at: &str, account: Option<&Account>) -> Result<Fetched, Problem> {
        let mut flow = Fetch::new(Repository::parse(at).unwrap(), account);
        let first = flow.start();
        github.run(first, |response| flow.answer(response)).0
    }

    /// The same project with one more part on it.
    fn changed(work: &Work) -> Work {
        let mut work = work.clone();
        let hole = |text: &str| Terminal::parse(text).unwrap();
        work.project.parts.push(Part {
            id: "R9".to_owned(),
            kind: Kind::Resistor { ohms: 330.0 },
            legs: vec![hole("a20"), hole("a24")],
            stand: None,
            turn: 0,
        });
        work
    }

    #[test]
    fn a_project_gets_a_repository_of_its_own() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let work = blink();
        let published = publish(&mut github, &ada, &work).unwrap();
        assert_eq!(published.repository.to_string(), "ada/blink");
        assert!(published.is_new && published.changed);
        assert_eq!(published.project.repository.as_deref(), Some("ada/blink"));

        let files = github.files("ada/blink").unwrap();
        let names: Vec<&str> = files.keys().map(String::as_str).collect();
        let all = [
            "LICENSE",
            "README.md",
            "blink.c",
            "blink.hex",
            "project.json",
        ];
        assert_eq!(names, all);
        assert_eq!(Project::read(&files[PROJECT]).unwrap(), published.project);
        assert_eq!(parse_hex(&files["blink.hex"]).unwrap(), work.program);
        assert_eq!(&files["blink.c"], work.source.as_ref().unwrap());
        assert!(files["README.md"].contains("open `ada/blink`"));
        // GitHub wrote the license the project names, and lists it by topic.
        let about = "Blink: a circuit made with Protobench";
        assert_eq!(github.about("ada/blink"), Some((about, "cern-ohl-p-2.0")));
        assert_eq!(github.topics("ada/blink"), ["protobench"]);
        let history = ["Initial commit", "Blink, from Protobench"];
        assert_eq!(github.history("ada/blink"), history);
    }

    #[test]
    fn publishing_again_commits_only_what_changed() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;

        // Nothing changed: nothing is committed.
        let again = publish(&mut github, &ada, &work).unwrap();
        assert!(!again.is_new && !again.changed);
        assert_eq!(github.history("ada/blink").len(), 2);

        // The README is its owner's from then on, and so is what they add.
        github.push("ada/blink", "README.md", "Mine now\n");
        github.push("ada/blink", "photo.txt", "A photo\n");
        let work = changed(&work);
        let after = publish(&mut github, &ada, &work).unwrap();
        assert!(!after.is_new && after.changed);
        assert_eq!(after.repository.to_string(), "ada/blink");
        let files = github.files("ada/blink").unwrap();
        assert_eq!(files["README.md"], "Mine now\n");
        assert_eq!(files["photo.txt"], "A photo\n");
        assert_eq!(Project::read(&files[PROJECT]).unwrap().parts.len(), 4);
        let last = github.history("ada/blink").last().unwrap();
        assert_eq!(last, "Blink, changed in Protobench");
        assert_eq!(github.repositories(), ["ada/blink"]);
    }

    #[test]
    fn two_projects_of_the_same_name_do_not_share_a_repository() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let first = publish(&mut github, &ada, &blink()).unwrap();
        // Another one, that never was there: it does not write over the first.
        let other = changed(&blink());
        let second = publish(&mut github, &ada, &other).unwrap();
        assert_eq!(second.repository.to_string(), "ada/blink-2");
        assert!(second.is_new);
        let third = publish(&mut github, &ada, &other).unwrap();
        assert_eq!(third.repository.to_string(), "ada/blink-3");
        let kept = Project::read(&github.files("ada/blink").unwrap()[PROJECT]).unwrap();
        assert_eq!(kept, first.project);
    }

    #[test]
    fn when_every_name_is_taken_it_says_so() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        for _ in 0..NAMES {
            publish(&mut github, &ada, &blink()).unwrap();
        }
        let refused = publish(&mut github, &ada, &blink());
        assert_eq!(refused, Err(Problem::NoName("blink".to_owned())));
        assert_eq!(github.repositories().len(), NAMES as usize);
    }

    #[test]
    fn a_project_of_someone_else_goes_to_a_repository_of_ones_own() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let bob = account(&mut github, "bob");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let before = github.files("ada/blink").unwrap().clone();

        let theirs = changed(&work);
        let published = publish(&mut github, &bob, &theirs).unwrap();
        assert_eq!(published.repository.to_string(), "bob/blink");
        assert_eq!(published.project.repository.as_deref(), Some("bob/blink"));
        assert_eq!(github.files("ada/blink").unwrap(), &before);
        assert_eq!(github.history("ada/blink").len(), 2);
    }

    #[test]
    fn the_account_is_the_same_however_it_is_written() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "Ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        assert_eq!(work.project.repository.as_deref(), Some("Ada/blink"));
        work.project.repository = Some("ada/Blink".to_owned());
        let again = publish(&mut github, &ada, &changed(&work)).unwrap();
        assert!(!again.is_new);
        // As GitHub writes it.
        assert_eq!(again.repository.to_string(), "Ada/blink");
        assert_eq!(github.repositories(), ["Ada/blink"]);
    }

    #[test]
    fn a_repository_that_was_deleted_is_made_again() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        github.delete("ada/blink");
        let again = publish(&mut github, &ada, &work).unwrap();
        assert!(again.is_new && again.changed);
        assert_eq!(again.repository.to_string(), "ada/blink");
        assert!(github.files("ada/blink").unwrap().contains_key(PROJECT));
    }

    #[test]
    fn a_repository_just_made_is_waited_for() {
        let mut github = GitHub::new();
        github.slow = 3;
        let ada = account(&mut github, "ada");
        let mut flow = Publish::new(&ada, blink());
        let first = flow.start();
        let (published, waits) = github.run(first, |response| flow.answer(response));
        assert_eq!(waits, 3);
        assert!(published.unwrap().changed);

        // But not forever.
        github.slow = TRIES + 4;
        let mut flow = Publish::new(&ada, changed(&blink()));
        let first = flow.start();
        let (published, waits) = github.run(first, |response| flow.answer(response));
        assert_eq!(waits, TRIES - 1);
        assert!(matches!(
            published,
            Err(Problem::Unexpected { status: 404, .. })
        ));
    }

    #[test]
    fn what_someone_pushed_meanwhile_is_not_lost() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;

        let mut flow = Publish::new(&ada, changed(&work));
        let mut request = flow.start();
        let refused = loop {
            if request.url.ends_with("/git/refs/heads/main") {
                // Between reading the branch and moving it.
                github.push("ada/blink", "notes.txt", "Pushed by hand\n");
            }
            match flow.answer(&github.answer(&request)) {
                Ok(Step::Send(next) | Step::Wait(_, next)) => request = next,
                Ok(Step::Done(_)) => panic!("it moved the branch"),
                Err(problem) => break problem,
            }
        };
        assert!(matches!(refused, Problem::Unexpected { status: 422, .. }));
        let files = github.files("ada/blink").unwrap();
        assert_eq!(files["notes.txt"], "Pushed by hand\n");
        // The next time, it goes on top of it.
        let after = publish(&mut github, &ada, &changed(&work)).unwrap();
        assert!(after.changed);
        let files = github.files("ada/blink").unwrap();
        assert_eq!(files["notes.txt"], "Pushed by hand\n");
        assert_eq!(Project::read(&files[PROJECT]).unwrap().parts.len(), 4);
    }

    #[test]
    fn an_account_that_may_not_publish_is_told_why() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        github.revoke(&ada.token);
        assert_eq!(publish(&mut github, &ada, &blink()), Err(Problem::Refused));

        let reader = Account {
            token: github.connect_to_read("ada"),
            ..ada.clone()
        };
        let refused = publish(&mut github, &reader, &blink());
        assert_eq!(refused, Err(Problem::NotAllowed));

        let ada = account(&mut github, "ada");
        github.limited = true;
        assert_eq!(publish(&mut github, &ada, &blink()), Err(Problem::Busy));
        assert_eq!(github.repositories(), [""; 0]);
    }

    #[test]
    fn whose_a_token_is() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let request = who(&ada.token);
        assert_eq!(request.url, "https://api.github.com/user");
        assert_eq!(
            format!("{request:?}"),
            "GET https://api.github.com/user signed"
        );
        assert_eq!(read_who(&github.answer(&request)), Ok("ada".to_owned()));
        let wrong = github.answer(&who("not-a-token"));
        assert_eq!(read_who(&wrong), Err(Problem::Refused));
    }

    #[test]
    fn a_published_project_opens_as_it_was() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let work = blink();
        let published = publish(&mut github, &ada, &work).unwrap();
        // With no account, by its address or the address of its page.
        for at in ["ada/blink", "https://github.com/ADA/Blink"] {
            let fetched = fetch(&mut github, at, None).unwrap();
            assert_eq!(fetched.program, work.program);
            assert_eq!(fetched.source, work.source);
            assert_eq!(fetched.project.parts, published.project.parts);
            assert_eq!(fetched.project.wires, published.project.wires);
            assert_eq!(fetched.project.source.as_deref(), Some("blink.c"));
        }
        let fetched = fetch(&mut github, "ada/blink", Some(&ada)).unwrap();
        assert_eq!(fetched.project, published.project);
    }

    #[test]
    fn with_no_account_a_project_opens_even_when_the_api_asks_to_wait() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project.source = Some("blink.c".to_owned());
        let published = publish(&mut github, &ada, &work).unwrap();
        github.asked.clear();

        // Sixty answers an hour for an address were spent, by a whole room.
        github.limited = true;
        let fetched = fetch(&mut github, "ada/blink", None).unwrap();
        assert_eq!(fetched.project, published.project);
        assert_eq!(fetched.program, work.program);
        assert_eq!(fetched.source, work.source);
        // The API was asked once, and the rest came from the files as they are.
        assert_eq!(
            github.asked,
            [
                "GET /repos/ada/blink/contents/project.json",
                "GET file /ada/blink/HEAD/project.json",
                "GET file /ada/blink/HEAD/blink.hex",
                "GET file /ada/blink/HEAD/blink.c",
            ]
        );
        // What is not there is still not there.
        let none = fetch(&mut github, "ada/nothing", None);
        assert_eq!(none, Err(Problem::NotFound("ada/nothing".to_owned())));

        // The limit may come in the middle of it.
        github.limited = false;
        let mut flow = Fetch::new(Repository::parse("ada/blink").unwrap(), None);
        let first = flow.start();
        let Ok(Step::Send(second)) = flow.answer(&github.answer(&first)) else {
            panic!("the program is asked for next");
        };
        github.limited = true;
        let (fetched, _) = github.run(second, |answer| flow.answer(answer));
        assert_eq!(fetched.unwrap().program, work.program);

        // Signed, GitHub counts by the account, and being told to wait is
        // being told to wait.
        let busy = fetch(&mut github, "ada/blink", Some(&ada));
        assert_eq!(busy, Err(Problem::Busy));
    }

    #[test]
    fn a_file_as_it_is_takes_nothing_a_browser_asks_leave_for() {
        let mut flow = Fetch::new(Repository::parse("ada/blink").unwrap(), None);
        let first = flow.start();
        assert!(!first.is_for_a_file());
        let limited = Response {
            status: 403,
            body: r#"{"message":"API rate limit exceeded for 203.0.113.7."}"#.to_owned(),
        };
        let Ok(Step::Send(plain)) = flow.answer(&limited) else {
            panic!("the file is asked for as it is");
        };
        assert!(plain.is_for_a_file());
        assert_eq!(
            plain.url,
            "https://raw.githubusercontent.com/ada/blink/HEAD/project.json"
        );
        assert_eq!((plain.token.as_ref(), plain.body.as_ref()), (None, None));
        // There too an address can be told to wait, and then that is said.
        let slow = Response {
            status: 429,
            body: "Too Many Requests".to_owned(),
        };
        assert!(matches!(flow.answer(&slow), Err(Problem::Busy)));
    }

    #[test]
    fn a_project_says_where_it_came_from_whatever_its_file_says() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        work.project.repository = Some("bob/other".to_owned());
        let lying = work.project.write().unwrap();
        github.push("ada/blink", PROJECT, &lying);
        let fetched = fetch(&mut github, "ada/blink", None).unwrap();
        assert_eq!(fetched.project.repository.as_deref(), Some("ada/blink"));
    }

    #[test]
    fn what_is_not_a_project_does_not_open() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let good = github.files("ada/blink").unwrap().clone();
        let none = fetch(&mut github, "ada/nothing", None);
        assert_eq!(none, Err(Problem::NotFound("ada/nothing".to_owned())));

        let with = |github: &mut GitHub, path: &str, text: &str| {
            for (path, text) in &good {
                github.push("ada/blink", path, text);
            }
            github.push("ada/blink", path, text);
            fetch(github, "ada/blink", None)
        };
        let not_a_project = |fetched: Result<Fetched, Problem>, why: &str| {
            let Err(Problem::NotAProject(said)) = fetched else {
                panic!("{why}: {fetched:?}");
            };
            assert!(said.contains(why), "{said}");
        };
        not_a_project(with(&mut github, PROJECT, "not json"), "expected");
        let closed = good[PROJECT].replace("\"license\"", "\"licence\"");
        not_a_project(with(&mut github, PROJECT, &closed), "names no license");
        not_a_project(with(&mut github, "blink.hex", ":00"), "blink.hex: line 1");

        // A program that is not in the repository, or would lead out of it.
        let gone = good[PROJECT].replace("blink.hex", "gone.hex");
        not_a_project(with(&mut github, PROJECT, &gone), "gone.hex, is not there");
        github.asked.clear();
        let outside = good[PROJECT].replace("blink.hex", "../../../user");
        not_a_project(with(&mut github, PROJECT, &outside), "cannot be called");
        let reads: Vec<&String> = github.asked.iter().collect();
        assert_eq!(reads, ["GET /repos/ada/blink/contents/project.json"]);
    }

    #[test]
    fn a_project_opens_without_its_source() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        // It names a source that is not there, or one outside the repository.
        for name in ["lost.c", "../secret.c"] {
            let project = github.files("ada/blink").unwrap()[PROJECT].clone();
            github.push("ada/blink", PROJECT, &project.replace("blink.c", name));
            let fetched = fetch(&mut github, "ada/blink", None).unwrap();
            assert_eq!(
                (fetched.source, fetched.project.source),
                (None, None),
                "{name}"
            );
            assert_eq!(fetched.program, work.program);
            github.push("ada/blink", PROJECT, &project);
        }
    }

    #[test]
    fn published_projects_are_found_by_their_topic() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let bob = account(&mut github, "bob");
        publish(&mut github, &ada, &blink()).unwrap();
        let mut dimmer = blink();
        dimmer.project.name = "Luz com dimmer".to_owned();
        publish(&mut github, &bob, &dimmer).unwrap();
        publish(&mut github, &ada, &dimmer).unwrap();
        let names = |github: &mut GitHub, of: Option<&str>, words: &str| {
            let found = read_found(&github.answer(&explore(None, of, words))).unwrap();
            let names = found.iter().map(|found| found.repository.to_string());
            names.collect::<Vec<_>>()
        };
        // The last one changed comes first.
        let all = ["ada/luz-com-dimmer", "bob/luz-com-dimmer", "ada/blink"];
        assert_eq!(names(&mut github, None, ""), all);
        let hers = ["ada/luz-com-dimmer", "ada/blink"];
        assert_eq!(names(&mut github, Some("ada"), ""), hers);
        assert_eq!(
            names(&mut github, Some("bob"), "dimmer"),
            ["bob/luz-com-dimmer"]
        );
        assert_eq!(names(&mut github, None, "nothing"), [""; 0]);

        // Words go in as words, never as instructions to the search.
        let request = explore(Some(&ada), Some("ada"), "luz user:bob  é");
        assert_eq!(
            request.url,
            "https://api.github.com/search/repositories?q=topic%3Aprotobench%20user%3Aada%20luz\
             %20userbob%20%C3%A9&sort=updated&order=desc&per_page=30"
        );
        assert_eq!(request.token.as_deref(), Some(ada.token.as_str()));
        let found = read_found(&github.answer(&request)).unwrap();
        assert_eq!(found, []);
    }

    #[test]
    fn every_example_is_published_and_opens_again() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let read = |path: std::path::PathBuf| std::fs::read_to_string(path).ok();
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut seen = 0;
        for folder in std::fs::read_dir(&examples).unwrap() {
            let folder = folder.unwrap().path();
            let name = folder.file_name().unwrap().to_str().unwrap();
            let Some(project) = read(folder.join(format!("{name}.json"))) else {
                continue;
            };
            let mut project = Project::read(&project).unwrap();
            // An example may run the program of another.
            let stem = project.firmware.trim_end_matches(".hex").to_owned();
            let hex = read(examples.join(&stem).join(&project.firmware)).unwrap();
            let source = read(examples.join(&stem).join(format!("{stem}.c")));
            project.source = source.is_some().then(|| format!("{stem}.c"));
            let work = Work {
                project,
                program: parse_hex(&hex).unwrap(),
                source,
            };
            let published = publish(&mut github, &ada, &work).unwrap();
            let fetched = fetch(&mut github, &published.repository.to_string(), None).unwrap();
            assert_eq!(fetched.project, published.project, "{name}");
            assert_eq!(fetched.program, work.program, "{name}");
            assert_eq!(fetched.source, work.source, "{name}");
            seen += 1;
        }
        assert!(seen >= 8, "{seen} examples");
    }
}
