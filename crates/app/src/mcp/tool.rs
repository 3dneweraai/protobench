//! What an assistant can ask for: each feature says its own tools, and the
//! server lists them, reads what they are given and calls them from here.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Instant,
};

use protobench_project::Project;
use serde_json::{Map, Value, json};

pub(crate) use super::circuit::terminal;
use super::{hosted::Place, past, shared};
use crate::{
    Opened, feature, follow,
    live::{self, Act},
    schematic::put_in,
    text::{Language, language},
};

/// A call of a tool: where it is answered, what it was given, and what the
/// window is told that was done.
#[derive(Debug)]
pub(crate) struct Call<'a> {
    pub(crate) place: Place<'a>,
    pub(crate) args: &'a Value,
    pub(crate) act: &'a mut Act,
}

impl Call<'_> {
    /// The project it is about, by its `path`: a file of the person's, an
    /// example, or one that a session keeps.
    pub(crate) fn opened(&self) -> Result<Opened, String> {
        super::open(self.place, self.args).map(|(opened, _)| opened)
    }

    /// Whether it is asked by an assistant of the person, on their computer.
    pub(crate) fn is_here(&self) -> bool {
        self.place.is_here()
    }

    /// For a stranger, how the person opens the project in the page. `None`
    /// for one that is in no file, and on the computer of the person.
    pub(crate) fn link(&self) -> Option<String> {
        let files = super::files(self.place, self.args).ok()?;
        self.place.link(&files)
    }

    /// Writes a file beside the project, called as it is and then `after`,
    /// over none that is there. Answers where it is.
    pub(crate) fn put_beside(
        &self,
        after: &str,
        ending: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, String> {
        if !self.place.is_here() {
            return Err("nothing is written here for a stranger".to_owned());
        }
        let project = super::files(self.place, self.args)?.project;
        let folder = project.parent().unwrap_or(Path::new("."));
        let name = project.file_stem().unwrap_or_default().to_string_lossy();
        put_in(folder, &format!("{name}{after}"), ending, bytes)
            .map_err(|error| format!("{}: {error}", folder.display()))
    }

    /// Simulates when it is its turn, for others may be at it on a server. It
    /// is told by when it has to be over: nobody waits for longer.
    pub(crate) fn in_turn<T>(
        &self,
        run: impl FnOnce(Instant) -> Result<T, String>,
    ) -> Result<T, String> {
        let _turn = self.place.turn()?;
        run(Instant::now() + super::PATIENCE)
    }

    /// Puts another project in the file of the one it is about, which
    /// `change` makes from the one there is. The program and what is beside
    /// it stay. Nothing is written when `change` tells why not, when it
    /// answers the same project, or when the person changed theirs meanwhile.
    pub(crate) fn rewrite(
        &mut self,
        change: impl FnOnce(&Project) -> Result<Project, String>,
    ) -> Result<Rewritten, String> {
        let (place, args) = (self.place, self.args);
        let files = super::files(place, args)?;
        let was = super::there(&files.project)?.ok_or_else(|| {
            let path = files.project.display();
            format!("there is no project at {path}: `build` it first")
        })?;
        let now = {
            // Where turns are counted, what takes a while waits for its own.
            let _turn = place.turn()?;
            change(&was)?
        };
        let mut said = String::new();
        if now == was {
            return Ok(Rewritten { was, now, said });
        }
        place.takes(now.parts.len())?;
        now.check()?;
        let text = now.write().map_err(|e| e.to_string())?;
        // From here on nobody else writes it.
        let _alone = place.is_here().then(|| live::hold(&files.project));
        // What is beside it stays, and counts where room is counted.
        let sources = follow::ENDINGS.map(|ending| files.project.with_extension(ending));
        let beside = sources.iter().chain([&files.firmware]);
        let beside = beside.filter_map(|path| path.metadata().ok());
        let beside: u64 = beside.map(|file| file.len()).sum();
        let _held = place.room(&files, text.len() as u64 + beside)?;
        if super::there(&files.project)?.as_ref() != Some(&was) {
            return Err(
                "the project was changed meanwhile, so nothing was written: `read` it, and ask \
                 for this again"
                    .to_owned(),
            );
        }
        // As with `build`, how it was and how it is now are versions to go
        // back to.
        past::keep(place, args);
        follow::stage(&files.project, &text)?.put()?;
        past::keep(place, args);
        place.built();
        let _ = writeln!(said, "Wrote {}.", files.project.display());
        if place.is_here() {
            said += "`history` and `restore` go back to how it was.\n";
            if let Some(news) = shared::news(&files.project, &was) {
                // What the person did stays theirs until it is read.
                let _ = writeln!(said, "{news}");
            } else {
                shared::built(&files.project, Some(now.clone()), None);
            }
        }
        self.act.changes = was.changes(&now);
        Ok(Rewritten { was, now, said })
    }
}

/// What became of a project that a tool changed.
#[derive(Debug)]
pub(crate) struct Rewritten {
    pub(crate) was: Project,
    /// The same, when nothing was written.
    pub(crate) now: Project,
    /// What there is to tell of the file: nothing, when nothing was written.
    pub(crate) said: String,
}

/// What a tool answers, as the protocol has it, or why it did not do it.
pub(crate) type Answer = Result<Vec<Value>, String>;

/// A text, as a whole answer or a piece of one.
pub(crate) fn words(text: &str) -> Value {
    json!({"type": "text", "text": text.trim_end()})
}

/// An answer that is a text and nothing else.
pub(crate) fn say(told: Result<String, String>) -> Answer {
    told.map(|told| vec![words(&told)])
}

/// What a tool does to what is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    /// Nothing changes: a client may let it go with no asking.
    Reads,
    /// Something is made or opened, and nothing is lost.
    Adds,
    /// What was there may be lost.
    Replaces,
}

/// What somebody the server does not know is given of a tool.
#[derive(Debug, Clone, Copy)]
enum Strangers {
    /// Nothing, not even that there is one.
    Nothing,
    /// That it is not on the server, and why, after its name.
    Refused(&'static str),
    /// All of it, under the same title and description or others.
    All(Option<[&'static str; 2]>),
}

/// What the window says an assistant did with a tool.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Done {
    /// The same whatever came of it, in both languages.
    Said([&'static str; 2]),
    /// What changed of the project.
    Changed,
    /// By what came of it, and whether something is wrong with that.
    By(fn(&Act) -> (String, bool)),
}

/// The one of the two in the language being spoken.
pub(crate) fn spoken([english, portuguese]: [&'static str; 2]) -> &'static str {
    match language() {
        Language::English => english,
        Language::Portuguese => portuguese,
    }
}

/// What a value is.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Given {
    Text,
    OneOf(&'static [&'static str]),
    Whole,
    Number,
    YesOrNo,
    /// A list, and what is in it.
    Texts,
    Lists,
    Objects,
    TextsOrObjects,
}

/// An argument of a tool.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Takes {
    pub(crate) name: &'static str,
    kind: Given,
    about: &'static str,
    /// What a stranger is told of it, when that is not the same.
    to_strangers: Option<&'static str>,
    is_needed: bool,
    /// How many a list may have of a stranger.
    most: Option<usize>,
}

impl Takes {
    /// One that can be left out.
    pub(crate) const fn new(name: &'static str, kind: Given, about: &'static str) -> Self {
        Self {
            name,
            kind,
            about,
            to_strangers: None,
            is_needed: false,
            most: None,
        }
    }

    /// It cannot be left out.
    pub(crate) const fn needed(mut self) -> Self {
        self.is_needed = true;
        self
    }

    /// What a stranger is told of it, who has no files on the computer.
    pub(crate) const fn to_strangers(mut self, about: &'static str) -> Self {
        self.to_strangers = Some(about);
        self
    }

    /// How many a list of a stranger may have.
    pub(crate) const fn at_most(mut self, most: usize) -> Self {
        self.most = Some(most);
        self
    }

    fn told(&self, is_here: bool) -> Value {
        let about = self.to_strangers.filter(|_| !is_here);
        let list = |of: Value| json!({"type": "array", "items": of});
        let mut told = match self.kind {
            Given::Text => json!({"type": "string"}),
            Given::OneOf(all) => json!({"type": "string", "enum": all}),
            Given::Whole => json!({"type": "integer"}),
            Given::Number => json!({"type": "number"}),
            Given::YesOrNo => json!({"type": "boolean"}),
            Given::Texts => list(json!({"type": "string"})),
            Given::Lists => list(list(json!({"type": "string"}))),
            Given::Objects => list(json!({"type": "object"})),
            Given::TextsOrObjects => list(json!({"type": ["string", "object"]})),
        };
        told["description"] = json!(about.unwrap_or(self.about));
        told
    }

    /// Refuses a value of another kind. One that is null is as one left out.
    fn check(&self, value: &Value) -> Result<(), String> {
        let (is_right, is) = match self.kind {
            Given::Text | Given::OneOf(_) => (value.is_string(), "a text"),
            Given::Whole => (value.is_u64(), "a whole number"),
            Given::Number => (value.is_number(), "a number"),
            Given::YesOrNo => (value.is_boolean(), "true or false"),
            Given::Texts | Given::Lists | Given::Objects | Given::TextsOrObjects => {
                (value.is_array(), "a list")
            }
        };
        if is_right || value.is_null() {
            return Ok(());
        }
        let value: String = value.to_string().chars().take(80).collect();
        Err(format!("`{}` is {is}, not {value}", self.name))
    }
}

macro_rules! named {
    () => {
        "The name of the project, such as night-light: letters, digits, - and _. It is kept on \
         this server by that name, for this session."
    };
}

const NAMED: &str = named!();
const NAMED_OR_EXAMPLE: &str =
    concat!(named!(), " Or `example:<name>`, with a name `parts` lists.");

/// The file of the project.
pub(crate) const PATH: Takes = Takes::new(
    "path",
    Given::Text,
    "The project file, with its whole path, such as \
                        /home/me/bench/lamp.json or ~/bench/lamp.json. Its firmware and the \
                        source of it are kept beside it, with the same name: lamp.hex, and \
                        lamp.ino for a sketch or lamp.c for plain C.",
)
.needed()
.to_strangers(NAMED);

/// The same, for a tool that takes an example too, and says so in its own
/// description.
pub(crate) const PATH_TOO: Takes = PATH.to_strangers(NAMED_OR_EXAMPLE);

/// The file of the project, or an example.
pub(crate) const PATH_OR_EXAMPLE: Takes = Takes::new(
    "path",
    Given::Text,
    "A project file, or `example:<name>` with a name `parts` \
                                    lists.",
)
.needed()
.to_strangers(NAMED_OR_EXAMPLE);

/// Something an assistant can ask for.
#[derive(Debug)]
pub(crate) struct Tool {
    pub(crate) name: &'static str,
    /// Its place among the others.
    order: u16,
    title: &'static str,
    description: &'static str,
    effect: Effect,
    /// Whether asked twice it does no more than asked once.
    is_same_again: bool,
    pub(crate) takes: &'static [Takes],
    strangers: Strangers,
    /// What the window says while it is at it.
    pub(crate) doing: [&'static str; 2],
    pub(crate) did: Done,
    /// And before why it was not done.
    pub(crate) refused: [&'static str; 2],
    pub(crate) answer: fn(&mut Call) -> Answer,
}

impl Tool {
    /// One that takes nothing, and that no stranger is given.
    pub(crate) const fn new(
        name: &'static str,
        title: &'static str,
        description: &'static str,
        effect: Effect,
        answer: fn(&mut Call) -> Answer,
    ) -> Self {
        Self {
            name,
            order: u16::MAX,
            title,
            description,
            effect,
            is_same_again: false,
            takes: &[],
            strangers: Strangers::Nothing,
            doing: ["reading…", "lendo…"],
            did: Done::Said(["read the project", "leu o projeto"]),
            refused: ["not done:", "não feito:"],
            answer,
        }
    }

    /// Its place in the list: the lower, the sooner. One that does not say
    /// comes after those that do, by its name.
    pub(crate) const fn at(mut self, order: u16) -> Self {
        self.order = order;
        self
    }

    pub(crate) const fn takes(mut self, takes: &'static [Takes]) -> Self {
        self.takes = takes;
        self
    }

    /// Asked twice, it does no more than asked once.
    pub(crate) const fn same_again(mut self) -> Self {
        self.is_same_again = true;
        self
    }

    /// Anybody may ask for it on a server that is open to all. Only for one
    /// that touches nothing of the computer but the project it is given, by
    /// the way of its [`Place`].
    pub(crate) const fn for_strangers(mut self) -> Self {
        self.strangers = Strangers::All(None);
        self
    }

    /// The same, for one that does something else there, and is told so.
    pub(crate) const fn for_strangers_as(
        mut self,
        title: &'static str,
        description: &'static str,
    ) -> Self {
        self.strangers = Strangers::All(Some([title, description]));
        self
    }

    /// A stranger who asks for it is told why it is not there: that goes
    /// after its name.
    pub(crate) const fn not_for_strangers(mut self, why: &'static str) -> Self {
        self.strangers = Strangers::Refused(why);
        self
    }

    /// What the window says while an assistant is at it.
    pub(crate) const fn doing(mut self, doing: [&'static str; 2]) -> Self {
        self.doing = doing;
        self
    }

    /// And once it is done.
    pub(crate) const fn did(mut self, did: Done) -> Self {
        self.did = did;
        self
    }

    /// What the window says before why it was not done.
    pub(crate) const fn refused(mut self, refused: [&'static str; 2]) -> Self {
        self.refused = refused;
        self
    }

    /// Whether it is told of to who is at that place.
    pub(super) fn is_told(&self, place: &Place) -> bool {
        place.is_here() || matches!(self.strangers, Strangers::All(_))
    }

    /// Whether there is one at that place, if only to say why it is refused.
    pub(super) fn is_there(&self, place: &Place) -> bool {
        place.is_here() || !matches!(self.strangers, Strangers::Nothing)
    }

    /// As it is told to an assistant.
    pub(super) fn told(&self, is_here: bool) -> Value {
        let other = match self.strangers {
            Strangers::All(other) if !is_here => other,
            _ => None,
        };
        let [title, description] = other.unwrap_or([self.title, self.description]);
        let mut hints = json!({
            "readOnlyHint": self.effect == Effect::Reads,
            "openWorldHint": false,
        });
        if self.effect != Effect::Reads {
            hints["destructiveHint"] = json!(self.effect == Effect::Replaces);
            hints["idempotentHint"] = json!(self.is_same_again);
        }
        let takes = self.takes.iter();
        let takes = takes.map(|takes| (takes.name.to_owned(), takes.told(is_here)));
        let mut schema = json!({"type": "object", "properties": takes.collect::<Map<_, _>>()});
        let needed = self.takes.iter().filter(|takes| takes.is_needed);
        let needed: Vec<&str> = needed.map(|takes| takes.name).collect();
        if !needed.is_empty() {
            schema["required"] = json!(needed);
        }
        json!({
            "name": self.name,
            "title": title,
            "annotations": hints,
            "description": description,
            "inputSchema": schema,
        })
    }

    /// Refuses an argument it does not have, which was misspelled and would
    /// be left out with no word of it, one of another kind, and more than a
    /// stranger is given.
    pub(super) fn allows(&self, place: &Place, args: &Value) -> Result<(), String> {
        let name = self.name;
        let none = Map::new();
        let given = match args {
            Value::Object(given) => given,
            Value::Null => &none,
            _ => return Err(format!("the arguments of `{name}` are an object")),
        };
        for (key, value) in given {
            let Some(takes) = self.takes.iter().find(|takes| takes.name == key) else {
                let all: Vec<&str> = self.takes.iter().map(|takes| takes.name).collect();
                let all = if all.is_empty() {
                    "none".to_owned()
                } else {
                    all.join(", ")
                };
                return Err(format!(
                    "`{name}` has no argument called `{key}`: it takes {all}"
                ));
            };
            takes.check(value)?;
        }
        if place.is_here() {
            return Ok(());
        }
        if let Strangers::Refused(why) = self.strangers {
            return Err(format!("`{name}` {why}"));
        }
        for takes in self.takes {
            let count = args[takes.name].as_array().map_or(0, Vec::len);
            if let Some(most) = takes.most.filter(|most| count > *most) {
                return Err(format!(
                    "`{}` has {count}, and {most} is the most a call takes on this server",
                    takes.name
                ));
            }
        }
        place.allows(args)
    }
}

/// Every tool there is, each in its place.
pub(crate) fn all() -> &'static [&'static Tool] {
    static ALL: LazyLock<Vec<&'static Tool>> = LazyLock::new(|| {
        let mut all: Vec<&Tool> = feature::tools().collect();
        all.sort_by_key(|tool| (tool.order, tool.name));
        all
    });
    &ALL
}

/// The tool of that name.
pub(crate) fn tool(name: &str) -> Option<&'static Tool> {
    all().iter().copied().find(|tool| tool.name == name)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// That there is a tool of that name, and whether a stranger is given it:
    /// for the feature that has it.
    pub(crate) fn has(name: &str, is_for_strangers: bool) {
        let tool = tool(name).expect(name);
        let is_given = matches!(tool.strangers, Strangers::All(_));
        assert_eq!(is_given, is_for_strangers, "{name}");
    }

    #[test]
    fn every_tool_has_a_name_of_its_own_and_says_what_it_does_and_takes() {
        let mut names = BTreeSet::new();
        for tool in all() {
            let name = tool.name;
            assert!(names.insert(name), "two tools are called {name}");
            let is_plain = |c: char| c.is_ascii_lowercase() || c == '_';
            assert!(!name.is_empty() && name.chars().all(is_plain), "{name}");
            assert!(!tool.title.is_empty(), "{name}");
            assert!(tool.description.len() > 40, "{name}");
            let said = match tool.did {
                Done::Said(said) => said,
                _ => ["-"; 2],
            };
            let words = tool.doing.iter().chain(&tool.refused).chain(&said);
            assert!(words.into_iter().all(|words| !words.is_empty()), "{name}");
            let mut takes = BTreeSet::new();
            for argument in tool.takes {
                assert!(takes.insert(argument.name), "{name} {}", argument.name);
                let about = argument.about.len();
                assert!(about > 20, "{name} {} says too little", argument.name);
            }
        }
    }

    /// Where the documents have a page for each tool, by its name.
    const PAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/tools");

    #[test]
    fn every_tool_has_a_page_which_tells_whether_strangers_have_it() {
        for tool in all() {
            let name = tool.name;
            let page = std::fs::read_to_string(format!("{PAGES}/{name}.md"));
            let page = page.unwrap_or_else(|error| panic!("docs/tools/{name}.md: {error}"));
            let title = format!("# `{name}`");
            assert_eq!(page.lines().next(), Some(title.as_str()), "{name}");
            assert!(page.len() > title.len() + 40, "{name} has an empty page");
            let is_given = matches!(tool.strangers, Strangers::All(_));
            let says_not = page.contains("On a server for strangers it is not there.");
            assert_ne!(is_given, says_not, "{name}: what its page tells strangers");
        }
        for page in std::fs::read_dir(PAGES).unwrap() {
            let page = page.unwrap().path();
            let name = page.file_stem().unwrap().to_str().unwrap();
            assert!(tool(name).is_some(), "{} is of no tool", page.display());
        }
    }

    #[test]
    fn what_a_person_did_meanwhile_is_not_written_over() {
        use super::super::tests::{bench, call};
        let path = bench("rewrite");
        let parts = json!([{"id": "R1", "kind": "resistor"}]);
        let (told, wrong) = call("build", &json!({"path": path, "parts": parts}));
        assert!(!wrong, "{told}");
        let called = |was: &Project, name: &str| Project {
            name: name.to_owned(),
            ..was.clone()
        };
        let on_file = || Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let args = json!({"path": path});
        let mut act = Act::default();
        let mut call = Call {
            place: Place::Local,
            args: &args,
            act: &mut act,
        };
        let done = call.rewrite(|was| Ok(called(was, "Of the assistant")));
        assert!(done.unwrap().said.starts_with("Wrote "));
        assert_eq!(on_file().name, "Of the assistant");
        let done = call.rewrite(|was| {
            let theirs = called(was, "Of the person").write().unwrap();
            std::fs::write(&path, theirs).unwrap();
            Ok(called(was, "Of the assistant again"))
        });
        let why = done.unwrap_err();
        assert!(why.contains("changed meanwhile"), "{why}");
        assert_eq!(on_file().name, "Of the person");
    }

    #[test]
    fn a_tool_is_hidden_from_strangers_until_it_says_otherwise() {
        const NEW: Tool = Tool::new("new", "", "", Effect::Reads, |_| Ok(Vec::new()));
        assert!(matches!(NEW.strangers, Strangers::Nothing));
    }

    #[test]
    fn a_stranger_is_told_of_no_file_and_gives_no_list_without_an_end() {
        for tool in all() {
            if !matches!(tool.strangers, Strangers::All(_)) {
                continue;
            }
            let told = tool.told(false).to_string();
            for of_here in ["/home", "~/", "COM3", "Protobench window"] {
                assert!(!told.contains(of_here), "{}: {told}", tool.name);
            }
            for takes in tool.takes {
                let is_list = takes.check(&json!([])).is_ok();
                assert!(
                    !is_list || takes.most.is_some(),
                    "{} {}",
                    tool.name,
                    takes.name
                );
            }
        }
    }
}
