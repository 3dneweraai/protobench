//! A GitHub that lives in memory, for tests: it answers the requests this
//! crate makes the way GitHub's documentation says GitHub does, and nothing
//! leaves the machine.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{
    Problem, base64,
    http::{Method, Request, Response, Step},
};

/// The files of a commit, by name. One that is not text shows here as a mark
/// that names its bytes: [`GitHub::bytes`] has them.
pub type Files = BTreeMap<String, String>;

/// What stands in a tree for a file that is not text, before the name of its
/// bytes. No text starts like this.
const BLOB: &str = "\0blob ";

/// One commit.
#[derive(Debug, Clone)]
struct Commit {
    tree: String,
    said: String,
    /// The one it goes on top of. The first has none.
    parent: Option<String>,
    /// The account it is of, or the name of someone GitHub knows no account
    /// of.
    by: Result<String, String>,
    /// In seconds since 1970.
    when: u64,
}

#[derive(Debug, Clone)]
struct Kept {
    /// As it was written when made: `Ada/Blink`.
    full: String,
    about: String,
    license: String,
    topics: Vec<String>,
    /// The commit its branch is at.
    head: String,
    commits: BTreeMap<String, Commit>,
    trees: BTreeMap<String, Files>,
    /// What its commits say, the first one first.
    history: Vec<String>,
    /// How many more times its branch is not there yet.
    missing: u32,
    /// When it was last changed: a count, not a time.
    changed: u64,
    /// When that was, in seconds since 1970, if a test said so.
    pushed: Option<u64>,
    stars: u64,
    /// Files that are not text, by the name GitHub gave their bytes.
    blobs: BTreeMap<String, Vec<u8>>,
    /// The commits that have a tag, by its name.
    tags: BTreeMap<String, String>,
    /// The tag of its last release.
    released: Option<String>,
    /// Whether only its owner sees it.
    private: bool,
}

#[derive(Debug, Clone)]
struct Holder {
    login: String,
    token: String,
    /// Whether it may make repositories.
    writes: bool,
    /// Whether it may change what a repository is called.
    renames: bool,
    refresh: Option<String>,
}

/// The pretend GitHub.
#[derive(Debug, Default)]
pub struct GitHub {
    holders: Vec<Holder>,
    kept: BTreeMap<String, Kept>,
    /// Where a repository that was renamed is asked for under its old name,
    /// and where it is now.
    moved: BTreeMap<String, String>,
    /// Every request it was sent: `GET /repos/ada/blink`.
    pub asked: Vec<String>,
    /// How many times a repository just made says its branch is not there.
    pub slow: u32,
    /// Whether it answers that there were too many requests.
    pub limited: bool,
    /// When it says it answers again, in seconds since 1970, while it does
    /// not.
    pub again: Option<u64>,
    /// Whether files as they are cannot be had, while the API answers.
    pub fileless: bool,
    /// Whether tokens it gives for a code run out, as those of an app
    /// registered from 2027 on do.
    pub expiring: bool,
    /// What time it is there, in seconds since 1970: a commit is made at it.
    pub clock: u64,
    /// The code that waits to be typed, and who typed it.
    code: Option<(String, Option<String>)>,
    count: u64,
}

fn sha(text: &str) -> String {
    let hash = |seed: u64| {
        text.bytes().fold(seed, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    };
    let (a, b, c) = (hash(0xcbf2_9ce4_8422_2325), hash(0x9e37_79b9), hash(7));
    format!("{a:016x}{b:016x}{:08x}", c & 0xffff_ffff)
}

fn tree_sha(files: &Files) -> String {
    let all: Vec<String> = files.iter().map(|(k, v)| format!("{k}\0{v}\0")).collect();
    sha(&all.concat())
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[at], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                at += 1;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn answer(status: u16, body: &Value) -> Response {
    Response {
        again: None,
        status,
        body: body.to_string(),
    }
}

/// A moment in seconds since 1970 as GitHub writes one.
fn written(seconds: u64) -> String {
    let mut days = seconds / 86_400;
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let long = [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 0;
    while days >= long[month] {
        days -= long[month];
        month += 1;
    }
    let (hour, minute) = (seconds / 3_600 % 24, seconds / 60 % 60);
    let (month, day, second) = (month + 1, days + 1, seconds % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn not_found() -> Response {
    answer(404, &json!({ "message": "Not Found" }))
}

impl GitHub {
    /// A GitHub with nothing on it.
    pub fn new() -> Self {
        Self::default()
    }

    fn token(&mut self, kind: &str) -> String {
        self.count += 1;
        format!("{kind}_{}", self.count)
    }

    /// An account, and a token that may make public repositories.
    pub fn connect(&mut self, login: &str) -> String {
        self.hold(login, true, true)
    }

    /// An account, and a token that may only read.
    pub fn connect_to_read(&mut self, login: &str) -> String {
        self.hold(login, false, false)
    }

    /// An account, and a token that may write to its repositories and make
    /// new ones, and may not change what one is called.
    pub fn connect_to_write(&mut self, login: &str) -> String {
        self.hold(login, true, false)
    }

    fn hold(&mut self, login: &str, writes: bool, renames: bool) -> String {
        let token = self.token("ghp");
        self.holders.push(Holder {
            login: login.to_owned(),
            token: token.clone(),
            writes,
            renames,
            refresh: None,
        });
        token
    }

    /// Takes a token back: GitHub no longer knows it.
    pub fn revoke(&mut self, token: &str) {
        self.holders.retain(|holder| holder.token != token);
    }

    /// The person typed the code that was shown, signed in as `login`.
    pub fn approve(&mut self, login: &str) {
        if let Some((_, by)) = &mut self.code {
            *by = Some(login.to_owned());
        }
    }

    /// The files a repository has now.
    pub fn files(&self, repository: &str) -> Option<&Files> {
        let kept = self.kept.get(&repository.to_lowercase())?;
        kept.files_at(None)
    }

    /// The bytes of a file of a repository that is not text.
    pub fn bytes(&self, repository: &str, path: &str) -> Option<&[u8]> {
        let kept = self.kept.get(&repository.to_lowercase())?;
        kept.bytes(self.files(repository)?.get(path)?)
    }

    /// What the commits of a repository say, the first one first.
    pub fn history(&self, repository: &str) -> &[String] {
        let kept = self.kept.get(&repository.to_lowercase());
        kept.map_or(&[], |kept| &kept.history)
    }

    /// The topics of a repository.
    pub fn topics(&self, repository: &str) -> &[String] {
        let kept = self.kept.get(&repository.to_lowercase());
        kept.map_or(&[], |kept| &kept.topics)
    }

    /// What a repository says it is, and the license it was made with.
    pub fn about(&self, repository: &str) -> Option<(&str, &str)> {
        let kept = self.kept.get(&repository.to_lowercase())?;
        Some((&kept.about, &kept.license))
    }

    /// Every repository there is.
    pub fn repositories(&self) -> Vec<&str> {
        self.kept.values().map(|kept| kept.full.as_str()).collect()
    }

    /// Someone commits a file by hand, as with `git push`.
    pub fn push(&mut self, repository: &str, path: &str, text: &str) {
        let mut files = self.files(repository).cloned().unwrap_or_default();
        files.insert(path.to_owned(), text.to_owned());
        self.count += 1;
        let (count, when) = (self.count, self.clock);
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.commit(files, "By hand", Err("Somebody".to_owned()), count, when);
        }
    }

    /// The same, of a file that is not text.
    pub fn push_bytes(&mut self, repository: &str, path: &str, bytes: &[u8]) {
        let name = sha(&base64::encode(bytes));
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.blobs.insert(name.clone(), bytes.to_vec());
        }
        self.push(repository, path, &format!("{BLOB}{name}"));
    }

    /// Someone releases what a repository has now, under this tag.
    pub fn release(&mut self, repository: &str, tag: &str) {
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.tags.insert(tag.to_owned(), kept.head.clone());
            kept.released = Some(tag.to_owned());
        }
    }

    /// Someone makes a repository private: it is there for its owner alone.
    pub fn hide(&mut self, repository: &str) {
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.private = true;
        }
    }

    /// Someone deletes a repository.
    pub fn delete(&mut self, repository: &str) {
        let key = repository.to_lowercase();
        self.kept.remove(&key);
        self.moved.retain(|_, now| *now != key);
    }

    /// Someone gives a repository another name, on GitHub. Whether it could
    /// be done: a name that another one has is not given.
    pub fn rename(&mut self, repository: &str, name: &str) -> bool {
        let old = repository.to_lowercase();
        let Some((owner, _)) = old.split_once('/') else {
            return false;
        };
        let new = format!("{owner}/{name}").to_lowercase();
        if new == old {
            // Only how its letters are written.
            if let Some(kept) = self.kept.get_mut(&old) {
                kept.full = format!("{}/{name}", kept.full.split('/').next().unwrap_or(owner));
            }
            return self.kept.contains_key(&old);
        }
        if self.kept.contains_key(&new) {
            return false;
        }
        let Some(mut kept) = self.kept.remove(&old) else {
            return false;
        };
        kept.full = format!("{}/{name}", kept.full.split('/').next().unwrap_or(owner));
        self.kept.insert(new.clone(), kept);
        // Whoever asks for the old name is sent on, and so is whoever asked
        // for a name it had before that. A name in use again leads nowhere.
        self.moved.remove(&new);
        for now in self.moved.values_mut().filter(|now| **now == old) {
            now.clone_from(&new);
        }
        self.moved.insert(old, new);
        true
    }

    /// Someone gives a repository to another account. Whoever asks for it
    /// where it was is sent on.
    pub fn give(&mut self, repository: &str, login: &str) {
        let old = repository.to_lowercase();
        let Some((_, name)) = repository.split_once('/') else {
            return;
        };
        let Some(mut kept) = self.kept.remove(&old) else {
            return;
        };
        let name = kept.full.split('/').nth(1).unwrap_or(name).to_owned();
        kept.full = format!("{login}/{name}");
        let new = kept.full.to_lowercase();
        self.kept.insert(new.clone(), kept);
        self.moved.insert(old, new);
    }

    /// Someone put a repository up by themselves, with the topic of
    /// Protobench on it, and in it this `project.json` or none.
    pub fn hold_up(&mut self, owner: &str, name: &str, project: Option<&str>) {
        self.count += 1;
        let mut kept = Kept {
            full: format!("{owner}/{name}"),
            about: String::new(),
            license: String::new(),
            topics: vec![crate::TOPIC.to_owned()],
            head: String::new(),
            commits: BTreeMap::new(),
            trees: BTreeMap::new(),
            history: Vec::new(),
            missing: 0,
            changed: self.count,
            pushed: None,
            stars: 0,
            blobs: BTreeMap::new(),
            tags: BTreeMap::new(),
            released: None,
            private: false,
        };
        let project = project.map(|text| (crate::PROJECT.to_owned(), text.to_owned()));
        let readme = ("README.md".to_owned(), format!("# {name}\n"));
        let files = [readme].into_iter().chain(project).collect();
        let by = Ok(owner.to_owned());
        kept.commit(files, "By hand", by, self.count, self.clock);
        self.kept.insert(kept.full.to_lowercase(), kept);
    }

    /// People star a repository.
    pub fn star(&mut self, repository: &str, stars: u64) {
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.stars = stars;
        }
    }

    /// Someone writes what a repository is, on its page.
    pub fn describe(&mut self, repository: &str, about: &str) {
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            about.clone_into(&mut kept.about);
        }
    }

    /// A repository was last written to at that moment, in seconds since
    /// 1970.
    pub fn date(&mut self, repository: &str, pushed: u64) {
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.pushed = Some(pushed);
        }
    }

    /// Someone puts a tag on a commit, by hand.
    pub fn mark(&mut self, repository: &str, commit: &str, tag: &str) {
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.tags.insert(tag.to_owned(), commit.to_owned());
        }
    }

    /// Someone puts a topic on a repository, by hand.
    pub fn tag(&mut self, repository: &str, topic: &str) {
        if let Some(kept) = self.kept.get_mut(&repository.to_lowercase()) {
            kept.topics.push(topic.to_lowercase());
        }
    }

    /// Runs a flow of requests to its end against this, without waiting where
    /// it asks to. Answers what it ended with, and how often it asked to wait.
    pub fn run<T>(
        &mut self,
        first: Request,
        mut answer: impl FnMut(&Response) -> Result<Step<T>, Problem>,
    ) -> (Result<T, Problem>, u32) {
        let (mut request, mut waits) = (first, 0);
        loop {
            match answer(&self.answer(&request)) {
                Ok(Step::Send(next)) => request = next,
                Ok(Step::Wait(_, next)) => {
                    waits += 1;
                    request = next;
                }
                Ok(Step::Done(done)) => return (Ok(done), waits),
                Err(problem) => return (Err(problem), waits),
            }
        }
    }

    fn holder(&self, request: &Request) -> Option<&Holder> {
        let token = request.token.as_deref()?;
        self.holders.iter().find(|holder| holder.token == token)
    }

    /// Answers a request.
    pub fn answer(&mut self, request: &Request) -> Response {
        let address = request.url.as_str();
        if let Some(path) = address.strip_prefix("https://raw.githubusercontent.com") {
            return self.file(path, request.most_bytes().is_some());
        }
        let api = address.strip_prefix("https://api.github.com");
        let site = address.strip_prefix("https://github.com");
        let (path, query) = api
            .or(site)
            .unwrap_or(address)
            .split_once('?')
            .map_or((api.or(site).unwrap_or(address), ""), |(path, query)| {
                (path, query)
            });
        self.asked.push(format!("{} {path}", request.method.name()));
        if self.limited {
            let said = "API rate limit exceeded for this user.";
            return Response {
                again: self.again,
                ..answer(403, &json!({ "message": said }))
            };
        }
        if site.is_some() {
            return self.sign_in(path, request);
        }
        if request.token.is_some() && self.holder(request).is_none() {
            return answer(401, &json!({ "message": "Bad credentials" }));
        }
        let body: Value = request
            .body
            .as_ref()
            .and_then(|body| serde_json::from_str(body.text()).ok())
            .unwrap_or(Value::Null);
        let pieces: Vec<&str> = path.trim_matches('/').split('/').collect();
        match (request.method, pieces.as_slice()) {
            (Method::Get, ["user"]) => match self.holder(request) {
                Some(holder) => answer(200, &json!({ "login": holder.login })),
                None => answer(401, &json!({ "message": "Requires authentication" })),
            },
            (Method::Post, ["user", "repos"]) => self.create(request, &body),
            (Method::Get, ["search", "repositories"]) => self.search(query),
            (method, ["repos", owner, name, rest @ ..]) => {
                let mut key = format!("{owner}/{name}").to_lowercase();
                // What reads is sent on from a name that was left, and
                // follows. What writes is not: it has to know the address.
                if method == Method::Get
                    && let Some(now) = self.moved.get(&key)
                {
                    key.clone_from(now);
                }
                let reader = self.holder(request).map(|holder| holder.login.as_str());
                let is_owner = reader.is_some_and(|login| login.eq_ignore_ascii_case(owner));
                let kept = self.kept.get(&key);
                if kept.is_none_or(|kept| kept.private && !is_owner) {
                    return not_found();
                }
                let refused = || {
                    let said = "Resource not accessible by personal access token";
                    answer(403, &json!({ "message": said }))
                };
                if method != Method::Get {
                    let owns =
                        |holder: &Holder| holder.writes && holder.login.eq_ignore_ascii_case(owner);
                    if !self.holder(request).is_some_and(owns) {
                        return refused();
                    }
                }
                if method == Method::Patch && rest.is_empty() {
                    if !self.holder(request).is_some_and(|holder| holder.renames) {
                        return refused();
                    }
                    return self.change(&key, &body);
                }
                self.count += 1;
                let now = Now {
                    count: self.count,
                    clock: self.clock,
                    login: self.holder(request).map(|holder| holder.login.clone()),
                };
                let Some(kept) = self.kept.get_mut(&key) else {
                    return not_found();
                };
                kept.answer(method, rest, query, &body, &now)
            }
            _ => not_found(),
        }
    }

    /// A file as it is, from where GitHub serves those: `/owner/name/HEAD/file`,
    /// or with the name of a commit in the place of `HEAD`.
    /// It is not the API, and does not count what the API counts.
    /// A picture is bytes, and comes written as base64: that is what
    /// whatever sends a request for one makes of them.
    fn file(&mut self, path: &str, is_picture: bool) -> Response {
        self.asked.push(format!("GET file {path}"));
        if self.fileless {
            return answer(429, &json!({ "message": "Too Many Requests" }));
        }
        let pieces: Vec<&str> = path.trim_matches('/').split('/').collect();
        let found = match pieces.as_slice() {
            [owner, name, version, file @ ..] if !file.is_empty() => {
                let file = file.join("/");
                let mut at = format!("{owner}/{name}").to_lowercase();
                if let Some(now) = self.moved.get(&at) {
                    at.clone_from(now);
                }
                let version = Some(*version).filter(|version| *version != "HEAD");
                let kept = self.kept.get(&at).filter(|kept| !kept.private);
                let files = kept.and_then(|kept| kept.files_at(version));
                let text = files.and_then(|files| files.get(&file));
                let bytes = kept.zip(text).and_then(|(kept, text)| kept.bytes(text));
                let bytes = bytes.map(base64::encode);
                let text = text.filter(|text| !text.starts_with(BLOB));
                if is_picture {
                    bytes.or_else(|| text.map(|text| base64::encode(text.as_bytes())))
                } else {
                    text.cloned()
                }
            }
            _ => None,
        };
        match found {
            Some(text) => Response {
                again: None,
                status: 200,
                body: text,
            },
            None => Response {
                again: None,
                status: 404,
                body: "404: Not Found".to_owned(),
            },
        }
    }

    /// Changes what a repository says of itself: its name, and what it is.
    fn change(&mut self, key: &str, body: &Value) -> Response {
        let text = |name: &str| body.get(name).and_then(Value::as_str);
        if let Some(name) = text("name")
            && !self.rename(key, name)
        {
            let said = "name already exists on this account";
            let errors = json!([{ "resource": "Repository", "field": "name", "message": said }]);
            return answer(
                422,
                &json!({ "message": "Validation Failed", "errors": errors }),
            );
        }
        let now = self.moved.get(key).map_or(key, String::as_str).to_owned();
        self.count += 1;
        let count = self.count;
        let Some(kept) = self.kept.get_mut(&now) else {
            return not_found();
        };
        if let Some(about) = text("description") {
            about.clone_into(&mut kept.about);
        }
        kept.changed = count;
        answer(
            200,
            &json!({ "full_name": kept.full, "default_branch": "main" }),
        )
    }

    fn create(&mut self, request: &Request, body: &Value) -> Response {
        let Some(holder) = self.holder(request).cloned() else {
            return answer(401, &json!({ "message": "Requires authentication" }));
        };
        if !holder.writes {
            let said = "Resource not accessible by personal access token";
            return answer(403, &json!({ "message": said }));
        }
        let text = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or_default();
        let name = text("name");
        let full = format!("{}/{name}", holder.login);
        let key = full.to_lowercase();
        if name.is_empty() || self.kept.contains_key(&key) {
            let said = "Repository creation failed.";
            return answer(422, &json!({ "message": said }));
        }
        self.count += 1;
        let mut kept = Kept {
            full: full.clone(),
            about: text("description").to_owned(),
            license: text("license_template").to_owned(),
            topics: Vec::new(),
            head: String::new(),
            commits: BTreeMap::new(),
            trees: BTreeMap::new(),
            history: Vec::new(),
            missing: self.slow,
            changed: self.count,
            pushed: None,
            stars: 0,
            blobs: BTreeMap::new(),
            tags: BTreeMap::new(),
            released: None,
            private: false,
        };
        let first = [
            (
                "LICENSE".to_owned(),
                format!("The text of {}\n", kept.license),
            ),
            ("README.md".to_owned(), format!("# {name}\n")),
        ];
        let by = Ok(holder.login.clone());
        kept.commit(first.into(), "Initial commit", by, self.count, self.clock);
        // The name is in use again: nobody is sent on from it any more.
        self.moved.remove(&key);
        self.kept.insert(key, kept);
        answer(201, &json!({ "full_name": full, "default_branch": "main" }))
    }

    fn search(&self, query: &str) -> Response {
        let q = query.split('&').find_map(|pair| pair.strip_prefix("q="));
        let q = decoded(q.unwrap_or_default());
        let mut found: Vec<&Kept> = self.kept.values().collect();
        for word in q.split_whitespace() {
            let low = word.to_lowercase();
            if let Some(topic) = low.strip_prefix("topic:") {
                found.retain(|kept| kept.topics.iter().any(|t| t == topic));
            } else if let Some(user) = low.strip_prefix("user:") {
                found.retain(|kept| kept.full.to_lowercase().starts_with(&format!("{user}/")));
            } else {
                let has = |kept: &&Kept| {
                    kept.full.to_lowercase().contains(&low)
                        || kept.about.to_lowercase().contains(&low)
                };
                found.retain(has);
            }
        }
        found.sort_by_key(|kept| std::cmp::Reverse((kept.pushed, kept.changed)));
        let part = |name: &str| query.split('&').find_map(|pair| pair.strip_prefix(name));
        if part("sort=") == Some("stars") {
            found.sort_by_key(|kept| std::cmp::Reverse(kept.stars));
        }
        let number = |name: &str, or: usize| part(name).and_then(|n| n.parse().ok()).unwrap_or(or);
        let (per, page) = (number("per_page=", 30), number("page=", 1).max(1));
        let items: Vec<Value> = found
            .iter()
            .skip(per * (page - 1))
            .take(per)
            .map(|kept| {
                json!({
                    "full_name": kept.full, "description": kept.about,
                    "stargazers_count": kept.stars, "pushed_at": kept.pushed.map(written),
                })
            })
            .collect();
        answer(200, &json!({ "total_count": found.len(), "items": items }))
    }

    fn sign_in(&mut self, path: &str, request: &Request) -> Response {
        let form = request.body.as_ref().map(|body| body.text().to_owned());
        let form = form.unwrap_or_default();
        let field = |name: &str| {
            let pairs = form.split('&').filter_map(|pair| pair.split_once('='));
            let found = pairs.into_iter().find(|(key, _)| *key == name);
            found.map(|(_, value)| decoded(value))
        };
        if path == "/login/device/code" {
            let device = self.token("device");
            self.code = Some((device.clone(), None));
            return answer(
                200,
                &json!({
                    "device_code": device, "user_code": "WDJB-MJHT",
                    "verification_uri": "https://github.com/login/device",
                    "expires_in": 900, "interval": 5,
                }),
            );
        }
        if path != "/login/oauth/access_token" {
            return not_found();
        }
        let login = if field("grant_type").as_deref() == Some("refresh_token") {
            let given = field("refresh_token");
            let held = |holder: &Holder| holder.refresh.is_some() && holder.refresh == given;
            let Some(at) = self.holders.iter().position(held) else {
                return answer(200, &json!({ "error": "bad_refresh_token" }));
            };
            // The old pair stops working.
            self.holders.remove(at).login
        } else {
            match &self.code {
                Some((device, by)) if Some(device) == field("device_code").as_ref() => {
                    let Some(login) = by.clone() else {
                        return answer(200, &json!({ "error": "authorization_pending" }));
                    };
                    self.code = None;
                    login
                }
                _ => return answer(200, &json!({ "error": "expired_token" })),
            }
        };
        let token = self.token("ghu");
        let refresh = self.expiring.then(|| self.token("ghr"));
        self.holders.push(Holder {
            login,
            token: token.clone(),
            writes: true,
            renames: true,
            refresh: refresh.clone(),
        });
        let mut granted = json!({ "access_token": token, "token_type": "bearer", "scope": "" });
        if let Some(refresh) = refresh {
            granted["refresh_token"] = json!(refresh);
            granted["expires_in"] = json!(28_800);
            granted["refresh_token_expires_in"] = json!(15_897_600);
        }
        answer(200, &granted)
    }
}

/// Whether git takes that as the name of a tag, by the rules of
/// `git check-ref-format`.
pub(crate) fn is_tag(tag: &str) -> bool {
    let is_piece = |piece: &str| {
        let ends = piece.to_lowercase().ends_with(".lock");
        !piece.is_empty() && !piece.starts_with('.') && !ends
    };
    let is_sign = |c: char| c.is_ascii_control() || " ~^:?*[\\".contains(c);
    tag.split('/').all(is_piece)
        && !tag.contains(is_sign)
        && !tag.contains("..")
        && !tag.contains("@{")
        && !tag.starts_with('-')
        && !tag.ends_with('.')
        && tag.len() < 256
}

/// When a request came, and whose it is.
struct Now {
    count: u64,
    clock: u64,
    login: Option<String>,
}

impl Kept {
    fn commit(
        &mut self,
        files: Files,
        said: &str,
        by: Result<String, String>,
        count: u64,
        when: u64,
    ) {
        let tree = tree_sha(&files);
        self.trees.insert(tree.clone(), files);
        let name = sha(&format!("{tree}{}{said}{count}", self.head));
        let commit = Commit {
            tree,
            said: said.to_owned(),
            parent: Some(self.head.clone()).filter(|head| !head.is_empty()),
            by,
            when,
        };
        self.commits.insert(name.clone(), commit);
        self.history.push(said.to_owned());
        self.head = name;
        self.changed = count;
    }

    /// The files of a commit, or of the last one.
    fn files_at(&self, version: Option<&str>) -> Option<&Files> {
        let commit = self.commits.get(version.unwrap_or(&self.head))?;
        self.trees.get(&commit.tree)
    }

    /// The bytes of what stands in a tree for a file that is not text.
    fn bytes(&self, text: &str) -> Option<&[u8]> {
        let name = text.strip_prefix(BLOB)?;
        self.blobs.get(name).map(Vec::as_slice)
    }

    /// A page of the commits, from one of them back, the newest first.
    fn log(&self, query: &str) -> Response {
        let part = |name: &str| query.split('&').find_map(|pair| pair.strip_prefix(name));
        let number = |name: &str, or: usize| part(name).and_then(|n| n.parse().ok()).unwrap_or(or);
        let (per, page) = (number("per_page=", 30), number("page=", 1).max(1));
        let mut name = part("sha=").unwrap_or(&self.head).to_owned();
        let mut found = Vec::new();
        while let Some(commit) = self.commits.get(&name) {
            let (Ok(signed) | Err(signed)) = &commit.by;
            let login = commit
                .by
                .as_ref()
                .ok()
                .map(|login| json!({ "login": login }));
            let when = written(commit.when);
            let parents = commit.parent.iter();
            let parents: Vec<Value> = parents.map(|sha| json!({ "sha": sha })).collect();
            found.push(json!({
                "sha": name,
                "commit": {
                    "author": { "name": signed, "date": when },
                    "committer": { "name": signed, "date": when },
                    "message": commit.said,
                },
                "author": login,
                "parents": parents,
            }));
            let Some(parent) = &commit.parent else {
                break;
            };
            name.clone_from(parent);
        }
        if found.is_empty() {
            return not_found();
        }
        let page: Vec<Value> = found.into_iter().skip(per * (page - 1)).take(per).collect();
        answer(200, &Value::Array(page))
    }

    fn answer(
        &mut self,
        method: Method,
        rest: &[&str],
        query: &str,
        body: &Value,
        now: &Now,
    ) -> Response {
        let text = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or_default();
        let invalid = || answer(422, &json!({ "message": "Validation Failed" }));
        match (method, rest) {
            (Method::Get, []) => answer(
                200,
                &json!({
                    "full_name": self.full, "default_branch": "main",
                    "description": self.about, "topics": self.topics,
                }),
            ),
            (Method::Get, ["topics"]) => answer(200, &json!({ "names": self.topics })),
            (Method::Put, ["topics"]) => {
                let names = body.get("names").and_then(Value::as_array);
                let names = names.into_iter().flatten().filter_map(Value::as_str);
                self.topics = names.map(str::to_lowercase).collect();
                answer(200, &json!({ "names": self.topics }))
            }
            (Method::Get, ["branches", "main"]) => {
                if self.missing > 0 {
                    self.missing -= 1;
                    return answer(404, &json!({ "message": "Branch not found" }));
                }
                let tree = self.commits.get(&self.head).map(|commit| &commit.tree);
                answer(
                    200,
                    &json!({
                        "name": "main",
                        "commit": { "sha": self.head, "commit": { "tree": { "sha": tree } } },
                    }),
                )
            }
            (Method::Post, ["git", "trees"]) => {
                let Some(mut files) = self.trees.get(text("base_tree")).cloned() else {
                    return invalid();
                };
                let entries = body.get("tree").and_then(Value::as_array);
                for entry in entries.into_iter().flatten() {
                    let part = |key: &str| entry.get(key).and_then(Value::as_str);
                    // What is text comes as it is, and what is not by the
                    // name its bytes were given.
                    let blob = part("sha").filter(|sha| self.blobs.contains_key(*sha));
                    let content = part("content").map(str::to_owned);
                    let content = content.or_else(|| blob.map(|sha| format!("{BLOB}{sha}")));
                    let (Some(path), Some(content)) = (part("path"), content) else {
                        return invalid();
                    };
                    files.insert(path.to_owned(), content);
                }
                let tree = tree_sha(&files);
                self.trees.insert(tree.clone(), files);
                answer(201, &json!({ "sha": tree }))
            }
            (Method::Post, ["git", "blobs"]) => {
                let bytes = (text("encoding") == "base64")
                    .then(|| base64::decode(text("content")))
                    .flatten();
                let Some(bytes) = bytes else {
                    return invalid();
                };
                // The same bytes have the same name, whenever they are sent.
                let name = sha(&base64::encode(&bytes));
                self.blobs.insert(name.clone(), bytes);
                answer(201, &json!({ "sha": name }))
            }
            (Method::Post, ["git", "commits"]) => {
                let parent = body.get("parents").and_then(|p| p.get(0));
                let parent = parent.and_then(Value::as_str).unwrap_or_default();
                let (tree, message) = (text("tree"), text("message"));
                if !self.trees.contains_key(tree) || !self.commits.contains_key(parent) {
                    return invalid();
                }
                let name = sha(&format!("{tree}{parent}{message}{}", now.count));
                let commit = Commit {
                    tree: tree.to_owned(),
                    said: message.to_owned(),
                    parent: Some(parent.to_owned()),
                    by: now.login.clone().ok_or_else(String::new),
                    when: now.clock,
                };
                self.commits.insert(name.clone(), commit);
                answer(201, &json!({ "sha": name }))
            }
            (Method::Patch, ["git", "refs", "heads", "main"]) => {
                let name = text("sha");
                let Some(commit) = self.commits.get(name) else {
                    return invalid();
                };
                if commit.parent.as_ref() != Some(&self.head) {
                    let said = "Update is not a fast forward";
                    return answer(422, &json!({ "message": said }));
                }
                self.history.push(commit.said.clone());
                name.clone_into(&mut self.head);
                self.changed = now.count;
                answer(
                    200,
                    &json!({ "ref": "refs/heads/main", "object": { "sha": name } }),
                )
            }
            (Method::Get, ["commits"]) => self.log(query),
            (Method::Get, ["commits", version]) => {
                let commit = match *version {
                    "HEAD" => Some(&self.head),
                    tag => self.tags.get(tag),
                };
                commit.map_or_else(not_found, |sha| answer(200, &json!({ "sha": sha })))
            }
            (Method::Get, ["releases", "latest"]) => {
                let tag = self.released.as_ref();
                tag.map_or_else(not_found, |tag| answer(200, &json!({ "tag_name": tag })))
            }
            (Method::Get, ["tags"]) => {
                let part = |name: &str| query.split('&').find_map(|pair| pair.strip_prefix(name));
                let number = |name: &str| part(name).and_then(|n| n.parse().ok());
                let per: usize = number("per_page=").unwrap_or(30);
                let page = number("page=").unwrap_or(1).max(1);
                let tags = self.tags.iter().rev().skip(per * (page - 1)).take(per);
                let tags = tags.map(|(tag, sha)| json!({ "name": tag, "commit": { "sha": sha } }));
                answer(200, &tags.collect())
            }
            (Method::Post, ["git", "refs"]) => {
                let Some(tag) = text("ref").strip_prefix("refs/tags/") else {
                    return invalid();
                };
                if !is_tag(tag) || !self.commits.contains_key(text("sha")) {
                    return invalid();
                }
                if self.tags.contains_key(tag) {
                    return answer(422, &json!({ "message": "Reference already exists" }));
                }
                self.tags.insert(tag.to_owned(), text("sha").to_owned());
                answer(201, &json!({ "ref": text("ref") }))
            }
            (Method::Delete, ["git", "refs", "tags", tag]) => {
                if self.tags.remove(&decoded(tag)).is_none() {
                    return answer(422, &json!({ "message": "Reference does not exist" }));
                }
                Response {
                    again: None,
                    status: 204,
                    body: String::new(),
                }
            }
            (Method::Get, ["contents", path]) => {
                let version = query.split('&').find_map(|pair| pair.strip_prefix("ref="));
                let files = self.files_at(version);
                let Some(files) = files else {
                    return not_found();
                };
                if let Some(text) = files.get(*path) {
                    // What is not text comes as base64, as from what sends.
                    let bytes = self.bytes(text).map(base64::encode);
                    return Response {
                        again: None,
                        status: 200,
                        body: bytes.unwrap_or_else(|| text.clone()),
                    };
                }
                // A folder is answered as the list of what is in it.
                let mut inside: Vec<Value> = Vec::new();
                for (file, text) in files {
                    let Some(rest) = file.strip_prefix(&format!("{path}/")) else {
                        continue;
                    };
                    let (name, kind, size) = match rest.split_once('/') {
                        Some((folder, _)) => (folder, "dir", 0),
                        None => (rest, "file", text.len()),
                    };
                    if inside.last().is_none_or(|last| last["name"] != name) {
                        inside.push(json!({ "name": name, "type": kind, "size": size }));
                    }
                }
                if inside.is_empty() {
                    return not_found();
                }
                answer(200, &Value::Array(inside))
            }
            _ => not_found(),
        }
    }
}
