//! `report`: what an assistant shows its person when Protobench itself went
//! wrong. Nothing is sent from here.

use std::sync::LazyLock;

use protobench_report::{Recorder, SAW};
use serde_json::Value;

use crate::{
    faults::{self, Ready},
    trail,
};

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
