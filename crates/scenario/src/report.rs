//! What came of the scenarios of a project, for a person, for a program and
//! for a CI.

use std::fmt::Write as _;

use protobench_project::{Pick, fill};
use serde_json::{Value, json};

use crate::{End, Failure, Flaw, Mark, Outcome, amount::lasting};

/// What came of a file of scenarios.
#[derive(Debug, Clone, PartialEq)]
pub struct Tried {
    /// The file, as a person finds it.
    pub file: String,
    /// What came of each of its scenarios.
    pub outcomes: Vec<Outcome>,
    /// What is wrong with it, when it could not be read: then nothing of it
    /// was tried.
    pub flaws: Vec<Flaw>,
}

/// What came of all that was tried of a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// What the project is called.
    pub project: String,
    /// Each file, in the order they were tried.
    pub tried: Vec<Tried>,
}

impl Report {
    /// Every scenario that was tried.
    pub fn outcomes(&self) -> impl Iterator<Item = &Outcome> {
        self.tried.iter().flat_map(|tried| &tried.outcomes)
    }

    /// Whether every file was read.
    pub fn is_read(&self) -> bool {
        self.tried.iter().all(|tried| tried.flaws.is_empty())
    }

    /// Whether every file was read and every scenario of them passed, and
    /// there was one.
    pub fn is_passed(&self) -> bool {
        let mut all = self.outcomes().peekable();
        self.is_read() && all.peek().is_some() && all.all(Outcome::is_passed)
    }

    /// How long the bench went for, in simulated milliseconds.
    pub fn ms(&self) -> u64 {
        self.outcomes().map(|outcome| outcome.ms).sum()
    }

    /// It for a person at a terminal. `seconds` is how long it took by the
    /// clock.
    pub fn human(&self, seconds: f64, pick: Pick) -> String {
        let mut text = String::new();
        for tried in &self.tried {
            let _ = writeln!(text, "{}", plain(&tried.file));
            for flaw in &tried.flaws {
                let line = pick("line", "linha");
                let _ = writeln!(text, "  {line} {}: {}", flaw.line, plain(&flaw.said));
            }
            for outcome in &tried.outcomes {
                tell(&mut text, outcome, pick);
            }
            text.push('\n');
        }
        text + &self.sum(seconds, pick) + "\n"
    }

    /// All of it in a line.
    fn sum(&self, seconds: f64, pick: Pick) -> String {
        let passed = self.outcomes().filter(|o| o.is_passed()).count();
        let failed = self.outcomes().count() - passed;
        let unread = self.tried.iter().filter(|t| !t.flaws.is_empty()).count();
        let mut text = fill(
            pick(
                "{passed} passed, {failed} failed",
                "{passed} passaram, {failed} falharam",
            ),
            &[
                ("passed", &passed.to_string()),
                ("failed", &failed.to_string()),
            ],
        );
        if unread > 0 {
            let more = if unread == 1 {
                pick(
                    ", 1 file could not be read",
                    ", 1 arquivo não pôde ser lido",
                )
            } else {
                pick(
                    ", {unread} files could not be read",
                    ", {unread} arquivos não puderam ser lidos",
                )
            };
            text += &fill(more, &[("unread", &unread.to_string())]);
        }
        if self.ms() == 0 || seconds <= 0.0 {
            return text + ".";
        }
        #[allow(clippy::cast_precision_loss)]
        let simulated = self.ms() as f64 / 1e3;
        let pace = pick(
            ". {simulated} s of the bench in {seconds} s: {pace} simulated seconds each second.",
            ". {simulated} s de bancada em {seconds} s: {pace} segundos simulados por segundo.",
        );
        text + &fill(
            pace,
            &[
                ("simulated", &format!("{simulated:.1}")),
                ("seconds", &format!("{seconds:.2}")),
                ("pace", &format!("{:.1}", simulated / seconds)),
            ],
        )
    }

    /// It for a program. `seconds` is how long it took by the clock: all the
    /// rest is the same each time.
    pub fn json(&self, seconds: f64) -> Value {
        let files = self.tried.iter().map(|tried| {
            let flaws = tried.flaws.iter();
            let flaws = flaws.map(|flaw| json!({ "line": flaw.line, "said": flaw.said }));
            json!({
                "file": tried.file,
                "flaws": flaws.collect::<Vec<_>>(),
                "scenarios": tried.outcomes.iter().map(outcome).collect::<Vec<_>>(),
            })
        });
        json!({
            "project": self.project,
            "passed": self.is_passed(),
            "simulated_ms": self.ms(),
            "real_seconds": seconds,
            "files": files.collect::<Vec<_>>(),
        })
    }

    /// It as `JUnit` writes one, which every CI reads. The times are of the
    /// simulation.
    pub fn junit(&self) -> String {
        let count = |tried: &Tried| {
            let ends = tried.outcomes.iter().map(|outcome| &outcome.end);
            let failed = ends.clone().filter(|e| matches!(e, End::Failed(_)));
            let broke = ends.filter(|e| matches!(e, End::Broke(_)));
            let unread = usize::from(!tried.flaws.is_empty());
            (
                tried.outcomes.len() + unread,
                failed.count(),
                broke.count() + unread,
            )
        };
        let all = self.tried.iter().map(count);
        let (tests, failures, errors) = all.fold((0, 0, 0), |sum, one| {
            (sum.0 + one.0, sum.1 + one.1, sum.2 + one.2)
        });
        let mut text = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        let _ = writeln!(
            text,
            "<testsuites name=\"{}\" tests=\"{tests}\" failures=\"{failures}\" \
             errors=\"{errors}\" time=\"{}\">",
            escaped(&self.project),
            time(self.ms())
        );
        for tried in &self.tried {
            let (tests, failures, errors) = count(tried);
            let file = escaped(&tried.file);
            let ms = tried.outcomes.iter().map(|outcome| outcome.ms).sum();
            let _ = writeln!(
                text,
                "  <testsuite name=\"{file}\" tests=\"{tests}\" failures=\"{failures}\" \
                 errors=\"{errors}\" time=\"{}\">",
                time(ms)
            );
            if let Some(flaw) = tried.flaws.first() {
                let told: Vec<String> = tried.flaws.iter().map(ToString::to_string).collect();
                let _ = writeln!(
                    text,
                    "    <testcase name=\"{file}\" classname=\"{file}\" file=\"{file}\" \
                     line=\"{}\" time=\"0.000\">\n      <error message=\"{}\">{}</error>\n    \
                     </testcase>",
                    flaw.line,
                    escaped(&flaw.said),
                    escaped(&told.join("\n"))
                );
            }
            for outcome in &tried.outcomes {
                case(&mut text, &file, outcome);
            }
            text += "  </testsuite>\n";
        }
        text + "</testsuites>\n"
    }

    /// What the log of GitHub Actions takes to mark each line that is wrong
    /// in the files of a pull request. `folder` is where the files are, from
    /// the top of the repository.
    pub fn marks(&self, folder: &str) -> String {
        let mut text = String::new();
        for tried in &self.tried {
            let file = if folder.is_empty() {
                tried.file.clone()
            } else {
                format!("{}/{}", folder.trim_end_matches('/'), tried.file)
            };
            let mut mark = |line: usize, title: &str, said: &str| {
                let _ = writeln!(
                    text,
                    "::error file={},line={line},title={}::{}",
                    property(&file),
                    property(title),
                    message(said)
                );
            };
            for flaw in &tried.flaws {
                mark(flaw.line, "This is not a scenario yet", &flaw.said);
            }
            for outcome in &tried.outcomes {
                match &outcome.end {
                    End::Passed => {}
                    End::Broke(why) => mark(outcome.line, &outcome.name, why),
                    End::Failed(failure) => {
                        mark(failure.line, &outcome.name, &all_of(failure));
                    }
                }
            }
        }
        text
    }
}

/// The first letter as a sentence begins.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    let mut text: String = first.chain(letters).collect();
    if !text.ends_with(['.', '!', '?']) {
        text.push('.');
    }
    text
}

/// A text as a terminal shows it, on one line. A project may come from anyone,
/// and what it is called or says is not to move the cursor, nor to give a
/// command to the log of a CI.
fn plain(text: &str) -> String {
    text.replace(|c: char| c.is_control() && c != '\t', "\u{fffd}")
}

/// A scenario, for a person.
fn tell(text: &mut String, outcome: &Outcome, pick: Pick) {
    let word = if outcome.is_passed() {
        pick("ok  ", "ok   ")
    } else {
        pick("FAIL", "FALHA")
    };
    let _ = writeln!(
        text,
        "  {word} {} ({})",
        plain(&outcome.name),
        lasting(outcome.ms)
    );
    match &outcome.end {
        End::Passed => return,
        End::Broke(why) => {
            let _ = writeln!(text, "       {}", plain(&sentence(why)));
        }
        End::Failed(failure) => {
            let at = pick("line {line}, at {ms}", "linha {line}, em {ms}");
            let line = failure.line.to_string();
            let at = fill(at, &[("line", &line), ("ms", &lasting(failure.ms))]);
            let step = if failure.step.is_empty() {
                String::new()
            } else {
                format!(": {}", plain(&failure.step))
            };
            let _ = writeln!(text, "       {at}{step}");
            for missed in &failure.missed {
                let (expected, seen) = (sentence(&missed.expected), sentence(&missed.seen));
                let told = format!("{expected} {seen}");
                let _ = writeln!(text, "         {}", plain(&told));
            }
            if let Some(hint) = &failure.hint {
                let _ = writeln!(text, "         {}", plain(hint));
            }
        }
    }
    if !outcome.said.is_empty() {
        let last = pick("The last the board said:", "O último que a placa disse:");
        let _ = writeln!(text, "       {last}");
        for line in &outcome.said {
            let _ = writeln!(text, "         | {}", plain(line));
        }
    }
}

impl Outcome {
    /// Why it is not as it should be, in lines. Empty when it is.
    pub fn why(&self) -> String {
        match &self.end {
            End::Passed => String::new(),
            End::Broke(why) => sentence(why),
            End::Failed(failure) => all_of(failure),
        }
    }
}

/// All that a failure says, in lines.
fn all_of(failure: &Failure) -> String {
    let missed = failure.missed.iter();
    let missed =
        missed.map(|missed| format!("{} {}", sentence(&missed.expected), sentence(&missed.seen)));
    let mut all: Vec<String> = missed.collect();
    all.extend(failure.hint.clone());
    all.join("\n")
}

fn outcome(outcome: &Outcome) -> Value {
    let steps = outcome.steps.iter().map(|(line, text, mark)| {
        let (state, at) = match mark {
            Mark::Waiting => ("not reached", None),
            Mark::Doing => ("not finished", None),
            Mark::Passed(at) => ("passed", Some(at)),
            Mark::Failed(at) => ("failed", Some(at)),
        };
        json!({ "line": line, "text": text, "state": state, "at_ms": at })
    });
    let mut all = json!({
        "name": outcome.name,
        "line": outcome.line,
        "passed": outcome.is_passed(),
        "simulated_ms": outcome.ms,
        "steps": steps.collect::<Vec<_>>(),
        "serial": outcome.said,
    });
    match &outcome.end {
        End::Passed => {}
        End::Broke(why) => all["error"] = json!(why),
        End::Failed(failure) => {
            let missed = failure.missed.iter().map(|missed| {
                json!({ "line": missed.line, "expected": missed.expected, "seen": missed.seen })
            });
            all["failure"] = json!({
                "line": failure.line,
                "at_ms": failure.ms,
                "step": failure.step,
                "missed": missed.collect::<Vec<_>>(),
                "hint": failure.hint,
            });
        }
    }
    all
}

/// Milliseconds as `JUnit` has a time, in seconds.
fn time(ms: u64) -> String {
    format!("{}.{:03}", ms / 1_000, ms % 1_000)
}

fn case(text: &mut String, file: &str, outcome: &Outcome) {
    let _ = write!(
        text,
        "    <testcase name=\"{}\" classname=\"{file}\" file=\"{file}\" line=\"{}\" time=\"{}\"",
        escaped(&outcome.name),
        outcome.line,
        time(outcome.ms)
    );
    let (tag, message, told) = match &outcome.end {
        End::Passed => {
            *text += "/>\n";
            return;
        }
        End::Broke(why) => ("error", why.clone(), why.clone()),
        End::Failed(failure) => {
            let first = failure.missed.first();
            let first = first.map(|missed| sentence(&missed.expected));
            let mut told = format!("line {}, at {}", failure.line, lasting(failure.ms));
            if !failure.step.is_empty() {
                let _ = write!(told, ": {}", failure.step);
            }
            told = told + "\n" + &all_of(failure);
            ("failure", first.unwrap_or_default(), told)
        }
    };
    let _ = writeln!(
        text,
        ">\n      <{tag} message=\"{}\">{}</{tag}>",
        escaped(&message),
        escaped(&told)
    );
    if !outcome.said.is_empty() {
        let said = escaped(&outcome.said.join("\n"));
        let _ = writeln!(text, "      <system-out>{said}</system-out>");
    }
    *text += "    </testcase>\n";
}

/// A text inside of XML. What a board says may have anything in it, and XML
/// has no way at all to write some of that.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' | '\t' => out.push(letter),
            '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            letter if letter.is_control() => out.push('\u{fffd}'),
            letter => out.push(letter),
        }
    }
    out
}

/// A text in a command of the log of GitHub Actions.
fn message(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn property(text: &str) -> String {
    message(text).replace(':', "%3A").replace(',', "%2C")
}
