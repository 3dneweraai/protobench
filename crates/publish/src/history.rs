//! The versions of a published project. Each save of it is a commit, so they
//! are all there from the first one on, and none is ever taken away: going
//! back to one saves it again, on top of the others.

use serde_json::Value;

use crate::{
    Account, Fetch, Fetched, Problem, Publish, Published, Repository, Work,
    github::{JSON, get, picture_at, read, read_preview, unexpected},
    http::{Request, Response, Step, seconds},
};

/// How many versions GitHub is asked for at a time.
pub const VERSIONS: usize = 30;

/// One version of a project: how it was left by one save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// What it is asked for by: its commit, or its number when it is only on
    /// this computer.
    pub id: String,
    /// When it was saved, in seconds since 1970, when that is known.
    pub when: Option<u64>,
    /// Who saved it: the account, or the name they sign with when GitHub
    /// knows no account of theirs. Nobody, when it is only on this computer.
    pub by: Option<String>,
    /// What was said of it when it was saved, in one line.
    pub said: String,
    /// The version it was made from. The first one was made from none.
    pub before: Option<String>,
    /// What a person called it, when it is only on this computer. The names
    /// of those on GitHub are asked for apart: see [`crate::names`].
    pub name: Option<String>,
}

/// A page of the versions of a project. The default is the first one, and
/// [`History::next`] is the one after it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leaf {
    /// The version the first page began with. All of them are counted from
    /// it, so what is saved meanwhile does not move them.
    from: Option<String>,
    page: usize,
}

/// Some of the versions of a project, the newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    /// The ones on this page.
    pub versions: Vec<Version>,
    /// The page with the ones before these, if there may be any.
    pub next: Option<Leaf>,
}

/// Whether that is the name of a commit, and nothing that would mean
/// something else in an address.
fn is_commit(id: &str) -> bool {
    (7..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The start of the name of a commit, which is enough to tell it by.
pub(crate) fn short(id: &str) -> String {
    id.chars().take(7).collect()
}

/// The name of a version, when it can be one.
pub(crate) fn checked(repository: &Repository, version: &str) -> Result<String, Problem> {
    if is_commit(version) {
        return Ok(version.to_owned());
    }
    let asked = short(version);
    Err(Problem::NotFound(format!("{repository}, version {asked}")))
}

/// Asks for a page of the versions of a project. Anyone may: with no account
/// GitHub answers less often.
pub fn versions(repository: &Repository, account: Option<&Account>, leaf: &Leaf) -> Request {
    // Every commit counts, not only those that touched `project.json`: a new
    // program leaves that file as it was.
    let page = leaf.page.max(1);
    let mut path = format!("/repos/{repository}/commits?per_page={VERSIONS}&page={page}");
    if let Some(from) = &leaf.from {
        path.push_str("&sha=");
        path.push_str(from);
    }
    get(&path, account.map(|account| account.token.as_str()), JSON)
}

/// The versions that came, for the page that was asked for.
pub fn read_versions(
    response: &Response,
    repository: &Repository,
    leaf: &Leaf,
) -> Result<History, Problem> {
    match response.status {
        404 => return Err(Problem::NotFound(repository.to_string())),
        // A repository with nothing in it yet.
        409 => return Ok(History::default()),
        _ => {}
    }
    let value = read(response, 200)?;
    let commits = value.as_array().ok_or_else(|| unexpected(response))?;
    let versions: Vec<Version> = commits.iter().filter_map(version).collect();
    let first = versions.first().map(|version| version.id.clone());
    let from = leaf.from.clone().or(first);
    // GitHub does not say how many there are. A page that is not full is the
    // last one.
    let goes_on = commits.len() >= VERSIONS && from.is_some();
    let next = goes_on.then(|| Leaf {
        from,
        page: leaf.page.max(1) + 1,
    });
    Ok(History { versions, next })
}

/// A commit, as GitHub lists it.
fn version(commit: &Value) -> Option<Version> {
    let text = |path: &str| commit.pointer(path)?.as_str();
    let id = text("/sha").filter(|id| is_commit(id))?.to_owned();
    // Whoever pushes by hand writes anything in a commit.
    let line = |text: &str| {
        let line = text.lines().next().unwrap_or_default();
        let line = line.chars().filter(|c| !c.is_control());
        line.take(200).collect::<String>().trim().to_owned()
    };
    let by = text("/author/login").or_else(|| text("/commit/author/name"));
    let when = text("/commit/committer/date").or_else(|| text("/commit/author/date"));
    let before = text("/parents/0/sha").filter(|id| is_commit(id));
    Some(Version {
        id,
        when: when.and_then(seconds),
        by: by.map(line).filter(|by| !by.is_empty()),
        said: text("/commit/message").map(line).unwrap_or_default(),
        before: before.map(str::to_owned),
        name: None,
    })
}

/// Goes back to a version of a project: it is read as it was then and saved
/// again, a new version on top of the others. Nothing that is there is
/// written over, and what the project was until now is one of its versions
/// too, to go back to in turn.
///
/// The files the version did not have stay, and so does the README. What the
/// project is called, its license and its author stay as they are now.
#[derive(Debug)]
pub struct Restore {
    account: Account,
    repository: Repository,
    version: String,
    stage: Stage,
}

#[derive(Debug)]
enum Stage {
    /// Reading the project as it was.
    Reading(Box<Fetch>),
    /// Asking for the picture it had, to go with it.
    Picture(Box<Fetched>),
    Saving(Box<Publish>),
}

impl Restore {
    /// Gets ready to go back to that version, by the `id` the list of them
    /// gives. Only the owner of a project does.
    pub fn new(account: &Account, repository: Repository, version: &str) -> Result<Self, Problem> {
        if !repository.is_of(&account.login) {
            return Err(Problem::NotYours(repository.to_string()));
        }
        let fetch = Fetch::at(repository.clone(), version, Some(account))?;
        Ok(Self {
            account: account.clone(),
            repository,
            version: version.to_owned(),
            stage: Stage::Reading(Box::new(fetch)),
        })
    }

    /// The first request.
    pub fn start(&mut self) -> Request {
        match &mut self.stage {
            Stage::Reading(fetch) => fetch.start(),
            Stage::Picture(_) => picture_at(&self.repository, &self.version),
            Stage::Saving(publish) => publish.start(),
        }
    }

    /// Takes the answer to the last request, and says what comes next. It
    /// ends in what is there now: when that is how the version was already,
    /// nothing was saved, and `changed` is false.
    pub fn answer(&mut self, response: &Response) -> Result<Step<Published>, Problem> {
        match &mut self.stage {
            Stage::Reading(fetch) => match fetch.answer(response)? {
                Step::Send(request) => Ok(Step::Send(request)),
                Step::Wait(seconds, request) => Ok(Step::Wait(seconds, request)),
                Step::Done(fetched) => {
                    self.stage = Stage::Picture(Box::new(fetched));
                    Ok(Step::Send(self.start()))
                }
            },
            Stage::Picture(fetched) => {
                let work = Work {
                    project: fetched.project.clone(),
                    program: std::mem::take(&mut fetched.program),
                    source: fetched.source.take(),
                    // It is not worth stopping for one that did not come.
                    picture: read_preview(response).ok().flatten(),
                };
                let publish = Publish::new(&self.account, work).back_to(&self.version);
                self.stage = Stage::Saving(Box::new(publish));
                Ok(Step::Send(self.start()))
            }
            Stage::Saving(publish) => publish.answer(response),
        }
    }
}

#[cfg(test)]
mod tests {
    use protobench_engine_avr::parse_hex;
    use protobench_project::{Kind, Project};

    use super::*;
    use crate::{PREVIEW, PROJECT, fake::GitHub};

    const AT: &str = "ada/blink";

    fn at() -> Repository {
        Repository::parse(AT).unwrap()
    }

    /// The blink with a resistor of that many ohms.
    fn blink(ohms: u32) -> Work {
        let project = include_str!("../../../examples/blink/blink.json");
        let mut project = Project::read(project).unwrap();
        project.name = "Blink".to_owned();
        project.source = Some("blink.c".to_owned());
        project.repository = Some(AT.to_owned());
        project.parts[0].kind = self::ohms(ohms);
        Work {
            project,
            program: parse_hex(include_str!("../../../examples/blink/blink.hex")).unwrap(),
            source: Some(include_str!("../../../examples/blink/blink.c").to_owned()),
            picture: None,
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

    fn publish(github: &mut GitHub, account: &Account, work: &Work) -> Published {
        let mut flow = Publish::new(account, work.clone());
        let first = flow.start();
        github
            .run(first, |response| flow.answer(response))
            .0
            .unwrap()
    }

    /// A GitHub with a blink of Ada, saved with 220, 330 and 470 Ω, a minute
    /// apart.
    fn three() -> (GitHub, Account) {
        let mut github = GitHub::new();
        let ada = account(&mut github, "ada");
        let mut first = blink(220);
        first.project.repository = None;
        github.clock = 1_798_624_680;
        publish(&mut github, &ada, &first);
        for ohms in [330, 470] {
            github.clock += 60;
            publish(&mut github, &ada, &blink(ohms));
        }
        (github, ada)
    }

    fn list(github: &mut GitHub, account: Option<&Account>, leaf: &Leaf) -> History {
        let answer = github.answer(&versions(&at(), account, leaf));
        read_versions(&answer, &at(), leaf).unwrap()
    }

    fn open(
        github: &mut GitHub,
        version: &str,
        account: Option<&Account>,
    ) -> Result<Fetched, Problem> {
        let mut flow = Fetch::at(at(), version, account)?;
        let first = flow.start();
        github.run(first, |response| flow.answer(response)).0
    }

    fn restore(
        github: &mut GitHub,
        account: &Account,
        version: &str,
    ) -> Result<Published, Problem> {
        let mut flow = Restore::new(account, at(), version)?;
        let first = flow.start();
        github.run(first, |response| flow.answer(response)).0
    }

    /// The resistor of the blink, and one of that many ohms.
    fn first(project: &Project) -> Kind {
        project.parts[0].kind
    }

    fn ohms(ohms: u32) -> Kind {
        Kind::ours("resistor").with("ohms", ohms.into())
    }

    fn kept(github: &GitHub) -> Project {
        Project::read(&github.files(AT).unwrap()[PROJECT]).unwrap()
    }

    #[test]
    fn every_save_is_a_version_that_says_when_and_by_whom() {
        let (mut github, ada) = three();
        github.clock += 60;
        github.push(AT, "README.md", "Mine now\n");
        let history = list(&mut github, Some(&ada), &Leaf::default());
        assert_eq!(history.next, None);
        let told: Vec<(&str, &str, u64)> = history
            .versions
            .iter()
            .map(|v| (v.said.as_str(), v.by.as_deref().unwrap(), v.when.unwrap()))
            .collect();
        let start = 1_798_624_680;
        let all = [
            ("By hand", "Somebody", start + 180),
            ("Blink, changed in Protobench", "ada", start + 120),
            ("Blink, changed in Protobench", "ada", start + 60),
            ("Blink, from Protobench", "ada", start),
            ("Initial commit", "ada", start),
        ];
        assert_eq!(told, all);
        // Each names the one it was made from, down to the first.
        for pair in history.versions.windows(2) {
            assert_eq!(pair[0].before.as_ref(), Some(&pair[1].id));
        }
        assert_eq!(history.versions[4].before, None);
        // Anyone may look, with no account.
        assert_eq!(list(&mut github, None, &Leaf::default()), history);
    }

    #[test]
    fn a_project_is_opened_as_it_was_at_any_version() {
        let (mut github, ada) = three();
        let history = list(&mut github, Some(&ada), &Leaf::default());
        for account in [Some(&ada), None] {
            for (n, value) in [470, 330, 220].into_iter().enumerate() {
                let was = open(&mut github, &history.versions[n].id, account).unwrap();
                assert_eq!(first(&was.project), ohms(value));
                assert_eq!(was.project.repository.as_deref(), Some(AT));
                assert_eq!(was.program, blink(220).program);
                assert_eq!(was.source, blink(220).source);
            }
        }
        // There was no project in it before the first save.
        let empty = open(&mut github, &history.versions[3].id, None);
        assert!(matches!(&empty, Err(Problem::NotFound(at)) if at.starts_with("ada/blink, ver")));
        // GitHub is asked for nothing that is not the name of a commit.
        github.asked.clear();
        for wrong in [
            "",
            "HEAD",
            "main",
            "3f2a",
            "../../user",
            "3f2a1bc&x=1",
            "zzzzzzzz",
        ] {
            let missing = open(&mut github, wrong, None);
            assert!(matches!(missing, Err(Problem::NotFound(_))), "{wrong}");
        }
        assert_eq!(github.asked, [""; 0]);
        assert!(open(&mut github, "3f2a1bc", None).is_err());
    }

    #[test]
    fn hundreds_of_versions_come_a_page_at_a_time_and_none_twice() {
        let (mut github, ada) = three();
        for n in 0..250 {
            let text = blink(1_000 + n).project.write().unwrap();
            github.push(AT, PROJECT, &text);
        }
        let (mut leaf, mut all, mut pages) = (Leaf::default(), Vec::new(), 0);
        loop {
            let history = list(&mut github, Some(&ada), &leaf);
            assert!(history.versions.len() <= VERSIONS);
            all.extend(history.versions);
            pages += 1;
            // What is saved while they are being read does not move them.
            github.push(AT, "photo.txt", &pages.to_string());
            match history.next {
                Some(next) => leaf = next,
                None => break,
            }
        }
        assert_eq!((all.len(), pages), (254, 9));
        let mut ids: Vec<&str> = all.iter().map(|version| version.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 254);
        assert_eq!(all[253].said, "Initial commit");
        let old = open(&mut github, &all[200].id, Some(&ada)).unwrap();
        assert_eq!(first(&old.project), ohms(1_049));
    }

    #[test]
    fn a_page_that_is_just_full_is_followed_by_one_with_nothing() {
        let (mut github, _) = three();
        for n in 0..26 {
            github.push(AT, "photo.txt", &n.to_string());
        }
        let first = list(&mut github, None, &Leaf::default());
        assert_eq!(first.versions.len(), 30);
        let last = list(&mut github, None, &first.next.unwrap());
        assert_eq!(last, History::default());
    }

    #[test]
    fn going_back_is_one_more_version_on_top_of_all_there_are() {
        let (mut github, ada) = three();
        let before = list(&mut github, Some(&ada), &Leaf::default()).versions;
        let old = before[2].id.clone();
        github.clock += 60;
        let done = restore(&mut github, &ada, &old).unwrap();
        assert!(done.changed && !done.is_new);
        assert_eq!(first(&done.project), ohms(220));
        assert_eq!(kept(&github), done.project);

        let after = list(&mut github, Some(&ada), &Leaf::default()).versions;
        assert_eq!(after[1..], before);
        assert_eq!(after[0].said, format!("Blink, back to {old}"));
        assert_eq!(after[0].before.as_ref(), Some(&before[0].id));
        // What it was until then is there to go back to.
        restore(&mut github, &ada, &before[0].id).unwrap();
        assert_eq!(first(&kept(&github)), ohms(470));
        // To where it is already, nothing is saved.
        let same = restore(&mut github, &ada, &before[0].id).unwrap();
        assert!(!same.changed);
        assert_eq!(github.history(AT).len(), 6);
    }

    #[test]
    fn going_back_brings_the_program_and_the_picture_and_leaves_the_rest() {
        let (mut github, ada) = three();
        let mut work = blink(470);
        work.picture = Some(vec![0x89, b'P', 1]);
        publish(&mut github, &ada, &work);
        let old = list(&mut github, Some(&ada), &Leaf::default()).versions[0].clone();
        work.picture = Some(vec![0x89, b'P', 2]);
        work.program[0] ^= 1;
        work.source = Some("// Another\n".to_owned());
        publish(&mut github, &ada, &work);
        github.push(AT, "README.md", "Mine now\n");
        github.push(AT, "photo.txt", "A photo\n");

        restore(&mut github, &ada, &old.id).unwrap();
        let files = github.files(AT).unwrap();
        assert_eq!(parse_hex(&files["blink.hex"]).unwrap(), blink(470).program);
        assert_eq!(files["blink.c"], blink(470).source.unwrap());
        assert_eq!(files["README.md"], "Mine now\n");
        assert_eq!(files["photo.txt"], "A photo\n");
        assert_eq!(github.bytes(AT, PREVIEW), Some(&[0x89, b'P', 1][..]));
    }

    #[test]
    fn going_back_does_not_take_the_name_or_the_address_back() {
        let (mut github, ada) = three();
        let old = list(&mut github, Some(&ada), &Leaf::default()).versions[2].clone();
        let mut lamp = blink(470);
        lamp.project.name = "Lamp".to_owned();
        lamp.project.author = Some("Ada".to_owned());
        let lamp = publish(&mut github, &ada, &lamp);
        assert_eq!(lamp.repository.to_string(), "ada/lamp");
        // Asked for under the address it had, as a list read before would.
        let done = restore(&mut github, &ada, &old.id).unwrap();
        assert_eq!(done.repository.to_string(), "ada/lamp");
        assert_eq!(done.project.name, "Lamp");
        assert_eq!(done.project.author.as_deref(), Some("Ada"));
        assert_eq!(done.rename, None);
        assert_eq!(first(&done.project), ohms(220));
        assert_eq!(github.repositories(), ["ada/lamp"]);
    }

    #[test]
    fn an_old_version_opens_and_one_that_is_broken_says_so_and_can_be_left_behind() {
        let (mut github, ada) = three();
        // As it was written by the first Protobench, and by hand, badly.
        let early = include_str!("../../../examples/blink/blink.json");
        assert!(early.contains("\"format\": 1,"));
        github.push(AT, PROJECT, early);
        github.push(AT, PROJECT, "{ \"format\": 2, \"name\": ");
        let versions = list(&mut github, Some(&ada), &Leaf::default()).versions;
        let broken = open(&mut github, &versions[0].id, Some(&ada));
        assert!(matches!(broken, Err(Problem::NotAProject(_))), "{broken:?}");
        // It is not gone back to either, and nothing is saved.
        let refused = restore(&mut github, &ada, &versions[0].id);
        assert!(matches!(refused, Err(Problem::NotAProject(_))));
        assert_eq!(github.history(AT).len(), 6);

        let old = open(&mut github, &versions[1].id, Some(&ada)).unwrap();
        assert_eq!(old.project.format, 1);
        // From the broken one, the old one is a way out: written as of now.
        let done = restore(&mut github, &ada, &versions[1].id).unwrap();
        assert_eq!(done.repository.to_string(), AT);
        assert_eq!(kept(&github).format, protobench_project::FORMAT);
        assert_eq!(kept(&github).parts, old.project.parts);
    }

    #[test]
    fn only_its_owner_takes_a_project_back() {
        let (mut github, ada) = three();
        let bob = account(&mut github, "bob");
        let old = list(&mut github, Some(&bob), &Leaf::default()).versions[2].clone();
        github.asked.clear();
        let refused = restore(&mut github, &bob, &old.id);
        assert_eq!(refused, Err(Problem::NotYours(AT.to_owned())));
        // Nor is it copied to the account of whoever asked.
        assert_eq!(github.asked, [""; 0]);
        assert_eq!(github.repositories(), [AT]);
        // Nobody's token but Ada's writes there.
        let revoked = Account {
            token: "ghp_old".to_owned(),
            ..ada
        };
        let refused = restore(&mut github, &revoked, &old.id);
        assert_eq!(refused, Err(Problem::Refused));
        assert_eq!(github.history(AT).len(), 4);
    }

    #[test]
    fn when_github_asks_to_wait_nothing_is_half_done() {
        let (mut github, ada) = three();
        let old = list(&mut github, Some(&ada), &Leaf::default()).versions[2].clone();
        let there = github.files(AT).unwrap().clone();
        // However far it got when GitHub stopped answering.
        for answers in 0.. {
            github.limited = false;
            let mut flow = Restore::new(&ada, at(), &old.id).unwrap();
            let mut request = flow.start();
            let mut done = None;
            for _ in 0..answers {
                match flow.answer(&github.answer(&request)).unwrap() {
                    Step::Send(next) | Step::Wait(_, next) => request = next,
                    Step::Done(published) => {
                        done = Some(published);
                        break;
                    }
                }
            }
            if let Some(done) = done {
                assert!(answers > 8, "{answers}");
                assert!(done.changed);
                break;
            }
            github.limited = true;
            github.again = Some(2_000);
            // A picture that does not come is not waited for, and comes from
            // where nothing is counted.
            if !request.is_for_a_picture() {
                let refused = flow.answer(&github.answer(&request)).map(|_| ());
                assert_eq!(refused, Err(Problem::Busy(Some(2_000))), "{answers}");
            }
            assert_eq!(github.files(AT), Some(&there));
            assert_eq!(github.history(AT).len(), 4);
        }
        github.limited = true;
        let leaf = Leaf::default();
        let answer = github.answer(&versions(&at(), None, &leaf));
        let busy = Problem::Busy(Some(2_000));
        assert_eq!(read_versions(&answer, &at(), &leaf), Err(busy));
        // A version is read all the same with no account, as the files are.
        github.asked.clear();
        let was = open(&mut github, &old.id, None).unwrap();
        assert_eq!(first(&was.project), ohms(220));
        let project = format!("/{}/project.json", old.id);
        assert!(github.asked[0].contains(&project), "{:?}", github.asked);
    }

    #[test]
    fn what_github_lists_is_read_whatever_is_in_it() {
        let listed = |status: u16, body: &str| {
            let response = Response {
                status,
                body: body.to_owned(),
                again: None,
            };
            read_versions(&response, &at(), &Leaf::default())
        };
        let none = Ok(History::default());
        assert_eq!(
            listed(409, "{\"message\":\"Git Repository is empty.\"}"),
            none
        );
        assert_eq!(listed(200, "[]"), none);
        let missing = Problem::NotFound(AT.to_owned());
        assert_eq!(listed(404, "{\"message\":\"Not Found\"}"), Err(missing));
        for wrong in ["{}", "nothing", ""] {
            let answer = listed(200, wrong);
            assert!(matches!(answer, Err(Problem::Unexpected { .. })), "{wrong}");
        }
        // One with nothing but its name is a version, and one with a name
        // that is not a commit's is not.
        let odd = "[{\"sha\":\"0123456789abcdef\",\"commit\":{\"message\":\"One\\u0007\\nTwo\",\
                   \"author\":{\"name\":\" \",\"date\":\"yesterday\"}}},{\"sha\":\"../x\"},7,null]";
        let history = listed(200, odd).unwrap();
        let only = Version {
            id: "0123456789abcdef".to_owned(),
            when: None,
            by: None,
            said: "One".to_owned(),
            before: None,
            name: None,
        };
        assert_eq!(history.versions, [only]);
    }
}
