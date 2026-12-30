//! What is done, as it is written: `press: S1`, `wait: 500 ms`.

use protobench_parts::Keys;
use protobench_project::{Kind, Pick, Project, build, fill};

use crate::{
    Act, Flaw,
    amount::{plain, share, while_of},
    expect::{Check, checks, listed, no_part, part_called},
    tree::{Entry, Node, What},
};

/// For how long a key is held, and let go of, when several are typed one
/// after the other, in milliseconds.
const TYPED: u64 = 100;
/// The most steps a scenario has, and the most keys one of them types.
const MOST: usize = 10_000;
const KEYS: usize = 100;

/// One step of a scenario.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The line it begins on, from 1.
    pub line: usize,
    /// It on one line.
    pub text: String,
    pub(crate) moves: Vec<Move>,
}

/// What a step is made of.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Move {
    /// So many milliseconds go by.
    Wait(u64),
    Act(Act),
    /// A part set little by little, from what it is at to another setting, in
    /// so many milliseconds.
    Turn {
        part: usize,
        from: Kind,
        to: Kind,
        ms: u64,
    },
    Expect(Expect),
}

/// What must be true, and when.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Expect {
    pub(crate) checks: Vec<Check>,
    /// It may take this long to come true, in milliseconds.
    pub(crate) within: u64,
    /// And then it stays for this long.
    pub(crate) lasting: u64,
}

/// What the first word of a step may be.
const DOES: [&str; 6] = ["press", "release", "set", "type", "wait", "expect"];

/// Reads the steps, one after the other, with all that is wrong with them.
pub(crate) fn steps(project: &Project, node: &Node, pick: Pick) -> Result<Vec<Step>, Vec<Flaw>> {
    let What::List(all) = &node.what else {
        let said = pick(
            "the steps are a list, each on a line that begins with `- `",
            "os passos são uma lista, cada um numa linha que começa com `- `",
        );
        return Err(vec![Flaw::new(node.line, said)]);
    };
    if all.len() > MOST {
        let said = pick("too many steps", "passos demais");
        return Err(vec![Flaw::new(node.line, said)]);
    }
    // As the steps before leave it.
    let mut project = project.clone();
    let mut steps = Vec::new();
    let mut flaws = Vec::new();
    for node in all {
        match step(&mut project, node, pick) {
            Ok(moves) => steps.push(Step {
                line: node.line,
                text: told(node),
                moves,
            }),
            Err(flaw) => flaws.push(flaw),
        }
    }
    if flaws.is_empty() {
        Ok(steps)
    } else {
        Err(flaws)
    }
}

/// A step on one line, without the braces around all of it.
fn told(node: &Node) -> String {
    let text = node.inline();
    let inside = text
        .strip_prefix('{')
        .and_then(|text| text.strip_suffix('}'));
    inside.unwrap_or(&text).to_owned()
}

fn step(project: &mut Project, node: &Node, pick: Pick) -> Result<Vec<Move>, Flaw> {
    let entries = match &node.what {
        What::Map(entries) => &entries[..],
        _ => &[],
    };
    let does: Vec<&Entry> = entries
        .iter()
        .filter(|entry| DOES.contains(&entry.key.as_str()))
        .collect();
    let does = match does[..] {
        [does] => does,
        [] => {
            let said = pick(
                "a step begins with {does}, as in `- wait: 500 ms`",
                "um passo começa com {does}, como em `- wait: 500 ms`",
            );
            let does = listed(&DOES, pick);
            return Err(Flaw::new(node.line, fill(said, &[("does", &does)])));
        }
        [first, second, ..] => {
            let said = pick(
                "a step does one thing, and this one has `{first}` and `{second}`: make it two",
                "um passo faz uma coisa só, e este tem `{first}` e `{second}`: faça dois",
            );
            let with = [("first", first.key.as_str()), ("second", &second.key)];
            return Err(Flaw::new(second.line, fill(said, &with)));
        }
    };
    let step = Written {
        does,
        entries,
        pick,
    };
    match does.key.as_str() {
        "press" => step.press(project),
        "release" => {
            step.only(&["key"])?;
            let part = step.button(project)?;
            let key = step.key(project, part)?;
            Ok(vec![hold(part, key, false)])
        }
        "set" => step.set(project),
        "type" => {
            step.only(&[])?;
            Ok(vec![Move::Act(Act::Type(step.text(does)?.to_owned()))])
        }
        "wait" => {
            step.only(&[])?;
            Ok(vec![Move::Wait(step.time(does)?)])
        }
        _ => {
            step.only(&["within", "for"])?;
            let time = |key| step.get(key).map_or(Ok(0), |entry| step.time(entry));
            Ok(vec![Move::Expect(Expect {
                checks: checks(project, &does.value, pick)?,
                within: time("within")?,
                lasting: time("for")?,
            })])
        }
    }
}

fn hold(part: usize, key: Option<usize>, down: bool) -> Move {
    Move::Act(Act::Hold { part, key, down })
}

/// A step as it is written: what it does, and all that is said of it.
struct Written<'a> {
    does: &'a Entry,
    entries: &'a [Entry],
    pick: Pick,
}

impl<'a> Written<'a> {
    fn get(&self, key: &str) -> Option<&'a Entry> {
        self.entries.iter().find(|entry| entry.key == key)
    }

    /// Refuses what is said beside that means nothing here.
    fn only(&self, keys: &[&str]) -> Result<(), Flaw> {
        let is_known =
            |entry: &&Entry| entry.key == self.does.key || keys.contains(&entry.key.as_str());
        let Some(other) = self.entries.iter().find(|entry| !is_known(entry)) else {
            return Ok(());
        };
        let said = if keys.is_empty() {
            (self.pick)(
                "`{does}` goes alone in its step, and this one has `{other}`",
                "`{does}` vai sozinho no passo, e este tem `{other}`",
            )
        } else {
            (self.pick)(
                "beside `{does}` goes {keys}, and this one has `{other}`",
                "junto de `{does}` vai {keys}, e este tem `{other}`",
            )
        };
        let keys = listed(keys, self.pick);
        let with = [
            ("does", self.does.key.as_str()),
            ("other", &other.key),
            ("keys", &keys),
        ];
        Err(Flaw::new(other.line, fill(said, &with)))
    }

    fn text(&self, entry: &'a Entry) -> Result<&'a str, Flaw> {
        entry.value.text().ok_or_else(|| {
            let said = (self.pick)(
                "`{key}` has no text after it; one with a # in it goes between quotes",
                "`{key}` não tem um texto depois; um que tem # vai entre aspas",
            );
            Flaw::new(entry.line, fill(said, &[("key", &entry.key)]))
        })
    }

    fn time(&self, entry: &'a Entry) -> Result<u64, Flaw> {
        let time = while_of(self.text(entry)?, self.pick);
        time.map_err(|said| Flaw::new(entry.line, said))
    }

    fn part(&self, project: &Project) -> Result<usize, Flaw> {
        let name = self.text(self.does)?;
        part_called(project, name).ok_or_else(|| {
            let said = no_part(project, name, self.pick);
            Flaw::new(self.does.line, said)
        })
    }

    /// The part that is held down, which has a button.
    fn button(&self, project: &Project) -> Result<usize, Flaw> {
        let part = self.part(project)?;
        let kind = project.parts[part].kind;
        if matches!(kind, Kind::Button | Kind::Encoder { .. } | Kind::Keypad) {
            return Ok(part);
        }
        let settings = settings(kind);
        let said = if settings.is_empty() {
            (self.pick)("{name} is no button", "{name} não é um botão")
        } else {
            (self.pick)(
                "{name} is no button: it is set, as in `- set: {name}` with {settings}",
                "{name} não é um botão: ele se ajusta, como em `- set: {name}` com {settings}",
            )
        };
        let settings = listed(settings, self.pick);
        let name = &project.parts[part].id;
        let said = fill(said, &[("name", name), ("settings", &settings)]);
        Err(Flaw::new(self.does.line, said))
    }

    /// The keys of a keypad that are named, by `key` or by `keys`.
    fn named(&self, entry: &'a Entry) -> Result<Vec<usize>, Flaw> {
        let text = self.text(entry)?;
        let keys: Option<Vec<usize>> = text.chars().map(Keys::named).collect();
        let keys = keys.filter(|keys| !keys.is_empty() && keys.len() <= KEYS);
        keys.ok_or_else(|| {
            let names = String::from_iter(Keys::NAMES);
            let said = (self.pick)(
                "`{text}` is not on the keypad, which has {names}",
                "`{text}` não está no teclado, que tem {names}",
            );
            let said = fill(said, &[("text", text), ("names", &names)]);
            Flaw::new(entry.line, said)
        })
    }

    /// The one key of a keypad, and none of any other button.
    fn key(&self, project: &Project, part: usize) -> Result<Option<usize>, Flaw> {
        let is_keypad = project.parts[part].kind == Kind::Keypad;
        let entry = self.get("key");
        let said = match (is_keypad, entry) {
            (false, None) => return Ok(None),
            (true, Some(entry)) => match self.named(entry)?[..] {
                [key] => return Ok(Some(key)),
                _ => (self.pick)(
                    "`key` is one key; several, one after the other, are `keys`",
                    "`key` é uma tecla só; várias, uma depois da outra, são `keys`",
                ),
            },
            (true, None) => (self.pick)(
                "this is a keypad: say which key, as in `key: 5`",
                "este é um teclado: diga qual tecla, como em `key: 5`",
            ),
            (false, Some(_)) => (self.pick)(
                "only a keypad has keys to name",
                "só um teclado tem teclas pra dizer",
            ),
        };
        let line = entry.map_or(self.does.line, |entry| entry.line);
        Err(Flaw::new(line, said))
    }

    /// Held until it is released, or for a while; or keys typed one by one.
    fn press(&self, project: &Project) -> Result<Vec<Move>, Flaw> {
        let part = self.button(project)?;
        let held = self.get("for").map(|entry| self.time(entry)).transpose()?;
        let is_keypad = project.parts[part].kind == Kind::Keypad;
        if let Some(entry) = self.get("keys").filter(|_| is_keypad) {
            self.only(&["keys", "for"])?;
            let held = held.unwrap_or(TYPED);
            let keys = self.named(entry)?;
            let moves = keys.into_iter().flat_map(|key| {
                [
                    hold(part, Some(key), true),
                    Move::Wait(held),
                    hold(part, Some(key), false),
                    Move::Wait(TYPED),
                ]
            });
            return Ok(moves.collect());
        }
        self.only(if is_keypad {
            &["key", "keys", "for"]
        } else {
            &["for"]
        })?;
        let key = self.key(project, part)?;
        let mut moves = vec![hold(part, key, true)];
        if let Some(ms) = held {
            moves.extend([Move::Wait(ms), hold(part, key, false)]);
        }
        Ok(moves)
    }

    /// Sets a part, at once or little by little, and leaves it so in
    /// `project` for the steps after this one.
    fn set(&self, project: &mut Project) -> Result<Vec<Move>, Flaw> {
        let part = self.part(project)?;
        let from = project.parts[part].kind;
        let known = settings(from);
        let id = project.parts[part].id.clone();
        let mut to = from;
        let mut count = 0;
        for entry in self.entries {
            if entry.key == self.does.key || entry.key == "over" {
                continue;
            }
            count += 1;
            let at = |said: String| Flaw::new(entry.line, said);
            if !known.contains(&entry.key.as_str()) {
                return Err(at(self.no_setting(&id, &entry.key, known)));
            }
            to = setting(to, &entry.key, self.text(entry)?, self.pick).map_err(at)?;
        }
        let at = |said: String| Flaw::new(self.does.line, said);
        if count == 0 {
            return Err(at(self.no_setting(&id, "", known)));
        }
        project.parts[part].kind = to;
        // What is out of what a part can be is told by whoever makes it: with
        // a program that does nothing.
        build(project, &[0xCFFF]).map_err(|problem| at(problem.to_string()))?;
        let Some(over) = self.get("over") else {
            return Ok(vec![Move::Act(Act::Set { part, kind: to })]);
        };
        if between(from, to, 0.5).is_none() {
            let said = (self.pick)(
                "this goes from one to the other at once, with nothing in between: leave `over` \
                 out",
                "isto passa de um pro outro de uma vez, sem meio-termo: tire o `over`",
            );
            return Err(Flaw::new(over.line, said));
        }
        let ms = self.time(over)?;
        Ok(vec![Move::Turn { part, from, to, ms }])
    }

    fn no_setting(&self, id: &str, key: &str, known: &[&str]) -> String {
        let said = match (known.is_empty(), key.is_empty()) {
            (true, _) => (self.pick)(
                "there is nothing to set on {id}",
                "não há o que ajustar em {id}",
            ),
            (false, true) => (self.pick)(
                "say what to set on {id}: {known}",
                "diga o que ajustar em {id}: {known}",
            ),
            (false, false) => (self.pick)(
                "{id} has no `{key}` to set: it has {known}",
                "{id} não tem `{key}` pra ajustar: tem {known}",
            ),
        };
        let known = listed(known, self.pick);
        fill(said, &[("id", id), ("key", key), ("known", &known)])
    }
}

/// What a person sets on a part with the bench running.
fn settings(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Potentiometer { .. } => &["turn"],
        Kind::LightSensor { .. } => &["light"],
        Kind::TemperatureSensor { .. } => &["celsius"],
        Kind::DistanceSensor { .. } => &["cm"],
        Kind::MotionSensor { .. } => &["moving"],
        Kind::Switch { .. } => &["closed"],
        Kind::Dht11 { .. } | Kind::Dht22 { .. } => &["celsius", "humidity"],
        Kind::Encoder { .. } => &["position"],
        _ => &[],
    }
}

/// A part with one of its settings changed.
fn setting(kind: Kind, key: &str, text: &str, pick: Pick) -> Result<Kind, String> {
    let warm = || plain(text, &["°C", "°", "C"], pick);
    let yes = || match text {
        "yes" | "true" => Ok(true),
        "no" | "false" => Ok(false),
        _ => {
            let said = pick("`{key}` is yes or no", "`{key}` é yes ou no");
            Err(fill(said, &[("key", key)]))
        }
    };
    let set = match kind {
        Kind::Potentiometer { ohms, .. } => Kind::Potentiometer {
            ohms,
            turn: share(text, pick)?,
        },
        Kind::LightSensor { .. } => Kind::LightSensor {
            light: share(text, pick)?,
        },
        Kind::TemperatureSensor { .. } => Kind::TemperatureSensor { celsius: warm()? },
        Kind::DistanceSensor { .. } => Kind::DistanceSensor {
            cm: plain(text, &["cm"], pick)?,
        },
        Kind::MotionSensor { .. } => Kind::MotionSensor { moving: yes()? },
        Kind::Switch { .. } => Kind::Switch { closed: yes()? },
        Kind::Encoder { .. } => {
            let position = text.parse().map_err(|_| {
                let said = pick(
                    "`position` is a whole number of clicks",
                    "`position` é um número inteiro de cliques",
                );
                said.to_owned()
            })?;
            Kind::Encoder { position }
        }
        Kind::Dht11 { humidity, .. } if key == "celsius" => Kind::Dht11 {
            celsius: warm()?,
            humidity,
        },
        Kind::Dht11 { celsius, .. } => Kind::Dht11 {
            celsius,
            humidity: plain(text, &["%"], pick)?,
        },
        Kind::Dht22 { humidity, .. } if key == "celsius" => Kind::Dht22 {
            celsius: warm()?,
            humidity,
        },
        Kind::Dht22 { celsius, .. } => Kind::Dht22 {
            celsius,
            humidity: plain(text, &["%"], pick)?,
        },
        other => other,
    };
    Ok(set)
}

/// A setting on the way from one to another, `part` of the way there. `None`
/// for one that has nothing in between.
pub(crate) fn between(from: Kind, to: Kind, part: f64) -> Option<Kind> {
    if part >= 1.0 {
        return Some(to);
    }
    let mix = |from: f64, to: f64| from + (to - from) * part;
    let kind = match (from, to) {
        (Kind::Potentiometer { turn: a, .. }, Kind::Potentiometer { ohms, turn: b }) => {
            Kind::Potentiometer {
                ohms,
                turn: mix(a, b),
            }
        }
        (Kind::LightSensor { light: a }, Kind::LightSensor { light: b }) => {
            Kind::LightSensor { light: mix(a, b) }
        }
        (Kind::TemperatureSensor { celsius: a }, Kind::TemperatureSensor { celsius: b }) => {
            Kind::TemperatureSensor { celsius: mix(a, b) }
        }
        (Kind::DistanceSensor { cm: a }, Kind::DistanceSensor { cm: b }) => {
            Kind::DistanceSensor { cm: mix(a, b) }
        }
        (
            Kind::Dht11 { celsius, humidity },
            Kind::Dht11 {
                celsius: warm,
                humidity: damp,
            },
        ) => Kind::Dht11 {
            celsius: mix(celsius, warm),
            humidity: mix(humidity, damp),
        },
        (
            Kind::Dht22 { celsius, humidity },
            Kind::Dht22 {
                celsius: warm,
                humidity: damp,
            },
        ) => Kind::Dht22 {
            celsius: mix(celsius, warm),
            humidity: mix(humidity, damp),
        },
        _ => return None,
    };
    Some(kind)
}
