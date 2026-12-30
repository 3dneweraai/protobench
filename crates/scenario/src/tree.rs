//! A scenario as it is written: YAML, with the line each thing is on.

use protobench_project::{Pick, fill};
use saphyr_parser::{Event, Parser, ScalarStyle, ScanError};

use crate::Flaw;

/// The most a file of scenarios takes, in bytes.
const LARGEST: usize = 256 * 1024;
/// How far one thing may be inside another. A scenario takes five.
const DEEPEST: usize = 12;

/// Something written, and the line it begins on, from 1.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Node {
    pub(crate) line: usize,
    pub(crate) what: What,
}

/// What is written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum What {
    /// Nothing at all after the name of something.
    Nothing,
    /// A word, a number or a text, as it is written: what it means is told by
    /// where it is.
    Text(String),
    List(Vec<Node>),
    Map(Vec<Entry>),
}

/// Something with a name.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub(crate) line: usize,
    pub(crate) key: String,
    pub(crate) value: Node,
}

impl Node {
    /// The text that is written, when it is one.
    pub(crate) fn text(&self) -> Option<&str> {
        match &self.what {
            What::Text(text) => Some(text),
            _ => None,
        }
    }

    /// It on one line, as it could have been written.
    pub(crate) fn inline(&self) -> String {
        match &self.what {
            What::Nothing => String::new(),
            What::Text(text) => text.clone(),
            What::List(all) => {
                let all: Vec<String> = all.iter().map(Self::inline).collect();
                format!("[{}]", all.join(", "))
            }
            What::Map(all) => {
                let one = |entry: &Entry| format!("{}: {}", entry.key, entry.value.inline());
                let all: Vec<String> = all.iter().map(one).collect();
                format!("{{{}}}", all.join(", "))
            }
        }
    }
}

/// A list or a map that is not over yet.
enum Open {
    List(usize, Vec<Node>),
    /// With the name that waits for what it is the name of.
    Map(usize, Vec<Entry>, Option<(usize, String)>),
}

impl Open {
    fn close(self) -> Node {
        match self {
            Self::List(line, all) => Node {
                line,
                what: What::List(all),
            },
            Self::Map(line, all, _) => Node {
                line,
                what: What::Map(all),
            },
        }
    }

    fn take(&mut self, node: Node, pick: Pick) -> Result<(), Flaw> {
        match self {
            Self::List(_, all) => all.push(node),
            Self::Map(_, all, waiting) => match waiting.take() {
                Some((line, key)) => all.push(Entry {
                    line,
                    key,
                    value: node,
                }),
                None => {
                    let What::Text(key) = node.what else {
                        let said = pick(
                            "a name comes before a colon, and here there is none",
                            "antes dos dois-pontos vem um nome, e aqui não há nenhum",
                        );
                        return Err(Flaw::new(node.line, said));
                    };
                    if all.iter().any(|entry| entry.key == key) {
                        let said = pick(
                            "`{key}` is here twice: only one of them would count",
                            "`{key}` aparece duas vezes: só uma delas valeria",
                        );
                        return Err(Flaw::new(node.line, fill(said, &[("key", &key)])));
                    }
                    *waiting = Some((node.line, key));
                }
            },
        }
        Ok(())
    }
}

/// Every document of a file, which `---` parts.
pub(crate) fn documents(text: &str, pick: Pick) -> Result<Vec<Node>, Flaw> {
    if text.len() > LARGEST {
        let said = pick(
            "a file of scenarios takes 256 KB at most",
            "um arquivo de cenários tem no máximo 256 KB",
        );
        return Err(Flaw::new(1, said));
    }
    let mut parser = Parser::new_from_str(text);
    let mut all = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    while let Some(next) = parser.next_event() {
        let (event, span) = next.map_err(|error| broken(text, &error, pick))?;
        let line = span.start.line();
        let begun = match event {
            Event::SequenceStart(..) => Some(Open::List(line, Vec::new())),
            Event::MappingStart(..) => Some(Open::Map(line, Vec::new(), None)),
            _ => None,
        };
        if let Some(begun) = begun {
            if open.len() >= DEEPEST {
                let said = pick(
                    "too many things one inside the other",
                    "coisas demais uma dentro da outra",
                );
                return Err(Flaw::new(line, said));
            }
            open.push(begun);
            continue;
        }
        let done = match event {
            Event::Scalar(text, style, ..) => {
                let is_nothing = text.is_empty() && style == ScalarStyle::Plain;
                let what = if is_nothing {
                    What::Nothing
                } else {
                    What::Text(text.into_owned())
                };
                Some(Node { line, what })
            }
            Event::SequenceEnd | Event::MappingEnd => open.pop().map(Open::close),
            Event::Alias(..) => {
                let said = pick(
                    "a text that begins with * goes between quotes",
                    "um texto que começa com * vai entre aspas",
                );
                return Err(Flaw::new(line, said));
            }
            _ => None,
        };
        let Some(node) = done else { continue };
        match open.last_mut() {
            Some(open) => open.take(node, pick)?,
            None => all.push(node),
        }
    }
    Ok(all)
}

/// What to say of a file that is no YAML. What the parser says is for who
/// knows its rules: the ones people trip over are told first.
fn broken(text: &str, error: &ScanError, pick: Pick) -> Flaw {
    let line = error.marker().line().max(1);
    let written = text.lines().nth(line - 1).unwrap_or_default();
    let value = written.split_once(": ").map_or("", |(_, value)| value);
    let value = value.trim_start();
    let hint = if written.contains('\t') {
        pick(
            "there is a tab in this line, and only spaces put one thing inside another",
            "há um tab nesta linha, e só espaços põem uma coisa dentro da outra",
        )
    } else if value.starts_with(['>', '|', '*', '&', '%', '@', '`', '!']) {
        pick(
            "a text that begins with a sign goes between quotes; for an amount, write \
             `above 3 V` or `below 20 mA`",
            "um texto que começa com um sinal vai entre aspas; para uma quantidade, escreva \
             `above 3 V` ou `below 20 mA`",
        )
    } else if value.contains(": ") {
        pick(
            "a text with a colon and a space in it goes between quotes",
            "um texto que tem dois-pontos e espaço vai entre aspas",
        )
    } else {
        pick(
            "this is not written as YAML is: see how far each line is from the margin",
            "isto não está escrito como YAML: veja a distância de cada linha até a margem",
        )
    };
    Flaw::new(line, format!("{hint} ({})", error.info()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Vec<Node>, Flaw> {
        documents(text, |english, _| english)
    }

    #[test]
    fn everything_knows_its_line() {
        let all =
            read("name: One\nsteps:\n  - wait: 1 s\n  - expect: { D1: lit }\n---\nname: Two\n");
        let all = all.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].line, all[1].line), (1, 6));
        let What::Map(entries) = &all[0].what else {
            panic!("{all:?}")
        };
        assert_eq!(entries[1].key, "steps");
        let What::List(steps) = &entries[1].value.what else {
            panic!("{entries:?}")
        };
        assert_eq!((steps[0].line, steps[1].line), (3, 4));
        assert_eq!(steps[1].inline(), "{expect: {D1: lit}}");
    }

    #[test]
    fn what_people_trip_over_is_told_with_its_line() {
        for (text, line, told) in [
            ("a: 1\na: 2\n", 2, "`a` is here twice"),
            ("a: 1\nb: > 3 V\n", 2, "above 3 V"),
            ("a: 1\nb: Temp: 25\n", 2, "between quotes"),
            ("a: 1\nb: *ready\n", 2, "between quotes"),
            ("a:\n  - b: [1, 2\n", 2, "YAML"),
        ] {
            let flaw = read(text).unwrap_err();
            assert!(flaw.said.contains(told), "{text:?}: {flaw}");
            assert!(flaw.line >= line, "{text:?}: {flaw}");
        }
    }

    #[test]
    fn a_file_made_to_hurt_is_refused() {
        assert!(read(&"[".repeat(100_000)).is_err());
        assert!(read(&"a".repeat(LARGEST + 1)).is_err());
        assert!(read("a: &x [1]\nb: *x\n").is_err());
    }
}
