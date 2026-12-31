//! Points of a project recorded while it runs, for the tests of the
//! instruments.

use protobench_contracts::Span;
use protobench_instruments::Capture;
use protobench_project::{Built, Recording, Terminal};

/// Records some points for a time, a slice of it at once, and has `each` look
/// after every slice.
pub(crate) fn record_by(
    built: &mut Built,
    points: &[Terminal],
    span: Span,
    slice: Span,
    mut each: impl FnMut(&Capture),
) -> Capture {
    let named = points.iter().map(|at| (at.to_string(), *at));
    let named: Vec<(String, Terminal)> = named.collect();
    let mut recording = Recording::new(built, &named).unwrap();
    let end = built.bench.now() + span;
    while built.bench.now() < end {
        let next = (built.bench.now() + slice).min(end);
        built.run_until(next).unwrap();
        recording.collect(built);
        each(recording.capture());
    }
    recording.stop(built)
}
