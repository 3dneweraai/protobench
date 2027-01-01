use std::fmt;

use protobench_library::NotThis;

use crate::http::Response;

/// Why something could not be done on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Nothing came back: there is no network, or GitHub is down.
    Offline(String),
    /// GitHub no longer takes this account: it has to be connected again.
    Refused,
    /// The account may not do this: what it was connected with does not let
    /// it make public repositories.
    NotAllowed,
    /// Too many requests: GitHub asks to wait, until this moment when it says
    /// one, in seconds since 1970.
    Busy(Option<u64>),
    /// There is no project at that address.
    NotFound(String),
    /// What is there is not a project Protobench can open, and why.
    NotAProject(String),
    /// There is no library there, or not one that can be read with what was
    /// asked with: GitHub does not say which.
    NoLibrary(String),
    /// What is there is not a library, or not the one that was named, and why.
    NotALibrary(String),
    /// That library says something that is not known here, as one for a newer
    /// Protobench does, in words.
    ANewerLibrary(String),
    /// That is not the address of a repository.
    NotAnAddress(String),
    /// Every name tried for the repository was taken.
    NoName(String),
    /// The repository a project names is no longer one of the account's: it
    /// was deleted, or given to someone else.
    Gone(String),
    /// The repository is someone else's, and only its owner changes it.
    NotYours(String),
    /// Another version of the project has that name already.
    Taken(String),
    /// There is no room on this computer to write it down.
    NoRoom,
    /// The person said no, on GitHub.
    Denied,
    /// The code ran out before it was typed.
    Expired,
    /// GitHub answered something this does not know what to do with.
    Unexpected {
        /// The status.
        status: u16,
        /// The start of what it said.
        said: String,
    },
}

impl Problem {
    /// What an answer that is not the one hoped for means.
    pub(crate) fn of(response: &Response) -> Self {
        let said = said(response);
        let limited = said.to_lowercase().contains("rate limit");
        match response.status {
            401 => Self::Refused,
            429 => Self::Busy(response.again),
            403 if limited => Self::Busy(response.again),
            403 => Self::NotAllowed,
            status => Self::Unexpected { status, said },
        }
    }
}

/// What GitHub said went wrong, cut short.
fn said(response: &Response) -> String {
    let value: Option<serde_json::Value> = serde_json::from_str(&response.body).ok();
    let message = value
        .as_ref()
        .and_then(|v| v.get("message"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or(&response.body);
    message.chars().take(160).collect()
}

impl From<NotThis> for Problem {
    fn from(wrong: NotThis) -> Self {
        match wrong {
            NotThis::Newer(why) => Self::ANewerLibrary(why),
            wrong => Self::NotALibrary(wrong.to_string()),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline(why) => write!(f, "GitHub could not be reached: {why}"),
            Self::Refused => f.write_str("GitHub no longer takes this account: connect it again"),
            Self::NotAllowed => f.write_str(
                "this account may not make public repositories with what it was connected with",
            ),
            Self::Busy(_) => f.write_str("GitHub asks to wait: too many requests"),
            Self::NotFound(what) => write!(f, "there is no project at {what}"),
            Self::NotAProject(why) => write!(f, "that is not a Protobench project: {why}"),
            Self::NoLibrary(at) => write!(
                f,
                "there is no library at {at}, or it is private and this has no key that reads it"
            ),
            Self::NotALibrary(why) => write!(f, "that library cannot be used: {why}"),
            Self::ANewerLibrary(why) => write!(
                f,
                "that library may be for a newer Protobench than this one: {why}"
            ),
            Self::NotAnAddress(text) => {
                write!(f, "{text} is not a repository: write it as owner/name")
            }
            Self::NoName(name) => write!(f, "every repository name like {name} is taken"),
            Self::Gone(at) => write!(f, "{at} is no longer a repository of this account"),
            Self::NotYours(at) => write!(f, "{at} is not a repository of this account"),
            Self::Taken(name) => write!(f, "another version is called {name} already"),
            Self::NoRoom => f.write_str("there is no room to write it down"),
            Self::Denied => f.write_str("the connection was refused on GitHub"),
            Self::Expired => f.write_str("the code ran out before it was typed"),
            Self::Unexpected { status, said } => write!(f, "GitHub answered {status}: {said}"),
        }
    }
}

impl std::error::Error for Problem {}
