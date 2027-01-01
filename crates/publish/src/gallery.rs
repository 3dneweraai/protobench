//! Whether a project is in the public gallery of the site.
//!
//! There is nothing but a topic on its repository, which the site looks for
//! when it is built: `docs/gallery.md`. Publishing a project does not put it
//! there. It is put when the person says yes, and taken off when they take
//! that back.

use serde_json::{Value, json};

use crate::{
    Account, Problem, Repository,
    github::{JSON, get, read, send, unexpected},
    http::{Method, Request, Response, Step},
};

/// The topic of a project whose author said it may be in the gallery.
pub const GALLERY: &str = "protobench-gallery";

/// Asks whether a project is in the gallery, or puts it there, or takes it
/// out. It ends with whether it is there.
#[derive(Debug)]
pub struct InGallery {
    token: String,
    repository: Repository,
    /// How it is to be. With none it is only asked how it is.
    wanted: Option<bool>,
    /// Whether what it is to be was sent.
    sent: bool,
}

impl InGallery {
    /// Asks whether what is at that address is in it.
    pub fn look(account: &Account, repository: Repository) -> Self {
        Self {
            token: account.token.clone(),
            repository,
            wanted: None,
            sent: false,
        }
    }

    /// Puts it there, or takes it out.
    pub fn change(account: &Account, repository: Repository, is_in: bool) -> Self {
        Self {
            wanted: Some(is_in),
            ..Self::look(account, repository)
        }
    }

    /// The repository it is about.
    pub fn repository(&self) -> &Repository {
        &self.repository
    }

    /// How it is to be, when that is what it does.
    pub fn wanted(&self) -> Option<bool> {
        self.wanted
    }

    fn path(&self) -> String {
        format!("/repos/{}/topics", self.repository)
    }

    /// The first request: the topics the repository carries.
    pub fn start(&self) -> Request {
        get(&self.path(), Some(&self.token), JSON)
    }

    /// Takes the answer to the last request, and says what comes next.
    pub fn answer(&mut self, response: &Response) -> Result<Step<bool>, Problem> {
        let value = read(response, 200)?;
        let names = value.get("names").and_then(Value::as_array);
        let names = names.ok_or_else(|| unexpected(response))?;
        let mut names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
        let is_in = names.contains(&GALLERY);
        let Some(wanted) = self.wanted.filter(|wanted| *wanted != is_in && !self.sent) else {
            return Ok(Step::Done(is_in));
        };
        // The others are its owner's, and stay.
        if wanted {
            names.push(GALLERY);
        } else {
            names.retain(|name| *name != GALLERY);
        }
        self.sent = true;
        let body = json!({ "names": names });
        let request = send(Method::Put, &self.path(), &self.token, &body);
        Ok(Step::Send(request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::GitHub;

    fn account(token: String) -> Account {
        Account {
            login: "ada".to_owned(),
            token,
            refresh: None,
            expires: None,
        }
    }

    fn lamp() -> Repository {
        Repository::parse("ada/lamp").unwrap()
    }

    fn run(github: &mut GitHub, mut flow: InGallery) -> Result<bool, Problem> {
        let first = flow.start();
        github.run(first, |response| flow.answer(response)).0
    }

    #[test]
    fn a_project_is_in_the_gallery_only_while_its_author_says_so() {
        let mut github = GitHub::new();
        let ada = account(github.connect("ada"));
        github.hold_up("ada", "lamp", None);
        github.tag("ada/lamp", "arduino");
        let look = InGallery::look(&ada, lamp());
        assert_eq!(run(&mut github, look), Ok(false));
        // To look changes nothing.
        assert_eq!(github.asked, ["GET /repos/ada/lamp/topics"]);

        let yes = InGallery::change(&ada, lamp(), true);
        assert_eq!(run(&mut github, yes), Ok(true));
        let topics = ["protobench", "arduino", GALLERY];
        assert_eq!(github.topics("ada/lamp"), topics);
        let look = InGallery::look(&ada, lamp());
        assert_eq!(run(&mut github, look), Ok(true));

        // Said again, there is nothing to write.
        github.asked.clear();
        let yes = InGallery::change(&ada, lamp(), true);
        assert_eq!(run(&mut github, yes), Ok(true));
        assert_eq!(github.asked, ["GET /repos/ada/lamp/topics"]);

        // Taken back, only that one goes.
        let no = InGallery::change(&ada, lamp(), false);
        assert_eq!(run(&mut github, no), Ok(false));
        assert_eq!(github.topics("ada/lamp"), ["protobench", "arduino"]);
    }

    #[test]
    fn what_the_account_may_not_do_is_said() {
        let mut github = GitHub::new();
        github.hold_up("ada", "lamp", None);
        let reader = account(github.connect_to_read("ada"));
        let yes = InGallery::change(&reader, lamp(), true);
        assert_eq!(run(&mut github, yes), Err(Problem::NotAllowed));
        assert_eq!(github.topics("ada/lamp"), ["protobench"]);
        github.revoke(&reader.token);
        let yes = InGallery::change(&reader, lamp(), true);
        assert_eq!(run(&mut github, yes), Err(Problem::Refused));
    }
}
