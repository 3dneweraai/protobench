//! What goes to Sentry, as Sentry takes it: an envelope is a line that says
//! which event it is of, and then each thing in it, after a line that says
//! what it is and how long.

use serde_json::json;

use crate::{Parcel, Report};

/// How large something that goes with a report is at most, in bytes. The
/// largest project that is of any use to look at is a small part of it.
const LARGEST: usize = 1024 * 1024;

/// Where reports go: what Sentry calls a DSN, `https://key@host/project`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    root: String,
    key: String,
    project: String,
}

impl Address {
    /// Reads one. Nothing is sent to what is not one, nor in the clear, but
    /// to this computer.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let (scheme, rest) = text.split_once("://")?;
        let (keys, rest) = rest.split_once('@')?;
        // An old one has a second key, which is not needed.
        let key = keys.split(':').next()?;
        let (host, project) = rest.trim_end_matches('/').rsplit_once('/')?;
        let name = host.split(['/', ':']).next()?;
        let is_here = matches!(name, "localhost" | "127.0.0.1");
        let is_safe = scheme == "https" || scheme == "http" && is_here;
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "./:_-".contains(c);
        let is_one = is_safe
            && !name.is_empty()
            && host.chars().all(is_plain)
            && !key.is_empty()
            && key.chars().all(|c| c.is_ascii_alphanumeric())
            && !project.is_empty()
            && project.chars().all(|c| c.is_ascii_digit());
        is_one.then(|| Self {
            root: format!("{scheme}://{host}"),
            key: key.to_owned(),
            project: project.to_owned(),
        })
    }

    /// Where an envelope is posted. The key goes in the address, and not in
    /// a header, so that a browser asks no leave before it sends.
    fn endpoint(&self) -> String {
        format!(
            "{}/api/{}/envelope/?sentry_version=7&sentry_key={}&sentry_client=protobench%2F{}",
            self.root,
            self.project,
            self.key,
            env!("CARGO_PKG_VERSION"),
        )
    }

    /// What is posted for a report the person agreed to send.
    pub fn parcel(&self, agreed: &Agreed) -> Parcel {
        Parcel {
            url: self.endpoint(),
            body: agreed.envelope(),
        }
    }
}

/// Something that goes with a report because the person said so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    name: &'static str,
    kind: &'static str,
    bytes: Vec<u8>,
}

impl Attachment {
    /// The project: the circuit, as it is written in its file. None that is
    /// too large to go.
    pub fn project(text: &str) -> Option<Self> {
        Self::of("project.json", "application/json", text.as_bytes())
    }

    /// What its program was made from. What the person called the file is
    /// not told.
    pub fn code(text: &str) -> Option<Self> {
        Self::of("code.txt", "text/plain", text.as_bytes())
    }

    /// The run: the project, its program and all that was done to it, in a
    /// file that Protobench opens.
    pub fn run(text: &str) -> Option<Self> {
        Self::of("run.json", "application/json", text.as_bytes())
    }

    /// What a real board did, beside the simulated one, in words.
    pub fn board(text: &str) -> Option<Self> {
        Self::of("real-board.txt", "text/plain", text.as_bytes())
    }

    /// A picture of the bench, as a PNG. Sentry shows one by this name beside
    /// the report.
    pub fn picture(png: &[u8]) -> Option<Self> {
        Self::of("screenshot.png", "image/png", png)
    }

    fn of(name: &'static str, kind: &'static str, bytes: &[u8]) -> Option<Self> {
        (bytes.len() <= LARGEST).then(|| Self {
            name,
            kind,
            bytes: bytes.to_vec(),
        })
    }

    /// What it is called where it arrives.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// All that is in it, but of a picture only how large it is: that is for
    /// whoever shows this to draw.
    pub fn text(&self) -> String {
        if self.kind == "image/png" {
            return format!("a picture, {} bytes", self.bytes.len());
        }
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

/// A report the person agreed to send, and what they agreed goes with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Agreed {
    report: Report,
    with: Vec<Attachment>,
}

impl Agreed {
    pub(crate) fn new(report: Report, with: Vec<Attachment>) -> Self {
        Self { report, with }
    }

    /// The whole of it, as it is posted.
    pub(crate) fn envelope(&self) -> Vec<u8> {
        let event = self.report.text().into_bytes();
        let mut envelope = json!({ "event_id": self.report.id })
            .to_string()
            .into_bytes();
        let mut put = |head: serde_json::Value, bytes: &[u8]| {
            envelope.push(b'\n');
            envelope.extend_from_slice(head.to_string().as_bytes());
            envelope.push(b'\n');
            envelope.extend_from_slice(bytes);
        };
        let head = json!({
            "type": "event",
            "length": event.len(),
            "content_type": "application/json",
        });
        put(head, &event);
        for Attachment { name, kind, bytes } in &self.with {
            let head = json!({
                "type": "attachment",
                "length": bytes.len(),
                "filename": name,
                "content_type": kind,
            });
            put(head, bytes);
        }
        envelope.push(b'\n');
        envelope
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::{Broke, Facts, Recorder, What};

    #[test]
    fn an_address_says_where_to_post() {
        for (text, root) in [
            (
                "https://0a1b@o42.ingest.us.sentry.io/77",
                "https://o42.ingest.us.sentry.io/api/77",
            ),
            (
                " https://0a1b:old@sentry.example.com/below/77/ ",
                "https://sentry.example.com/below/api/77",
            ),
            (
                "http://0a1b@127.0.0.1:8000/77",
                "http://127.0.0.1:8000/api/77",
            ),
        ] {
            let endpoint = Address::read(text).unwrap().endpoint();
            let version = env!("CARGO_PKG_VERSION");
            assert_eq!(
                endpoint,
                format!(
                    "{root}/envelope/?sentry_version=7&sentry_key=0a1b\
                     &sentry_client=protobench%2F{version}"
                )
            );
        }
        for wrong in [
            "",
            "none",
            "https://sentry.example.com/77",
            "https://@sentry.example.com/77",
            "https://0a1b@/77",
            "https://0a1b@sentry.example.com",
            "https://0a1b@sentry.example.com/",
            "https://0a1b@sentry.example.com/project",
            "https://0a1b@sentry.example.com?x=/77",
            "http://0a1b@sentry.example.com/77",
            "http://0a1b@localhost.example.com/77",
            "ftp://0a1b@sentry.example.com/77",
        ] {
            assert_eq!(Address::read(wrong), None, "{wrong}");
        }
    }

    /// The things in an envelope, each with the line before it.
    fn opened(envelope: &[u8]) -> (Value, Vec<(Value, Vec<u8>)>) {
        let line = |bytes: &[u8]| {
            let end = bytes.iter().position(|byte| *byte == b'\n').unwrap();
            (
                serde_json::from_slice::<Value>(&bytes[..end]).unwrap(),
                bytes[end + 1..].to_vec(),
            )
        };
        let (head, mut rest) = line(envelope);
        let mut things = Vec::new();
        while !rest.is_empty() {
            let (head, after) = line(&rest);
            let long = usize::try_from(head["length"].as_u64().unwrap()).unwrap();
            let (thing, after) = after.split_at(long);
            assert_eq!(after.first(), Some(&b'\n'));
            things.push((head, thing.to_vec()));
            rest = after[1..].to_vec();
        }
        (head, things)
    }

    #[test]
    fn an_envelope_has_what_was_shown_and_what_was_agreed_and_nothing_else() {
        let broke = Broke {
            what: What::Simulation,
            message: "it\nbroke, é",
            is_written: true,
            place: None,
            trace: None,
        };
        let report = Recorder::new(Facts::default()).report([5; 16], &broke);
        let shown = report.text();
        let id = report.id.clone();

        let (head, things) = opened(&report.clone().agreed(Vec::new()).envelope());
        assert_eq!(head, json!({ "event_id": id }));
        let [(kind, event)] = things.as_slice() else {
            panic!("{things:?}");
        };
        assert_eq!(kind["type"], "event");
        assert_eq!(String::from_utf8(event.clone()).unwrap(), shown);

        // One that is too large to go is not shown as if it did.
        assert_eq!(Attachment::code(&"x".repeat(LARGEST + 1)), None);
        let with = [
            Attachment::project("{\n}"),
            Attachment::code("void loop() {}\n"),
            Attachment::board("D8 stays low\n"),
            Attachment::picture(b"\x89PNG\n\xff"),
        ];
        let with = with.into_iter().flatten().collect();
        let (_, things) = opened(&report.agreed(with).envelope());
        let names: Vec<&Value> = things.iter().map(|(head, _)| &head["filename"]).collect();
        assert_eq!(
            names,
            [
                &Value::Null,
                &json!("project.json"),
                &json!("code.txt"),
                &json!("real-board.txt"),
                &json!("screenshot.png")
            ]
        );
        assert_eq!(things[1].1, b"{\n}");
        assert_eq!(things[2].1, b"void loop() {}\n");
        assert_eq!(things[3].1, b"D8 stays low\n");
        assert_eq!(things[4].1, b"\x89PNG\n\xff");
    }
}
