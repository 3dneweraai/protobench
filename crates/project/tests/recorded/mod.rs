//! Points of a project recorded while it runs, for the tests of the
//! instruments.

use protobench_contracts::Span;
use protobench_instruments::Capture;
use protobench_project::{Built, Terminal};

/// Records some points for a time, a slice of it at once, and has `each` look
/// after every slice.
pub(crate) fn record_by(
    built: &mut Built,
    points: &[Terminal],
    span: Span,
    slice: Span,
    mut each: impl FnMut(&Capture),
) -> Capture {
    let names = points.iter().map(Terminal::to_string).collect();
    let probes: Vec<_> = points.iter().map(|at| built.watch(*at).unwrap()).collect();
    let mut capture = Capture::new(names, built.bench.now());
    let end = built.bench.now() + span;
    while built.bench.now() < end {
        let next = (built.bench.now() + slice).min(end);
        built.run_until(next).unwrap();
        let seen: Vec<_> = probes.iter().map(|p| built.bench.seen(*p)).collect();
        capture.take(&seen, next);
        each(&capture);
    }
    capture
}
