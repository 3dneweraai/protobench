//! Connecting an account with a code: the app shows it, the person types it
//! on GitHub, and the app asks now and then whether they did. It takes no
//! secret and no server, but GitHub does not let a page in a browser do it.

use serde_json::Value;

use crate::{
    Problem,
    http::{Body, Method, Request, Response, encoded},
};

const SITE: &str = "https://github.com";
/// The public name GitHub gave Protobench when it was registered there, as an
/// OAuth app of the organization the project belongs to. It is no secret: it
/// says who asks, and a person still has to say yes.
pub const PROTOBENCH: &str = "Ov23lirPPUIqw8rliojY";
/// What the app asks to be allowed: to make and change public repositories.
/// GitHub has nothing narrower that makes a repository.
pub const SCOPE: &str = "public_repo";

fn form(path: &str, fields: &[(&str, &str)]) -> Request {
    let pair = |(name, value): &(&str, &str)| format!("{name}={}", encoded(value));
    let fields: Vec<String> = fields.iter().map(pair).collect();
    Request {
        method: Method::Post,
        url: format!("{SITE}{path}"),
        token: None,
        accept: "application/json",
        body: Some(Body::Form(fields.join("&"))),
    }
}

/// A code to be typed on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// What the person types, such as `WDJB-MJHT`.
    pub user: String,
    /// The page where they type it.
    pub page: String,
    /// What the app asks with. It is not shown.
    pub device: String,
    /// How many seconds to leave between two questions.
    pub interval: u32,
    /// How many seconds the code lasts.
    pub lasts: u32,
}

/// Asks for a code. `client` is the public name GitHub gave the app when it
/// was registered.
pub fn ask(client: &str) -> Request {
    form(
        "/login/device/code",
        &[("client_id", client), ("scope", SCOPE)],
    )
}

fn json(response: &Response) -> Result<Value, Problem> {
    let unexpected = || Problem::Unexpected {
        status: response.status,
        said: response.body.chars().take(160).collect(),
    };
    if response.status != 200 {
        return Err(unexpected());
    }
    serde_json::from_str(&response.body).map_err(|_| unexpected())
}

/// The code GitHub gave.
pub fn read_code(response: &Response) -> Result<Code, Problem> {
    let value = json(response)?;
    let unexpected = || Problem::Unexpected {
        status: response.status,
        said: response.body.chars().take(160).collect(),
    };
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let number = |key: &str| {
        let number = value.get(key).and_then(Value::as_u64);
        number.and_then(|n| u32::try_from(n).ok())
    };
    let page = text("verification_uri").ok_or_else(unexpected)?;
    // The page is opened in a browser: it has to be GitHub's.
    if !page.starts_with("https://github.com/") {
        return Err(unexpected());
    }
    Ok(Code {
        user: text("user_code").ok_or_else(unexpected)?,
        device: text("device_code").ok_or_else(unexpected)?,
        page,
        interval: number("interval").unwrap_or(5).max(1),
        lasts: number("expires_in").unwrap_or(900),
    })
}

/// What an account was connected with.
#[derive(Clone, PartialEq, Eq)]
pub struct Grant {
    /// What signs its requests.
    pub token: String,
    /// What gets another token when this one runs out, if it does.
    pub refresh: Option<String>,
    /// How many seconds the token lasts, if it runs out.
    pub lasts: Option<u64>,
}

// A token never shows in a log or in what a test prints.
impl std::fmt::Debug for Grant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Grant")
    }
}

/// What GitHub says when asked whether the code was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Poll {
    /// Not yet.
    Pending,
    /// Not yet, and to ask less often: five seconds more between questions.
    SlowDown,
    /// Yes.
    Granted(Grant),
}

/// Asks whether the code was typed.
pub fn poll(client: &str, code: &Code) -> Request {
    let kind = "urn:ietf:params:oauth:grant-type:device_code";
    let fields = [
        ("client_id", client),
        ("device_code", code.device.as_str()),
        ("grant_type", kind),
    ];
    form("/login/oauth/access_token", &fields)
}

/// Asks for another token, with what the last one came with. A token that
/// came from a code needs no secret for it.
pub fn refresh(client: &str, refresh: &str) -> Request {
    let fields = [
        ("client_id", client),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
    ];
    form("/login/oauth/access_token", &fields)
}

/// What GitHub answered to [`poll`] or to [`refresh`].
pub fn read_poll(response: &Response) -> Result<Poll, Problem> {
    let value = json(response)?;
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    if let Some(token) = text("access_token") {
        return Ok(Poll::Granted(Grant {
            token: token.to_owned(),
            refresh: text("refresh_token").map(str::to_owned),
            lasts: value.get("expires_in").and_then(Value::as_u64),
        }));
    }
    match text("error") {
        Some("authorization_pending") => Ok(Poll::Pending),
        Some("slow_down") => Ok(Poll::SlowDown),
        Some("expired_token") => Err(Problem::Expired),
        Some("access_denied") => Err(Problem::Denied),
        // A token to refresh with that GitHub no longer knows.
        Some("bad_refresh_token") => Err(Problem::Refused),
        other => Err(Problem::Unexpected {
            status: response.status,
            said: other.unwrap_or(&response.body).chars().take(160).collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(body: &str) -> Response {
        Response {
            again: None,
            status: 200,
            body: body.to_owned(),
        }
    }

    #[test]
    fn a_code_is_asked_for_and_read() {
        let request = ask("Iv1.abc");
        assert_eq!(request.url, "https://github.com/login/device/code");
        let body = request.body.unwrap();
        assert_eq!(body.text(), "client_id=Iv1.abc&scope=public_repo");
        // What the documentation of GitHub shows.
        let code = read_code(&answer(
            r#"{"device_code":"3584d83530557fdd1f46af8289938c8ef79f9dc5","user_code":"WDJB-MJHT",
            "verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#,
        ))
        .unwrap();
        assert_eq!(code.user, "WDJB-MJHT");
        assert_eq!((code.interval, code.lasts), (5, 900));
        let request = poll("Iv1.abc", &code);
        assert_eq!(
            request.body.unwrap().text(),
            "client_id=Iv1.abc&device_code=3584d83530557fdd1f46af8289938c8ef79f9dc5\
             &grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"
        );
    }

    #[test]
    fn a_page_that_is_not_githubs_is_not_opened() {
        let code = read_code(&answer(
            r#"{"device_code":"d","user_code":"U","verification_uri":"https://example.org/login"}"#,
        ));
        assert!(matches!(code, Err(Problem::Unexpected { .. })));
    }

    #[test]
    fn every_answer_to_the_question_is_understood() {
        let read = |body: &str| read_poll(&answer(body));
        let error = |name: &str| read(&format!(r#"{{"error":"{name}"}}"#));
        assert_eq!(error("authorization_pending"), Ok(Poll::Pending));
        assert_eq!(error("slow_down"), Ok(Poll::SlowDown));
        assert_eq!(error("expired_token"), Err(Problem::Expired));
        assert_eq!(error("access_denied"), Err(Problem::Denied));
        assert_eq!(error("bad_refresh_token"), Err(Problem::Refused));
        assert!(matches!(
            error("device_flow_disabled"),
            Err(Problem::Unexpected { .. })
        ));
        let plain = r#"{"access_token":"gho_1","token_type":"bearer","scope":"public_repo"}"#;
        let Ok(Poll::Granted(grant)) = read(plain) else {
            panic!("no grant");
        };
        assert_eq!(
            (grant.token.as_str(), grant.refresh, grant.lasts),
            ("gho_1", None, None)
        );
        let expiring = r#"{"access_token":"ghu_1","expires_in":28800,"refresh_token":"ghr_1",
            "refresh_token_expires_in":15897600,"scope":"","token_type":"bearer"}"#;
        let Ok(Poll::Granted(grant)) = read(expiring) else {
            panic!("no grant");
        };
        assert_eq!(grant.refresh.as_deref(), Some("ghr_1"));
        assert_eq!(grant.lasts, Some(28_800));
        assert_eq!(format!("{grant:?}"), "Grant");
    }
}
