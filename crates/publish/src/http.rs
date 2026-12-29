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
}

impl Method {
    /// Its name on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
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

    /// Whether it asks for a picture. An answer is text, and a picture is
    /// not: whatever sends this writes the bytes that come back as base64,
    /// and [`crate::read_preview`] reads them.
    pub fn is_for_a_picture(&self) -> bool {
        let path = self.url.strip_prefix(FILES);
        path.is_some_and(|path| path.ends_with(&format!("/{}", crate::PREVIEW)))
    }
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
