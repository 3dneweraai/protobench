//! The Wi-Fi around the bench, for a board whose chip has a radio: a network
//! with a server in it, all inside the simulation. It is of the project, as
//! the generators are, and a bench of a chip with no radio has none.

use protobench_air::{
    AccessPoint, Air, Asking, Message, Network, NetworkSettings, Page, PointSettings,
};
use protobench_contracts::Time;
use protobench_engine_esp::{Chip as _, Esp32c3};
use serde::{Deserialize, Serialize};

use crate::{Built, Project, chip::Chip};

/// The most pages there may be, and the longest one.
const PAGES: usize = 64;
const LONGEST: usize = 64 * 1024;

/// The network around a bench. Whatever name or password a program asks for is
/// what is written here: a real one has no place in a project, that others
/// read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wireless {
    /// Its name.
    #[serde(default = "usual")]
    pub name: String,
    /// Its password. Left out, it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// What its server answers with, besides what it always does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<Served>,
}

/// A page of the server on the bench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Served {
    /// Its path, such as `/weather`. With a `?`, it answers only for what
    /// comes after it too.
    pub path: String,
    /// What it says: a text, a page or JSON.
    pub content: String,
    /// The number it answers with.
    #[serde(default = "well", skip_serializing_if = "is_well")]
    pub status: u16,
}

fn usual() -> String {
    PointSettings::default().name
}

const fn well() -> u16 {
    200
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde asks for a reference.
const fn is_well(status: &u16) -> bool {
    *status == well()
}

impl Default for Wireless {
    fn default() -> Self {
        Self {
            name: usual(),
            password: None,
            pages: Vec::new(),
        }
    }
}

impl Served {
    fn check(&self) -> Result<(), String> {
        let path = &self.path;
        let is_plain = path.chars().all(|c| c.is_ascii_graphic());
        if !path.starts_with('/') || !is_plain {
            return Err(format!(
                "the path of a page begins with / and has no space, as \"/weather\": one is \
                 {path:?}"
            ));
        }
        if self.content.len() > LONGEST {
            return Err(format!("the page {path} has more than {LONGEST} bytes"));
        }
        if !(200..600).contains(&self.status) {
            let status = self.status;
            return Err(format!(
                "the page {path} answers with {status}, and the numbers of HTTP go from 200 to 599"
            ));
        }
        Ok(())
    }

    /// As the server answers with it. What kind of content it is shows in how
    /// it begins.
    fn page(&self) -> Page {
        let content = self.content.trim_start();
        let is_json = serde_json::from_str::<serde::de::IgnoredAny>(content).is_ok();
        let mut page = if is_json && content.starts_with(['{', '[']) {
            Page::json(&self.content)
        } else {
            Page::text(&self.content)
        };
        if content.starts_with('<') {
            "text/html".clone_into(&mut page.kind);
        }
        page.status = self.status;
        page
    }
}

impl Wireless {
    /// Says what of it no network can be.
    pub fn check(&self) -> Result<(), String> {
        self.point().map_err(|why| format!("network: {why}"))?;
        if self.pages.len() > PAGES {
            return Err(format!("network: there are more than {PAGES} pages"));
        }
        for (n, page) in self.pages.iter().enumerate() {
            page.check().map_err(|why| format!("network: {why}"))?;
            if self.pages[..n].iter().any(|other| other.path == page.path) {
                return Err(format!("network: two pages are at {}", page.path));
            }
        }
        Ok(())
    }

    fn point(&self) -> Result<AccessPoint, protobench_air::BadPoint> {
        AccessPoint::new(PointSettings {
            name: self.name.clone(),
            password: self.password.clone(),
            ..PointSettings::default()
        })
    }

    /// The air with it in it. All names lead to its server, so a program that
    /// asks a service of the Internet for something finds the page of that
    /// path here.
    pub(crate) fn air(&self) -> Result<Air, String> {
        let point = self.point().map_err(|why| format!("network: {why}"))?;
        let mut network = Network::new(NetworkSettings::default());
        network.set_other_names(Some(network.server()));
        for page in &self.pages {
            network.web_mut().set(&page.path, page.page());
        }
        Ok(Air::new(point, network))
    }
}

/// Something a person does on the network of the bench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnAir {
    /// Opens a page the program serves, or sends it a form.
    Open {
        /// What for: `GET`, `POST`.
        method: String,
        /// The port the program listens on.
        port: u16,
        /// The path, with what comes after its `?`.
        path: String,
        /// What it is sent, as a form sends it. Nothing, for most.
        content: String,
    },
    /// Says something on a topic of the broker.
    Publish {
        /// The topic.
        topic: String,
        /// What is said.
        content: String,
        /// Whether who comes later hears it too.
        kept: bool,
    },
    /// Has the server answer something else at a path from now on.
    Serve(Served),
    /// Turns the access point on or off.
    Switch(bool),
}

impl OnAir {
    /// A page opened as by writing its path in a browser.
    pub fn open(path: &str) -> Self {
        Self::Open {
            method: "GET".to_owned(),
            port: 80,
            path: path.to_owned(),
            content: String::new(),
        }
    }

    /// Says what of it cannot be done on any network.
    pub fn check(&self) -> Result<(), String> {
        match self {
            Self::Open { method, path, .. } => {
                let is_plain = path.chars().all(|c| c.is_ascii_graphic());
                if !path.starts_with('/') || !is_plain {
                    return Err(format!(
                        "a path begins with / and has no space, as \"/led/on\", not {path:?}"
                    ));
                }
                let methods = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
                if !methods.contains(&&method[..]) {
                    return Err(format!("{method:?} is none of {}", methods.join(", ")));
                }
                Ok(())
            }
            Self::Publish { topic, .. } => {
                if topic.is_empty() || topic.contains(['+', '#', '\0']) {
                    return Err(format!(
                        "a topic is a name such as \"home/light\", with no + or #, not {topic:?}"
                    ));
                }
                Ok(())
            }
            Self::Serve(page) => page.check(),
            Self::Switch(_) => Ok(()),
        }
    }

    /// The bytes it has besides itself.
    pub(crate) fn size(&self) -> usize {
        match self {
            Self::Open { path, content, .. } => path.len() + content.len(),
            Self::Publish { topic, content, .. } => topic.len() + content.len(),
            Self::Serve(page) => page.path.len() + page.content.len(),
            Self::Switch(_) => 0,
        }
    }

    /// Does it. What is opened has a number.
    fn to(&self, air: &mut Air, at: Time) -> Option<u64> {
        match self {
            Self::Open {
                method,
                port,
                path,
                content,
            } => {
                let form = "application/x-www-form-urlencoded";
                return air.network_mut().open(
                    at,
                    Asking {
                        port: *port,
                        method: method.clone(),
                        path: path.clone(),
                        kind: if content.is_empty() { "" } else { form }.to_owned(),
                        content: content.clone().into_bytes(),
                    },
                );
            }
            Self::Publish {
                topic,
                content,
                kept,
            } => air.network_mut().publish(Message {
                at,
                topic: topic.clone(),
                content: content.clone().into_bytes(),
                kept: *kept,
                ..Message::default()
            }),
            Self::Serve(page) => air.network_mut().web_mut().set(&page.path, page.page()),
            Self::Switch(on) => air.point_mut().switch(at, *on),
        }
        None
    }
}

impl Project {
    /// The network around the bench: the one it says, or the usual one, when
    /// the chip of its board has a radio.
    pub fn wireless(&self) -> Option<Wireless> {
        let has_radio = self.board.chip().has_radio();
        has_radio.then(|| self.network.clone().unwrap_or_default())
    }
}

impl Project {
    /// The pages that the server answers otherwise with in this project than
    /// in the other, when there is no other difference that a bench which runs
    /// would have to be built again for: they are told by
    /// [`Built::set_on_air`].
    pub fn served_anew(&self, was: &Self) -> Option<Vec<Served>> {
        let (now, before) = (self.wireless()?, was.wireless()?);
        let stays = |page: &Served| now.pages.iter().any(|one| one.path == page.path);
        let is_same = now.name == before.name && now.password == before.password;
        if !is_same || !before.pages.iter().all(stays) || self.check().is_err() {
            return None;
        }
        let mut other = was.clone();
        other.network.clone_from(&self.network);
        let mut pages = now.pages;
        pages.retain(|page| !before.pages.contains(page));
        self.runs_as(&other).then_some(pages)
    }
}

impl Chip {
    /// Whether it can be in a Wi-Fi network.
    pub const fn has_radio(self) -> bool {
        matches!(self, Self::Esp32c3)
    }
}

impl Built {
    /// What is in the air around the board, when its chip has a radio: who
    /// came to the network, and what was asked and said on it.
    pub fn air(&self) -> Option<&Air> {
        self.bench.engine::<Esp32c3>(self.chip)?.air()
    }

    /// See [`Built::set_on_air`], which writes it down too.
    pub(crate) fn change_air(&mut self, what: &OnAir) -> Option<u64> {
        let at = self.bench.now();
        let chip = self.bench.engine_mut::<Esp32c3>(self.chip)?;
        chip.change_air(at, |air| what.to(air, at)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(network: &str) -> Result<Project, String> {
        let project = include_str!("../tests/esp32c3.json");
        let with = format!("{{ \"network\": {network},");
        Project::read(&project.replacen('{', &with, 1)).map_err(|why| why.to_string())
    }

    #[test]
    fn a_network_is_written_as_it_is_read_and_is_usual_when_left_out() {
        let project = read(r#"{"name": "home", "pages": [{"path": "/a", "content": "1"}]}"#);
        let project = project.unwrap();
        let network = project.wireless().unwrap();
        assert_eq!((&network.name[..], &network.password), ("home", &None));
        assert_eq!(network.pages[0].status, 200);
        let text = |project: &Project| serde_json::to_string(project).unwrap();
        let again = Project::read(&text(&project)).unwrap();
        assert_eq!(again, project);

        let mut plain = project.clone();
        plain.network = None;
        assert_eq!(plain.wireless(), Some(Wireless::default()));
        assert!(!text(&plain).contains("network"));
        let uno = plain.on(crate::Board::default());
        assert_eq!(uno.wireless(), None, "it has no radio");
    }

    #[test]
    fn what_no_network_can_be_is_refused_with_why() {
        for (network, why) in [
            (r#"{"name": ""}"#, "1 to 32 bytes"),
            (r#"{"password": "short"}"#, "8 to 63 characters"),
            (
                r#"{"pages": [{"path": "a", "content": ""}]}"#,
                "begins with /",
            ),
            (
                r#"{"pages": [{"path": "/a", "content": "", "status": 99}]}"#,
                "200 to 599",
            ),
            (
                r#"{"pages": [{"path": "/a", "content": ""}, {"path": "/a", "content": ""}]}"#,
                "two pages are at /a",
            ),
        ] {
            let error = read(network).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
        for (what, why) in [
            (OnAir::open("led on"), "has no space"),
            (
                OnAir::Publish {
                    topic: "home/#".into(),
                    content: String::new(),
                    kept: false,
                },
                "no + or #",
            ),
        ] {
            assert!(what.check().unwrap_err().contains(why));
        }
    }

    #[test]
    fn a_page_says_what_kind_it_is_by_how_it_begins() {
        for (content, kind) in [
            ("{\"celsius\": 21}", "application/json"),
            (" [1, 2]", "application/json"),
            ("<h1>on</h1>", "text/html"),
            ("21", "text/plain"),
            ("{not json", "text/plain"),
        ] {
            let page = Served {
                path: "/".into(),
                content: content.into(),
                status: 200,
            };
            assert_eq!(page.page().kind, kind, "{content}");
        }
    }

    #[test]
    fn a_page_that_changed_is_told_to_the_bench_and_a_name_is_not() {
        let was = read(r#"{"pages": [{"path": "/a", "content": "1"}]}"#).unwrap();
        let now =
            read(r#"{"pages": [{"path": "/a", "content": "1"}, {"path": "/b", "content": "2"}]}"#);
        let now = now.unwrap();
        let paths = |pages: Option<Vec<Served>>| {
            pages.map(|all| all.into_iter().map(|one| one.path).collect::<Vec<_>>())
        };
        assert_eq!(paths(now.served_anew(&was)), Some(vec!["/b".to_owned()]));
        assert_eq!(was.served_anew(&now), None, "one is there no more");
        let other = read(r#"{"name": "other"}"#).unwrap();
        assert_eq!(other.served_anew(&was), None);
    }
}
