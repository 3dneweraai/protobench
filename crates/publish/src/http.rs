//! A request and its answer, as plain data. What sends them is elsewhere: a
//! thread on a desktop, `fetch` in a browser, and nothing at all in a test.

use std::fmt::{self, Write as _};

/// What a request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Reads.
    Get,
    /// Makes something new.
    Post,
    /// Puts something in the place of what was there.
    Put,
    /// Changes part of something.
    Patch,
    /// Takes something away.
    Delete,
}

impl Method {
    /// Its name on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

/// What goes with a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// JSON, for the API.
    Json(String),
    /// A form, for signing in.
    Form(String),
}

impl Body {
    /// Its text.
    pub fn text(&self) -> &str {
        match self {
            Self::Json(text) | Self::Form(text) => text,
        }
    }

    /// What kind of text it is.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Json(_) => "application/json",
            Self::Form(_) => "application/x-www-form-urlencoded",
        }
    }
}

/// A request to GitHub.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// What it does.
    pub method: Method,
    /// Where it goes.
    pub url: String,
    /// What signs it, sent as `Authorization: Bearer`.
    pub token: Option<String>,
    /// The kind of answer it wants.
    pub accept: &'static str,
    /// What goes with it.
    pub body: Option<Body>,
}

/// Where GitHub serves the files of a public repository as they are, with no
/// API in between.
pub(crate) const FILES: &str = "https://raw.githubusercontent.com";

impl Request {
    /// Whether it asks for a file as it is, from where GitHub serves those.
    /// That place answers a page only when nothing goes with the request that
    /// a browser would ask leave for first.
    pub fn is_for_a_file(&self) -> bool {
        self.url.starts_with(FILES)
    }

    /// Whether what comes back is the same for ever, as a file at a commit is:
    /// a browser that has it need not ask again.
    pub fn is_for_ever(&self) -> bool {
        let path = self.url.strip_prefix(FILES);
        let commit = path.and_then(|path| path.split('/').nth(3));
        commit.is_some_and(|at| at.len() == 40 && at.bytes().all(|b| b.is_ascii_hexdigit()))
    }

    /// The most bytes there may be in what comes back, when it is not text but
    /// a picture or a library. Whatever sends this reads no more than that and
    /// writes them as base64, for an answer is text.
    pub fn most_bytes(&self) -> Option<u64> {
        most(self)
    }

    /// Whether it asks for a picture, which [`crate::read_preview`] reads.
    pub fn is_for_a_picture(&self) -> bool {
        let path = self.url.strip_prefix(FILES);
        path.is_some_and(|path| path.ends_with(&format!("/{}", crate::PREVIEW)))
    }
}

/// How much of the answer to a request is read, where what comes back is not
/// text.
fn most(request: &Request) -> Option<u64> {
    let path = request.url.split('?').next()?;
    let is_library = path.ends_with(&format!("/{}", protobench_library::FILE));
    if is_library {
        return Some(crate::libraries::MOST);
    }
    request.is_for_a_picture().then_some(crate::LARGEST_PICTURE)
}

/// The version of the API every request asks for.
pub const VERSION: (&str, &str) = ("X-GitHub-Api-Version", "2022-11-28");

// A token never shows in a log or in what a test prints.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let signed = if self.token.is_some() { " signed" } else { "" };
        write!(f, "{} {}{signed}", self.method.name(), self.url)
    }
}

/// What came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// The status, such as 200.
    pub status: u16,
    /// The text of it.
    pub body: String,
    /// When GitHub said it answers again, in seconds since 1970, if it asked
    /// to wait.
    pub again: Option<u64>,
}

/// When GitHub answers again, in seconds since 1970, read from the headers of
/// an answer: it names a number of seconds to wait, or, when there is nothing
/// left of what it answers in an hour, the moment there is again. `now` is the
/// time, counted the same way.
pub fn answers_again(header: impl Fn(&str) -> Option<String>, now: u64) -> Option<u64> {
    let number = |name: &str| header(name)?.trim().parse::<u64>().ok();
    if let Some(seconds) = number("retry-after") {
        return Some(now.saturating_add(seconds));
    }
    (number("x-ratelimit-remaining") == Some(0))
        .then(|| number("x-ratelimit-reset"))
        .flatten()
}

/// A time as GitHub writes it, `2026-12-30T09:58:16Z`, in seconds since 1970.
pub(crate) fn seconds(text: &str) -> Option<u64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Years that start in March have their leap day at the end.
    let (years, months) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let leaps = years / 4 - years / 100 + years / 400;
    let days = years * 365 + leaps + (153 * months + 2) / 5 + day - 1;
    let since = days.checked_sub(719_468)?;
    Some(since * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// What a flow of requests wants next.
#[derive(Debug)]
pub enum Step<T> {
    /// To have this sent, and to be given the answer.
    Send(Request),
    /// The same, after waiting this many seconds.
    Wait(u32, Request),
    /// Nothing: it is over, with this.
    Done(T),
}

/// Writes a value as it goes in an address or in a form.
pub(crate) fn encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_as_github_writes_it() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2000-02-29T12:00:00Z"), Some(951_825_600));
        assert_eq!(seconds("2026-12-30T09:58:16Z"), Some(1_798_624_696));
        for wrong in ["", "yesterday", "2026-13-01T00:00:00Z", "2026-12-30"] {
            assert_eq!(seconds(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn when_github_answers_again_is_read_from_what_it_says() {
        let told = |pairs: &[(&str, &str)]| {
            let find = |name: &str| {
                let found = pairs.iter().find(|(key, _)| *key == name);
                found.map(|(_, value)| (*value).to_owned())
            };
            answers_again(find, 1_000)
        };
        assert_eq!(told(&[("retry-after", "60")]), Some(1_060));
        let spent = [
            ("x-ratelimit-remaining", "0"),
            ("x-ratelimit-reset", "2400"),
        ];
        assert_eq!(told(&spent), Some(2_400));
        // Every answer names the moment: it is no reason to wait while there
        // is something left.
        let left = [
            ("x-ratelimit-remaining", "12"),
            ("x-ratelimit-reset", "2400"),
        ];
        assert_eq!(told(&left), None);
        assert_eq!(told(&[]), None);
    }
}
