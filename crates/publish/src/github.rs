//! What is asked of GitHub, and what its answers mean. Nothing here sends
//! anything: each flow hands out a request and is given the answer.

use std::fmt::Write as _;

use protobench_engine_avr::parse_hex;
use protobench_project::{Day, Prices, Project};
use serde_json::{Value, json};

use crate::{
    Account, Problem, Repository,
    address::{is_plain, slug},
    base64,
    files::{
        MADE_WITH, PREVIEW, PROJECT, SCHEMATIC, Shows, TOPIC, Work, description, lists,
        readme_after, with_cost,
    },
    gallery::GALLERY,
    history::{checked, short},
    http::{Body, FILES, Method, Request, Response, Step, encoded, seconds},
};

const API: &str = "https://api.github.com";
pub(crate) const JSON: &str = "application/vnd.github+json";
pub(crate) const RAW: &str = "application/vnd.github.raw+json";
/// How many names are tried for a new repository: `dimmer`, `dimmer-2`, …
const NAMES: u32 = 20;
/// How many times a repository just made is asked for its branch.
const TRIES: u32 = 6;

pub(crate) fn get(path: &str, token: Option<&str>, accept: &'static str) -> Request {
    Request {
        method: Method::Get,
        url: format!("{API}{path}"),
        token: token.map(str::to_owned),
        accept,
        body: None,
    }
}

pub(crate) fn send(method: Method, path: &str, token: &str, body: &Value) -> Request {
    Request {
        method,
        url: format!("{API}{path}"),
        token: Some(token.to_owned()),
        accept: JSON,
        body: Some(Body::Json(body.to_string())),
    }
}

/// The answer, when it is the one hoped for.
pub(crate) fn read(response: &Response, hoped: u16) -> Result<Value, Problem> {
    if response.status != hoped {
        return Err(Problem::of(response));
    }
    serde_json::from_str(&response.body).map_err(|_| unexpected(response))
}

pub(crate) fn unexpected(response: &Response) -> Problem {
    Problem::Unexpected {
        status: response.status,
        said: response.body.chars().take(160).collect(),
    }
}

/// A text some way into an answer.
pub(crate) fn text(value: &Value, path: &[&str], response: &Response) -> Result<String, Problem> {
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

/// What became of the repository of a project that was given another name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rename {
    /// It has the name of the project now. This is where it was: GitHub
    /// sends whoever asks for that on to the new address.
    Done(Repository),
    /// Another repository of the account is called that. This one kept the
    /// name it had, and nothing was written over.
    Taken(String),
    /// What the account was connected with may not rename a repository.
    /// This one kept the name it had.
    NotAllowed(String),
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
    /// What became of the repository, when the project had a new name.
    pub rename: Option<Rename>,
    /// Whether a picture of the bench went with it.
    pub pictured: bool,
}

#[derive(Debug)]
enum Stage {
    /// Asking for the repository the project names.
    Known,
    /// Asking for the project as it is kept there.
    There,
    /// Giving the repository the name the project has now.
    Renaming,
    /// Saying what the project is called now, under a name that stayed.
    Describing,
    /// Asking for the README, to see whether it is still the one written
    /// here: then it follows a new name and the parts and wires there are
    /// now, and shows a picture that comes.
    Readme,
    /// Asking whether the nth name is free.
    Looking(u32),
    Creating,
    Tagging,
    /// Asking for the branch, for the nth time.
    Branch(u32),
    /// Sending the picture of the bench.
    Blob,
    Tree,
    Commit,
    Moving,
}

/// Puts a project in its repository, in the account that was connected.
///
/// A project that names a repository of that account goes there. Any other
/// gets a new one, called after it: nothing that is there is ever written
/// over by a project that did not come from it.
///
/// A project that is kept under one name and comes with another was renamed
/// by whoever made it, and its repository is renamed after it.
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
    /// The project as it was kept there before this.
    there: Option<Project>,
    rename: Option<Rename>,
    /// The README as it is written again, when it was still the one written
    /// here.
    readme: Option<String>,
    /// What goes in the tree, while the picture is on its way.
    entries: Vec<Value>,
    /// The version the project goes back to, when that is what this is.
    back: Option<String>,
    /// The version it is said to be again.
    told: Option<String>,
    /// About what it costs, for its README.
    cost: Option<String>,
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
            there: None,
            rename: None,
            readme: None,
            entries: Vec::new(),
            back: None,
            told: None,
            cost: None,
        }
    }

    /// Its README tells about what it costs, by these prices and today.
    #[must_use]
    pub fn priced(mut self, prices: &Prices, today: Day) -> Self {
        self.cost = prices.in_short(&self.work.project.shopping(), today);
        self
    }

    /// The project is as it was at that version of it, and its commit says
    /// so. It goes on top of all the others like any change. What it is
    /// called, its license and whose it is stay as they are now: going back
    /// is about what was built, and does not move the project to the address
    /// it had.
    #[must_use]
    pub fn back_to(mut self, version: &str) -> Self {
        self.back = Some(version.to_owned());
        self = self.told_back_to(version);
        // One written long ago is written now as any other.
        self.work.project.format = self.work.project.format_now();
        self
    }

    /// Says of what is saved that it is that version again. The project goes
    /// as it was given, with the name it has on the bench.
    #[must_use]
    pub fn told_back_to(mut self, version: &str) -> Self {
        self.told = Some(version.to_owned());
        self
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

    /// Whether the README may have to change with the project: one written
    /// before there was a picture shows it from now on, and what there is to
    /// buy, or how it is wired, may not be what it was.
    fn follows(&self) -> bool {
        self.there.as_ref().is_some_and(|there| {
            self.work.picture.is_some() || lists(there) != lists(&self.work.project)
        })
    }

    /// A file of the repository, as it is.
    fn file(&mut self, name: &str, stage: Stage) -> Result<Request, Problem> {
        self.stage = stage;
        let path = format!("/repos/{}/contents/{name}", self.target()?);
        Ok(get(&path, Some(&self.token), RAW))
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

    /// Changes what the repository says of itself: its name, or only what it
    /// is.
    fn change(&mut self, stage: Stage, body: &Value) -> Result<Request, Problem> {
        self.stage = stage;
        let path = format!("/repos/{}", self.target()?);
        Ok(send(Method::Patch, &path, &self.token, body))
    }

    /// The project was kept under another name: its repository takes the
    /// new one, unless it has it already.
    fn renamed(&mut self) -> Result<Request, Problem> {
        let name = self.name(1);
        let about = description(&self.work.project);
        if self.target()?.name.eq_ignore_ascii_case(&name) {
            return self.change(Stage::Describing, &json!({ "description": about }));
        }
        let body = json!({ "name": name, "description": about });
        self.change(Stage::Renaming, &body)
    }

    fn tree(&mut self) -> Result<Step<Published>, Problem> {
        let entries = std::mem::take(&mut self.entries);
        // Over what is there: a file someone added by hand stays.
        let body = json!({ "base_tree": self.tree, "tree": entries });
        self.stage = Stage::Tree;
        let path = format!("/repos/{}/git/trees", self.target()?);
        Ok(Step::Send(send(Method::Post, &path, &self.token, &body)))
    }

    /// Takes the answer to the last request, and says what comes next.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Published>, Problem> {
        match self.stage {
            Stage::Known => {
                let asked = self.target()?.to_string();
                if response.status == 404 {
                    // It was deleted, by its owner, on GitHub. Making it
                    // again would put back what they took away.
                    return Err(Problem::Gone(asked));
                }
                let value = read(response, 200)?;
                // GitHub answers for a repository under the name it has now,
                // wherever it was asked for.
                self.settle(&value, response)?;
                if !self.target()?.is_of(&self.login) {
                    return Err(Problem::Gone(asked));
                }
                Ok(Step::Send(self.file(PROJECT, Stage::There)?))
            }
            Stage::There => {
                // A repository with no project in it yet has no name to
                // compare with.
                let there = (response.status == 200)
                    .then(|| Project::read(&response.body).ok())
                    .flatten();
                if response.status != 200 && response.status != 404 {
                    return Err(Problem::of(response));
                }
                if let (Some(_), Some(there)) = (&self.back, &there) {
                    let project = &mut self.work.project;
                    project.name.clone_from(&there.name);
                    project.author.clone_from(&there.author);
                    project.license = there.license;
                }
                let renamed = there
                    .as_ref()
                    .is_some_and(|there| there.name != self.work.project.name);
                self.there = there;
                if renamed {
                    Ok(Step::Send(self.renamed()?))
                } else if self.follows() {
                    Ok(Step::Send(self.file("README.md", Stage::Readme)?))
                } else {
                    Ok(Step::Send(self.branch(1)?))
                }
            }
            Stage::Renaming => {
                let wanted = self.name(1);
                match response.status {
                    200 => {
                        let was = self.target()?.clone();
                        let value = read(response, 200)?;
                        self.settle(&value, response)?;
                        self.rename = Some(Rename::Done(was));
                        Ok(Step::Send(self.file("README.md", Stage::Readme)?))
                    }
                    // Another repository has the name: this one keeps its
                    // own, and still says what the project is called now.
                    422 => {
                        self.rename = Some(Rename::Taken(wanted));
                        let about = description(&self.work.project);
                        let body = json!({ "description": about });
                        Ok(Step::Send(self.change(Stage::Describing, &body)?))
                    }
                    403 if Problem::of(response) == Problem::NotAllowed => {
                        self.rename = Some(Rename::NotAllowed(wanted));
                        Ok(Step::Send(self.file("README.md", Stage::Readme)?))
                    }
                    _ => Err(Problem::of(response)),
                }
            }
            Stage::Describing => match Problem::of(response) {
                // What a repository says of itself is not worth stopping for.
                _ if response.status == 200 => {
                    Ok(Step::Send(self.file("README.md", Stage::Readme)?))
                }
                Problem::NotAllowed | Problem::Unexpected { .. } => {
                    Ok(Step::Send(self.file("README.md", Stage::Readme)?))
                }
                problem => Err(problem),
            },
            Stage::Readme => {
                if response.status != 200 && response.status != 404 {
                    return Err(Problem::of(response));
                }
                let was = match &self.rename {
                    Some(Rename::Done(was)) => was.clone(),
                    _ => self.target()?.clone(),
                };
                let target = self.target()?.clone();
                if let (200, Some(there)) = (response.status, &self.there) {
                    let (project, files) = self.work.files(&target, false)?;
                    let now = (&project, &target);
                    let shows = Shows {
                        bench: self.work.picture.is_some(),
                        schematic: files.iter().any(|file| file.path == SCHEMATIC),
                    };
                    self.readme = readme_after(
                        &response.body,
                        there,
                        &was,
                        now,
                        shows,
                        self.cost.as_deref(),
                    );
                }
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
                let (project, mut files) = self.work.files(&target, self.is_new)?;
                self.project = Some(project);
                // One that is written for the first time.
                for file in files.iter_mut().filter(|file| file.path == "README.md") {
                    file.text = with_cost(&file.text, self.cost.as_deref());
                }
                if let Some(text) = self.readme.take() {
                    files.push(crate::File {
                        path: "README.md".to_owned(),
                        text,
                    });
                }
                let entry = |file: &crate::File| json!({ "path": file.path, "mode": "100644", "type": "blob", "content": file.text });
                self.entries = files.iter().map(entry).collect();
                let Some(picture) = &self.work.picture else {
                    return self.tree();
                };
                // A picture is not text, and a tree takes only text as it
                // is: it goes first, by itself.
                let body = json!({ "content": base64::encode(picture), "encoding": "base64" });
                self.stage = Stage::Blob;
                let path = format!("/repos/{target}/git/blobs");
                Ok(Step::Send(send(Method::Post, &path, &self.token, &body)))
            }
            Stage::Blob => {
                let value = read(response, 201)?;
                let blob = text(&value, &["sha"], response)?;
                self.entries.push(
                    json!({ "path": PREVIEW, "mode": "100644", "type": "blob", "sha": blob }),
                );
                self.tree()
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
                } else if let Some(version) = &self.told {
                    format!("{name}, back to {version}")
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
            rename: self.rename.take(),
            pictured: self.work.picture.is_some(),
        }))
    }
}

/// Lets a project go: its repository stays on GitHub as it is, every file
/// and every commit, and only stops carrying the topics that list it among
/// the projects of Protobench and in the public gallery. Nothing is deleted,
/// here or ever.
#[derive(Debug)]
pub struct Release {
    token: String,
    repository: Repository,
    /// Whether the topics were asked for, and not yet put back.
    asked: bool,
}

impl Release {
    /// Gets ready to let go of what is at that address.
    pub fn new(account: &Account, repository: Repository) -> Self {
        Self {
            token: account.token.clone(),
            repository,
            asked: false,
        }
    }

    /// The repository it lets go of.
    pub fn repository(&self) -> &Repository {
        &self.repository
    }

    /// The first request: the topics the repository carries.
    pub fn start(&mut self) -> Request {
        self.asked = true;
        get(
            &format!("/repos/{}/topics", self.repository),
            Some(&self.token),
            JSON,
        )
    }

    /// Takes the answer to the last request, and says what comes next.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Repository>, Problem> {
        let done = || Ok(Step::Done(self.repository.clone()));
        if !self.asked {
            read(response, 200)?;
            return done();
        }
        if response.status == 404 {
            // It is not there any more: there is nothing to take off it.
            return done();
        }
        let value = read(response, 200)?;
        let names = value.get("names").and_then(Value::as_array);
        let names = names.ok_or_else(|| unexpected(response))?;
        let names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
        let is_ours = |name: &&str| [TOPIC, GALLERY].contains(name);
        if !names.iter().any(is_ours) {
            return done();
        }
        // The others are its owner's, and stay.
        let kept: Vec<&str> = names.into_iter().filter(|name| !is_ours(name)).collect();
        self.asked = false;
        let path = format!("/repos/{}/topics", self.repository);
        let body = json!({ "names": kept });
        Ok(Step::Send(send(Method::Put, &path, &self.token, &body)))
    }
}

/// Asks for the picture of the bench a published project carries. It is read
/// from where GitHub serves files as they are, with nothing signed: whoever
/// lists projects reads it the same way, with no account.
pub fn preview(repository: &Repository) -> Request {
    picture_at(repository, "HEAD")
}

/// The same, of the project as it was at one version.
pub(crate) fn picture_at(repository: &Repository, version: &str) -> Request {
    Request {
        method: Method::Get,
        url: format!("{FILES}/{repository}/{version}/{PREVIEW}"),
        token: None,
        accept: "image/png",
        body: None,
    }
}

/// The picture that came, as the bytes of a PNG, or nothing when the project
/// has none.
pub fn read_preview(response: &Response) -> Result<Option<Vec<u8>>, Problem> {
    match response.status {
        404 => Ok(None),
        200 => base64::decode(&response.body)
            .map(Some)
            .ok_or_else(|| unexpected(response)),
        _ => Err(Problem::of(response)),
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
    /// The version that is read, when it is not the last one.
    version: Option<String>,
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
            version: None,
            plain: false,
            reading: Reading::Project,
            project: None,
            program: Vec::new(),
        }
    }

    /// Gets ready to open the project as it was at one of its versions, by
    /// the `id` the list of them gives.
    pub fn at(
        repository: Repository,
        version: &str,
        account: Option<&Account>,
    ) -> Result<Self, Problem> {
        let version = checked(&repository, version)?;
        Ok(Self {
            version: Some(version),
            // A version never changes, so where the files are served as they
            // are is never behind, and nobody has to sign for them.
            plain: account.is_none(),
            ..Self::new(repository, account)
        })
    }

    /// What it opens, in words: the address, and the version when it is not
    /// the last one.
    fn asked(&self) -> String {
        match &self.version {
            Some(version) => format!("{}, version {}", self.repository, short(version)),
            None => self.repository.to_string(),
        }
    }

    /// The repository it opens.
    pub fn repository(&self) -> &Repository {
        &self.repository
    }

    fn file(&self, name: &str) -> Request {
        if self.plain {
            let version = self.version.as_deref().unwrap_or("HEAD");
            return Request {
                method: Method::Get,
                url: format!("{FILES}/{}/{version}/{name}", self.repository),
                token: None,
                accept: "*/*",
                body: None,
            };
        }
        let mut path = format!("/repos/{}/contents/{name}", self.repository);
        if let Some(version) = &self.version {
            let _ = write!(path, "?ref={version}");
        }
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
        let waits = matches!(response.status, 403 | 429)
            && matches!(Problem::of(response), Problem::Busy(_));
        if waits && self.token.is_none() && !self.plain {
            // Nobody signed this, and the API has answered this address
            // enough for now. The files are public: they are read as they are.
            self.plain = true;
            return Ok(Step::Send(self.again()));
        }
        let missing = response.status == 404;
        let wrong = |why: String| Problem::NotAProject(why);
        match self.reading {
            Reading::Project if missing => Err(Problem::NotFound(self.asked())),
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

/// What a project is, read from its `project.json` alone: enough to show it
/// in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    /// What it is called.
    pub name: String,
    /// How many parts are on its bench, the board and the breadboard aside.
    pub parts: usize,
    /// Whether what its program was made from is there to be read.
    pub has_code: bool,
}

impl Sheet {
    /// The one of a project.
    pub fn of(project: &Project) -> Self {
        Self {
            name: project.name.clone(),
            parts: project.parts.len(),
            has_code: project.source.is_some(),
        }
    }
}

/// Asks for the project a repository holds, to be shown in a list. Like its
/// picture it is read as it is, with nothing signed, and counts nothing.
pub fn sheet(repository: &Repository) -> Request {
    Request {
        method: Method::Get,
        url: format!("{FILES}/{repository}/HEAD/{PROJECT}"),
        token: None,
        accept: "*/*",
        body: None,
    }
}

/// What the project that came is, or nothing when there is none: anyone may
/// put the topic on any repository, and one is a project of Protobench only
/// when it holds a `project.json` that opens.
pub fn read_sheet(response: &Response) -> Result<Option<Sheet>, Problem> {
    match response.status {
        404 => Ok(None),
        200 => Ok(Project::read(&response.body).ok().as_ref().map(Sheet::of)),
        _ => Err(Problem::of(response)),
    }
}

/// A repository with the topic of Protobench, as GitHub lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Where it is.
    pub repository: Repository,
    /// What it says it is.
    pub about: String,
    /// How many people starred it.
    pub stars: u64,
    /// When it was last written to, in seconds since 1970, when that is known.
    pub changed: Option<u64>,
}

impl Found {
    /// What its owner wrote of it, when that is not only the line every
    /// published project starts with.
    pub fn words(&self) -> Option<&str> {
        let about = self.about.trim();
        (!about.is_empty() && !about.ends_with(MADE_WITH)).then_some(about)
    }
}

/// How many projects GitHub is asked for at a time.
pub const PER_PAGE: u32 = 30;
/// GitHub answers no more than this many of what a search finds.
const DEEPEST: u64 = 1_000;

/// Which of the published projects to ask for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Search {
    /// Those of this account, or of anyone.
    pub of: Option<String>,
    /// With these words in their name or in what they say they are.
    pub words: String,
    /// The ones most people starred first, and not the last changed.
    pub by_stars: bool,
    /// Which page of them, the first being 1. Nothing is before the first.
    pub page: u32,
}

/// A page of what a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The ones on this page.
    pub found: Vec<Found>,
    /// How many there are on all of them.
    pub total: u64,
}

impl Listing {
    /// Whether there is another page after that one.
    pub fn goes_on(&self, page: u32) -> bool {
        let seen = u64::from(page.max(1)) * u64::from(PER_PAGE);
        !self.found.is_empty() && seen < self.total.min(DEEPEST)
    }
}

/// Asks for a page of the published projects.
pub fn explore(account: Option<&Account>, search: &Search) -> Request {
    let mut query = format!("topic:{TOPIC}");
    if let Some(login) = &search.of {
        let _ = write!(query, " user:{login}");
    }
    for word in search.words.split_whitespace().take(8) {
        // A word with a colon in it would be an instruction to the search.
        let word: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
        if !word.is_empty() {
            let _ = write!(query, " {word}");
        }
    }
    let sort = if search.by_stars { "stars" } else { "updated" };
    let path = format!(
        "/search/repositories?q={}&sort={sort}&order=desc&per_page={PER_PAGE}&page={}",
        encoded(&query),
        search.page.max(1),
    );
    get(&path, account.map(|account| account.token.as_str()), JSON)
}

/// The page of projects a search found.
pub fn read_found(response: &Response) -> Result<Listing, Problem> {
    // A search for an account with nothing public answers 422.
    if response.status == 422 {
        return Ok(Listing {
            found: Vec::new(),
            total: 0,
        });
    }
    let value = read(response, 200)?;
    let items = value.get("items").and_then(Value::as_array);
    let items = items.ok_or_else(|| unexpected(response))?;
    let found = |item: &Value| {
        let name = item.get("full_name")?.as_str()?;
        let about = item.get("description").and_then(Value::as_str);
        let stars = item.get("stargazers_count").and_then(Value::as_u64);
        let time = |key: &str| seconds(item.get(key)?.as_str()?);
        Some(Found {
            repository: Repository::parse(name).ok()?,
            about: about.unwrap_or_default().chars().take(200).collect(),
            stars: stars.unwrap_or(0),
            changed: time("pushed_at").or_else(|| time("updated_at")),
        })
    };
    let found: Vec<Found> = items.iter().filter_map(found).collect();
    let total = value.get("total_count").and_then(Value::as_u64);
    Ok(Listing {
        total: total.unwrap_or(found.len() as u64),
        found,
    })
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
            picture: None,
        }
    }

    /// The first page of the projects of an account, or of anyone.
    fn of(login: Option<&str>, words: &str) -> Search {
        Search {
            of: login.map(str::to_owned),
            words: words.to_owned(),
            ..Search::default()
        }
    }

    /// The same project under another name.
    fn called(work: &Work, name: &str) -> Work {
        let mut work = work.clone();
        name.clone_into(&mut work.project.name);
        work
    }

    fn release(github: &mut GitHub, account: &Account, at: &str) -> Result<Repository, Problem> {
        let mut flow = Release::new(account, Repository::parse(at).unwrap());
        let first = flow.start();
        github.run(first, |response| flow.answer(response)).0
    }

    /// What stands for a picture: bytes that are not text.
    fn picture(seed: u8) -> Vec<u8> {
        let png = [
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0xff, seed,
        ];
        png.to_vec()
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
            kind: Kind::ours("resistor").with("ohms", 330.0),
            legs: vec![hole("a20"), hole("a24")],
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
            card: std::collections::BTreeMap::new(),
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
            "schematic.svg",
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
    fn the_readme_tells_what_the_project_takes_now() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let readme = |github: &GitHub| github.files("ada/blink").unwrap()["README.md"].clone();
        assert!(!readme(&github).contains("Resistor 330 Ω"));
        // One more part, and no picture this time: the list has it.
        let mut work = changed(&work);
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let now = readme(&github);
        assert!(now.contains("| 1 | Resistor 330 Ω | R9 |"), "{now}");
        assert!(now.contains("resistor:330%20%CE%A9=1"), "{now}");
        // Nothing changed: the README is not even asked for.
        github.asked.clear();
        assert!(!publish(&mut github, &ada, &work).unwrap().changed);
        assert!(github.asked.iter().all(|asked| !asked.contains("README")));

        // What was published before there were lists still opens, and gains
        // them the next time it changes.
        let (before, _) = now.split_once("\n## What to buy").unwrap();
        let before = before.replace("p/?ada/blink", "?open=ada/blink");
        github.push("ada/blink", "README.md", &before);
        let fetched = fetch(&mut github, "ada/blink", None).unwrap();
        assert_eq!(fetched.project, work.project);
        work.project.parts.pop();
        publish(&mut github, &ada, &work).unwrap();
        let after = readme(&github);
        assert!(after.contains("## What to buy"), "{after}");
        assert!(!after.contains("Resistor 330 Ω"), "{after}");
    }

    #[test]
    fn the_readme_tells_what_the_project_costs_when_prices_are_known() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let table = r#"{ "months": 6, "seen": "2026-12-30",
            "prices": { "uno": { "br": [60, 110], "world": [12, 28] } } }"#;
        let prices = Prices::read(table).unwrap();
        let mut send = |work: &Work, day: &str| {
            let flow = Publish::new(&ada, work.clone());
            let mut flow = flow.priced(&prices, Day::read(day).unwrap());
            let first = flow.start();
            let done = github.run(first, |response| flow.answer(response)).0;
            let readme = github.files("ada/blink").unwrap()["README.md"].clone();
            (done.unwrap(), readme)
        };
        let mut work = blink();
        let (done, readme) = send(&work, "2026-12-30");
        let line = "\n**What it costs:** about USD 12 to USD 28 (without 5 of the 6 things), or";
        assert!(readme.contains(line), "{readme}");
        work.project = done.project;
        // Nothing changed, and nothing is committed.
        assert!(!send(&work, "2026-12-31").0.changed);
        let work = changed(&work);
        let (done, readme) = send(&work, "2027-01-02");
        assert!(done.changed);
        assert!(readme.contains("(without 6 of the 7 things)"), "{readme}");
        // Too old to be told by then, and it was of another list.
        let mut work = Work {
            project: done.project,
            ..work
        };
        work.project.parts.pop();
        let (_, readme) = send(&work, "2028-01-02");
        assert!(!readme.contains("What it costs"), "{readme}");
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
    fn a_repository_that_was_deleted_is_not_made_again() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        github.delete("ada/blink");
        // Its owner took it away: it is said, and nothing is put back.
        let again = publish(&mut github, &ada, &changed(&work));
        assert_eq!(again, Err(Problem::Gone("ada/blink".to_owned())));
        assert_eq!(github.repositories(), [""; 0]);
        // Nor when it went to someone else, where it is not written to.
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        account(&mut github, "bob");
        github.give("ada/blink", "bob");
        let before = github.files("bob/blink").unwrap().clone();
        let again = publish(&mut github, &ada, &changed(&work));
        assert_eq!(again, Err(Problem::Gone("ada/blink".to_owned())));
        assert_eq!(github.files("bob/blink").unwrap(), &before);
        assert_eq!(github.repositories(), ["bob/blink"]);
    }

    #[test]
    fn a_new_name_renames_the_repository() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let work = called(&work, "Night light");
        let published = publish(&mut github, &ada, &work).unwrap();
        let was = Repository::parse("ada/blink").unwrap();
        assert_eq!(published.rename, Some(Rename::Done(was)));
        assert_eq!(published.repository.to_string(), "ada/night-light");
        assert!(!published.is_new && published.changed);
        let at = Some("ada/night-light");
        assert_eq!(published.project.repository.as_deref(), at);
        // One repository, with all it had, under the new name.
        assert_eq!(github.repositories(), ["ada/night-light"]);
        let history = [
            "Initial commit",
            "Blink, from Protobench",
            "Night light, changed in Protobench",
        ];
        assert_eq!(github.history("ada/night-light"), history);
        let about = "Night light: a circuit made with Protobench";
        assert_eq!(github.about("ada/night-light").unwrap().0, about);
        assert_eq!(github.topics("ada/night-light"), ["protobench"]);
        let files = github.files("ada/night-light").unwrap();
        assert_eq!(Project::read(&files[PROJECT]).unwrap(), published.project);
        // The README was still the one written here, and follows.
        let readme = &files["README.md"];
        assert!(readme.starts_with("# Night light\n"), "{readme}");
        assert!(readme.contains("open `ada/night-light`"), "{readme}");
        assert!(readme.contains("/p/?ada/night-light)"), "{readme}");
        assert!(readme.contains("| `blink.c` |"), "{readme}");
        assert!(!readme.contains("ada/blink"), "{readme}");

        // Who has the old address is sent on to the new one.
        let fetched = fetch(&mut github, "ada/blink", None).unwrap();
        assert_eq!(fetched.project.name, "Night light");
        // And nothing is renamed twice.
        let work = Work {
            project: published.project,
            ..work
        };
        let again = publish(&mut github, &ada, &changed(&work)).unwrap();
        assert_eq!((again.rename, again.changed), (None, true));
        assert_eq!(again.repository.to_string(), "ada/night-light");
    }

    #[test]
    fn a_project_that_still_names_the_old_address_goes_to_the_new_one() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        // Renamed on GitHub, by hand: the project is called what it was.
        assert!(github.rename("ada/blink", "lamp"));
        let published = publish(&mut github, &ada, &changed(&work)).unwrap();
        assert_eq!(published.repository.to_string(), "ada/lamp");
        assert_eq!(published.project.repository.as_deref(), Some("ada/lamp"));
        // The name its owner gave it there is theirs.
        assert_eq!((published.rename, published.is_new), (None, false));
        assert_eq!(github.repositories(), ["ada/lamp"]);
        let files = github.files("ada/lamp").unwrap();
        assert_eq!(Project::read(&files[PROJECT]).unwrap().parts.len(), 4);
    }

    #[test]
    fn the_old_address_of_a_renamed_project_still_opens_it() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let renamed = publish(&mut github, &ada, &called(&work, "Dimmer")).unwrap();
        assert_eq!(renamed.repository.to_string(), "ada/dimmer");
        // A link that was sent on before, with no account and with one.
        for account in [None, Some(&ada)] {
            let fetched = fetch(&mut github, "ada/blink", account).unwrap();
            assert_eq!(fetched.project.name, "Dimmer");
            assert_eq!(fetched.program, work.program);
        }
        // And what is built on it by its owner goes to where it is now.
        let mut work = called(&work, "Dimmer");
        work.project.repository = Some("ada/blink".to_owned());
        let published = publish(&mut github, &ada, &changed(&work)).unwrap();
        assert_eq!(published.repository.to_string(), "ada/dimmer");
        assert_eq!(github.repositories(), ["ada/dimmer"]);
    }

    #[test]
    fn a_name_another_repository_has_is_not_taken_from_it() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let other = publish(&mut github, &ada, &called(&changed(&blink()), "Dimmer")).unwrap();
        assert_eq!(other.repository.to_string(), "ada/dimmer");
        let theirs = github.files("ada/dimmer").unwrap().clone();

        let work = called(&work, "Dimmer");
        let published = publish(&mut github, &ada, &work).unwrap();
        assert_eq!(published.rename, Some(Rename::Taken("dimmer".to_owned())));
        // It stays where it was, and says what it is called now.
        assert_eq!(published.repository.to_string(), "ada/blink");
        assert_eq!(github.repositories(), ["ada/blink", "ada/dimmer"]);
        assert_eq!(github.files("ada/dimmer").unwrap(), &theirs);
        let about = "Dimmer: a circuit made with Protobench";
        assert_eq!(github.about("ada/blink").unwrap().0, about);
        let files = github.files("ada/blink").unwrap();
        assert_eq!(Project::read(&files[PROJECT]).unwrap().name, "Dimmer");
        let readme = &files["README.md"];
        assert!(readme.starts_with("# Dimmer\n"), "{readme}");
        assert!(readme.contains("open `ada/blink`"), "{readme}");
        // It is asked once: the next time the name is the one kept there.
        let work = Work {
            project: published.project,
            ..work
        };
        github.asked.clear();
        let again = publish(&mut github, &ada, &changed(&work)).unwrap();
        assert_eq!(again.rename, None);
        assert!(!github.asked.contains(&"PATCH /repos/ada/blink".to_owned()));
    }

    #[test]
    fn a_readme_somebody_wrote_in_is_theirs_under_any_name() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        github.push("ada/blink", "README.md", "# Blink\n\nMine now\n");
        let published = publish(&mut github, &ada, &called(&work, "Dimmer")).unwrap();
        assert_eq!(published.repository.to_string(), "ada/dimmer");
        let files = github.files("ada/dimmer").unwrap();
        assert_eq!(files["README.md"], "# Blink\n\nMine now\n");
    }

    #[test]
    fn an_account_that_may_not_rename_still_publishes() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let writer = Account {
            token: github.connect_to_write("ada"),
            ..ada.clone()
        };
        let work = called(&work, "Dimmer");
        let published = publish(&mut github, &writer, &work).unwrap();
        let refused = Rename::NotAllowed("dimmer".to_owned());
        assert_eq!(published.rename, Some(refused));
        assert_eq!(published.repository.to_string(), "ada/blink");
        assert!(published.changed);
        assert_eq!(github.repositories(), ["ada/blink"]);
        let files = github.files("ada/blink").unwrap();
        assert_eq!(Project::read(&files[PROJECT]).unwrap().name, "Dimmer");
    }

    #[test]
    fn a_project_of_someone_else_is_never_renamed_there() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let bob = account(&mut github, "bob");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let before = github.files("ada/blink").unwrap().clone();
        github.asked.clear();
        let published = publish(&mut github, &bob, &called(&work, "Dimmer")).unwrap();
        // The new name is the name of the copy.
        assert_eq!(published.repository.to_string(), "bob/dimmer");
        assert_eq!((published.is_new, published.rename), (true, None));
        assert_eq!(github.repositories(), ["ada/blink", "bob/dimmer"]);
        assert_eq!(github.files("ada/blink").unwrap(), &before);
        assert!(github.asked.iter().all(|asked| !asked.contains("ada/")));
    }

    #[test]
    fn the_picture_of_the_bench_goes_with_the_project() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.picture = Some(picture(1));
        let published = publish(&mut github, &ada, &work).unwrap();
        assert!(published.pictured && published.changed);
        work.project = published.project;
        assert_eq!(github.bytes("ada/blink", PREVIEW), Some(&picture(1)[..]));
        let readme = &github.files("ada/blink").unwrap()["README.md"];
        let shown = "# Blink\n\n![The bench of Blink](preview.png)\n\nA circuit";
        assert!(readme.starts_with(shown), "{readme}");

        // Anyone reads it, with no account, from where files are as they are.
        let at = Repository::parse("ada/blink").unwrap();
        let request = preview(&at);
        let there = "https://raw.githubusercontent.com/ada/blink/HEAD/preview.png";
        assert_eq!((request.url.as_str(), &request.token), (there, &None));
        assert!(request.is_for_a_picture() && request.is_for_a_file());
        assert_eq!(read_preview(&github.answer(&request)), Ok(Some(picture(1))));

        // With no picture this time, the one that is there stays.
        work.picture = None;
        let after = publish(&mut github, &ada, &changed(&work)).unwrap();
        assert!(after.changed && !after.pictured);
        assert_eq!(github.bytes("ada/blink", PREVIEW), Some(&picture(1)[..]));
        // The same picture again changes nothing, and another one does.
        let mut work = changed(&work);
        work.picture = Some(picture(1));
        assert!(!publish(&mut github, &ada, &work).unwrap().changed);
        work.picture = Some(picture(2));
        assert!(publish(&mut github, &ada, &work).unwrap().changed);
        assert_eq!(github.bytes("ada/blink", PREVIEW), Some(&picture(2)[..]));
        // It follows a new name, in the README too.
        let published = publish(&mut github, &ada, &called(&work, "Dimmer")).unwrap();
        assert_eq!(published.repository.to_string(), "ada/dimmer");
        let readme = &github.files("ada/dimmer").unwrap()["README.md"];
        let shown = "# Dimmer\n\n![The bench of Dimmer](preview.png)\n\nA circuit";
        assert!(readme.starts_with(shown), "{readme}");
        let old = read_preview(&github.answer(&preview(&at)));
        assert_eq!(old, Ok(Some(picture(2))));
    }

    #[test]
    fn a_project_published_before_there_were_schematics_gets_one() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        // As the first ones were written.
        let now = github.files("ada/blink").unwrap()["README.md"].clone();
        let first = now
            .replace("\n![The schematic of Blink](schematic.svg)\n", "")
            .replace("| `schematic.svg` | The circuit, as a schematic |\n", "");
        assert!(!first.contains("schematic"), "{first}");
        github.push("ada/blink", "README.md", &first);
        github.push("ada/blink", SCHEMATIC, "old\n");

        work.picture = Some(picture(3));
        publish(&mut github, &ada, &changed(&work)).unwrap();
        let files = github.files("ada/blink").unwrap();
        assert!(files["README.md"].contains("(schematic.svg)"));
        assert!(files[SCHEMATIC].starts_with("<svg "));
    }

    #[test]
    fn a_project_published_before_there_were_pictures_gets_one() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        let at = Repository::parse("ada/blink").unwrap();
        assert_eq!(read_preview(&github.answer(&preview(&at))), Ok(None));
        assert!(!github.files("ada/blink").unwrap()["README.md"].contains(PREVIEW));

        work.picture = Some(picture(3));
        let published = publish(&mut github, &ada, &work).unwrap();
        assert!(published.pictured && published.changed);
        assert_eq!(github.bytes("ada/blink", PREVIEW), Some(&picture(3)[..]));
        // The README was the one written here: it shows the picture now.
        let readme = github.files("ada/blink").unwrap()["README.md"].clone();
        assert!(
            readme.contains("![The bench of Blink](preview.png)"),
            "{readme}"
        );

        // One somebody wrote in does not: the picture is there all the same.
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.project = publish(&mut github, &ada, &work).unwrap().project;
        github.push("ada/blink", "README.md", "Mine now\n");
        work.picture = Some(picture(3));
        publish(&mut github, &ada, &work).unwrap();
        assert_eq!(
            github.files("ada/blink").unwrap()["README.md"],
            "Mine now\n"
        );
        assert_eq!(github.bytes("ada/blink", PREVIEW), Some(&picture(3)[..]));
    }

    #[test]
    fn what_is_not_a_picture_is_not_read_as_one() {
        let none = Response {
            again: None,
            status: 404,
            body: "404: Not Found".to_owned(),
        };
        assert_eq!(read_preview(&none), Ok(None));
        let wrong = Response {
            again: None,
            status: 200,
            body: "not base64!".to_owned(),
        };
        assert!(matches!(
            read_preview(&wrong),
            Err(Problem::Unexpected { .. })
        ));
        let slow = Response {
            again: None,
            status: 429,
            body: "Too Many Requests".to_owned(),
        };
        assert_eq!(read_preview(&slow), Err(Problem::Busy(None)));
    }

    #[test]
    fn a_project_let_go_keeps_its_repository_and_only_loses_the_topic() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut work = blink();
        work.picture = Some(picture(1));
        publish(&mut github, &ada, &work).unwrap();
        // Publishing it did not put it in the gallery: its author did.
        assert_eq!(github.topics("ada/blink"), ["protobench"]);
        github.tag("ada/blink", "arduino");
        github.tag("ada/blink", GALLERY);
        let files = github.files("ada/blink").unwrap().clone();
        let history = github.history("ada/blink").to_vec();
        let about = github.about("ada/blink").map(|(about, _)| about.to_owned());

        let released = release(&mut github, &ada, "ada/blink").unwrap();
        assert_eq!(released.to_string(), "ada/blink");
        // Every file and every commit is there, and the topics of its owner.
        assert_eq!(github.repositories(), ["ada/blink"]);
        assert_eq!(github.files("ada/blink").unwrap(), &files);
        assert_eq!(github.history("ada/blink"), history);
        assert_eq!(github.about("ada/blink").map(|(a, _)| a.to_owned()), about);
        assert_eq!(github.topics("ada/blink"), ["arduino"]);
        // It is not listed any more, and still opens for whoever has the link.
        let found = read_found(&github.answer(&explore(None, &of(Some("ada"), "")))).unwrap();
        assert_eq!(found.found, []);
        assert!(fetch(&mut github, "ada/blink", None).is_ok());
        let wrote = |asked: &&String| !asked.starts_with("GET ");
        github.asked.clear();
        // Again changes nothing, and asks for nothing to be written.
        assert!(release(&mut github, &ada, "ada/blink").is_ok());
        assert_eq!(github.asked.iter().filter(wrote).count(), 0);
        assert_eq!(github.topics("ada/blink"), ["arduino"]);
    }

    #[test]
    fn letting_go_writes_only_the_topics() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        publish(&mut github, &ada, &blink()).unwrap();
        github.asked.clear();
        release(&mut github, &ada, "ada/blink").unwrap();
        let asked = ["GET /repos/ada/blink/topics", "PUT /repos/ada/blink/topics"];
        assert_eq!(github.asked, asked);

        // What is not there any more has nothing to take off.
        github.delete("ada/blink");
        assert!(release(&mut github, &ada, "ada/blink").is_ok());
        // And what the account may not write to is said, and stays listed.
        let bob = account(&mut github, "bob");
        publish(&mut github, &bob, &blink()).unwrap();
        let reader = Account {
            token: github.connect_to_read("bob"),
            ..bob.clone()
        };
        let refused = release(&mut github, &reader, "bob/blink");
        assert_eq!(refused, Err(Problem::NotAllowed));
        assert_eq!(
            release(&mut github, &ada, "bob/blink"),
            Err(Problem::NotAllowed)
        );
        assert_eq!(github.topics("bob/blink"), ["protobench"]);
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
        assert_eq!(
            publish(&mut github, &ada, &blink()),
            Err(Problem::Busy(None))
        );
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
        assert_eq!(busy, Err(Problem::Busy(None)));
    }

    #[test]
    fn a_file_as_it_is_takes_nothing_a_browser_asks_leave_for() {
        let mut flow = Fetch::new(Repository::parse("ada/blink").unwrap(), None);
        let first = flow.start();
        assert!(!first.is_for_a_file());
        let limited = Response {
            again: None,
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
            again: None,
            status: 429,
            body: "Too Many Requests".to_owned(),
        };
        assert!(matches!(flow.answer(&slow), Err(Problem::Busy(None))));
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
        let names = |github: &mut GitHub, whose: Option<&str>, words: &str| {
            let found = read_found(&github.answer(&explore(None, &of(whose, words)))).unwrap();
            let names = found.found.iter().map(|found| found.repository.to_string());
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
        let request = explore(Some(&ada), &of(Some("ada"), "luz user:bob  é"));
        assert_eq!(
            request.url,
            "https://api.github.com/search/repositories?q=topic%3Aprotobench%20user%3Aada%20luz\
             %20userbob%20%C3%A9&sort=updated&order=desc&per_page=30&page=1"
        );
        assert_eq!(request.token.as_deref(), Some(ada.token.as_str()));
        let found = read_found(&github.answer(&request)).unwrap();
        assert_eq!(found.found, []);
    }

    #[test]
    fn a_long_list_comes_a_page_at_a_time_and_ends() {
        let mut github = GitHub::new();
        for n in 0..70 {
            github.hold_up("grace", &format!("lamp-{n:02}"), None);
        }
        let mut seen = Vec::new();
        for page in 1..=3 {
            let search = Search {
                page,
                ..of(None, "")
            };
            let listing = read_found(&github.answer(&explore(None, &search))).unwrap();
            assert_eq!(listing.total, 70);
            assert_eq!(listing.goes_on(page), page < 3);
            seen.extend(
                listing
                    .found
                    .iter()
                    .map(|found| found.repository.to_string()),
            );
        }
        assert_eq!(seen.len(), 70);
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 70);
        // The most starred first, when that is what is asked.
        github.star("grace/lamp-07", 12);
        github.star("grace/lamp-31", 40);
        let search = Search {
            by_stars: true,
            ..of(None, "")
        };
        let listing = read_found(&github.answer(&explore(None, &search))).unwrap();
        let first: Vec<(&str, u64)> = listing.found[..2]
            .iter()
            .map(|found| (found.repository.name.as_str(), found.stars))
            .collect();
        assert_eq!(first, [("lamp-31", 40), ("lamp-07", 12)]);
    }

    #[test]
    fn a_repository_is_a_project_only_when_its_project_opens() {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        publish(&mut github, &ada, &blink()).unwrap();
        // The topic and the name, and something else altogether.
        github.hold_up("grace", "protobench", None);
        github.hold_up("grace", "broken", Some("{\"format\": 1}"));
        let mut read = |at: &str| {
            let request = sheet(&Repository::parse(at).unwrap());
            assert!(request.is_for_a_file() && request.token.is_none());
            read_sheet(&github.answer(&request)).unwrap()
        };
        let blink = Sheet {
            name: "Blink".to_owned(),
            parts: 3,
            has_code: true,
        };
        assert_eq!(read("ada/blink"), Some(blink));
        assert_eq!(read("grace/protobench"), None);
        assert_eq!(read("grace/broken"), None);
        // Being told to wait says nothing of what it is.
        let slow = Response {
            again: Some(90),
            status: 429,
            body: "Too Many Requests".to_owned(),
        };
        assert_eq!(read_sheet(&slow), Err(Problem::Busy(Some(90))));
    }

    #[test]
    fn what_a_repository_says_of_itself_is_shown_only_when_its_owner_wrote_it() {
        let found = |about: &str| Found {
            repository: Repository::parse("ada/blink").unwrap(),
            about: about.to_owned(),
            stars: 0,
            changed: None,
        };
        assert_eq!(found("Blink: a circuit made with Protobench").words(), None);
        assert_eq!(found(" ").words(), None);
        assert_eq!(found("For the hall").words(), Some("For the hall"));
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
                picture: None,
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
