//! `report`: what an assistant shows its person when Protobench itself went
//! wrong. Nothing is sent from here.

use std::sync::LazyLock;

use protobench_report::{Recorder, SAW};
use serde_json::Value;

use super::tool::{Effect, Given, Takes, Tool, say};
use crate::{
    faults::{self, Ready},
    trail,
};

/// What a report adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "report",
    "Write down a fault of Protobench",
    "For when Protobench itself goes wrong: a part that does not behave \
                as the real one, a call that failed in the middle, a simulation that stopped at \
                something it should do. Not for a circuit or a program that is wrong. Answers a \
                report with what you saw, the version and the system, what broke if something \
                did, and the tools that were called, by name; and a link that opens an issue \
                with it on GitHub. It sends nothing: show both to the person, who decides. Do \
                not open the link or post the report for them.",
    Effect::Reads,
    |call| say(report(call.args)),
)
.at(140)
.takes(&[Takes::new(
    "saw",
    Given::Text,
    "What went wrong, what was expected instead, and the \
                                    shortest steps that lead there, in 4000 letters at most. \
                                    Nothing private: anyone may read it.",
)
.needed()])
.doing(["writing a report…", "escrevendo um relato…"])];

/// What this server did, and what broke in it that was not told of yet.
static SEEN: LazyLock<(Recorder, Ready)> =
    LazyLock::new(|| (trail::recorder(String::new(), "mcp"), Ready::default()));

/// From now on, what breaks in the middle of a call is there to report.
pub(super) fn watch() {
    let (recorder, ready) = &*SEEN;
    // It goes on after a call that breaks, so that there is nothing to keep
    // for the next start.
    faults::watch(recorder.clone(), ready.clone(), None);
}

/// A tool was called: all that is kept of a call is its name.
pub(super) fn called(tool: &'static str) {
    SEEN.0.note("called a tool", tool);
}

/// The report of what the assistant saw, for the person to do what they want
/// with.
pub(super) fn report(args: &Value) -> Result<String, String> {
    let saw = args["saw"].as_str().map(str::trim).unwrap_or_default();
    if saw.is_empty() {
        return Err(
            "`saw` is needed: what went wrong, what was expected, and the steps that lead there"
                .to_owned(),
        );
    }
    let long = saw.chars().count();
    if long > SAW {
        return Err(format!("`saw` is {long} letters, and {SAW} is the most"));
    }
    let (recorder, ready) = &*SEEN;
    let mut caught = ready.take().unwrap_or_else(|| ready.told(recorder));
    recorder.tell(&mut caught.report, saw);
    Ok(format!(
        "Nothing was sent, and nothing will be by itself. Show this to the person, who decides. \
         This opens an issue on GitHub with the short of it already written, in their browser, \
         and it is posted only if they post it, for anyone to read:\n{}\n\nThe whole report, to \
         copy where they like:\n{}",
        caught.report.issue(),
        caught.report.text(),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_went_wrong_here_is_for_no_stranger() {
        use super::super::tool::tests::has;
        has("report", false);
    }
}
