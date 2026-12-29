use std::fmt;

use serde::{Deserialize, Serialize};

/// A GitHub account that was connected, and what speaks for it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Its name on GitHub.
    pub login: String,
    /// What signs its requests.
    pub token: String,
    /// What gets another token when this one runs out, if it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    /// When the token runs out, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
}

impl Account {
    /// Whether its token is about to run out, or already has.
    pub fn is_stale(&self, now: u64) -> bool {
        self.expires.is_some_and(|at| at <= now.saturating_add(300))
    }
}

// A token never shows in a log or in what a test prints.
impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Account({})", self.login)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_does_not_show_when_printed() {
        let account = Account {
            login: "ada".to_owned(),
            token: "secret".to_owned(),
            refresh: Some("more".to_owned()),
            expires: Some(1_000),
        };
        assert_eq!(format!("{account:?}"), "Account(ada)");
        assert!(account.is_stale(700) && account.is_stale(2_000) && !account.is_stale(600));
        let kept: Account = serde_json::from_str(r#"{"login":"ada","token":"t"}"#).unwrap();
        assert!(!kept.is_stale(u64::MAX));
    }
}
