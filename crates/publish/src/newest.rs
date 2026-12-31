//! Which release of Protobench is the newest, as GitHub tells anyone: no
//! account signs the question, and it says nothing of who asks.

use crate::{
    github::{JSON, get},
    http::{Request, Response},
};

/// Where a person gets it.
pub const RELEASES: &str = "https://github.com/3dneweraai/protobench/releases/latest";

/// Asks for it. A release that is only to be tried is never the answer.
pub fn newest() -> Request {
    get("/repos/3dneweraai/protobench/releases/latest", None, JSON)
}

/// The version it is, such as `0.2.0`, from what GitHub answered. Nothing when
/// it answered anything else.
pub fn read_newest(answer: &Response) -> Option<String> {
    if answer.status != 200 {
        return None;
    }
    let read: serde_json::Value = serde_json::from_str(&answer.body).ok()?;
    let version = read.get("tag_name")?.as_str()?.strip_prefix('v')?;
    numbers(version).map(|_| version.to_owned())
}

/// Whether a version came after another. What is not three numbers came after
/// none.
pub fn is_after(version: &str, other: &str) -> bool {
    match (numbers(version), numbers(other)) {
        (Some(version), Some(other)) => version > other,
        _ => false,
    }
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| {
        let is_number = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        is_number.then(|| part.parse().ok()).flatten()
    });
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, body: &str) -> Response {
        Response {
            status,
            body: body.to_owned(),
            again: None,
        }
    }

    #[test]
    fn the_newest_release_is_asked_for_with_no_account() {
        let asked = newest();
        assert_eq!(
            asked.url,
            "https://api.github.com/repos/3dneweraai/protobench/releases/latest"
        );
        assert_eq!((asked.token, asked.body), (None, None));
    }

    #[test]
    fn only_a_version_is_read_from_what_came_back() {
        let read = |status, body: &str| read_newest(&answer(status, body));
        assert_eq!(
            read(200, r#"{"tag_name":"v0.2.0"}"#),
            Some("0.2.0".to_owned())
        );
        // There is none yet, or GitHub is asked too much.
        assert_eq!(read(404, r#"{"message":"Not Found"}"#), None);
        assert_eq!(read(403, r#"{"tag_name":"v0.2.0"}"#), None);
        for other in [
            "",
            "{}",
            r#"{"tag_name":7}"#,
            r#"{"tag_name":"browser-compiler-1"}"#,
            r#"{"tag_name":"v0.2"}"#,
            r#"{"tag_name":"v0.2.0\nrun this"}"#,
        ] {
            assert_eq!(read(200, other), None, "{other}");
        }
    }

    #[test]
    fn versions_are_in_the_order_of_their_numbers() {
        assert!(is_after("0.2.0", "0.1.9"));
        assert!(is_after("0.10.0", "0.9.0"));
        assert!(is_after("1.0.0", "0.99.99"));
        for (version, other) in [
            ("0.1.0", "0.1.0"),
            ("0.1.0", "0.2.0"),
            ("0.2.0-rc1", "0.1.0"),
            ("+1.0.0", "0.1.0"),
            ("1.0.0.0", "0.1.0"),
            ("", "0.1.0"),
        ] {
            assert!(!is_after(version, other), "{version} after {other}");
        }
    }
}
