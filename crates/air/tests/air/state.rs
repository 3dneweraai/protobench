//! What is kept of a run in the middle of it is enough to go on from there.

use protobench_air::{Air, Crossing, Leaving};
use protobench_contracts::{Span, State, Time};

use crate::whole::{PASSWORD, a_whole_visit, air};

fn kept(air: &Air) -> Vec<u8> {
    let mut bytes = Vec::new();
    air.save(&mut bytes);
    bytes
}

/// Says again what was said, and gives what came of it.
fn again(air: &mut Air, said: &[Leaving], end: Time) -> Vec<Leaving> {
    let mut out = Vec::new();
    for one in said {
        out.extend(air.run(one.at));
        air.hear(one.at, &one.frame);
    }
    out.extend(air.run(end));
    out
}

#[test]
fn a_run_goes_on_from_any_point_as_it_went() {
    for (password, crossing) in [
        (None, Crossing::Clear),
        (Some(PASSWORD), Crossing::Clear),
        (Some(PASSWORD), Crossing::Encrypted),
    ] {
        let visit = a_whole_visit(password, crossing).link;
        let end = visit.now + Span::from_ms(300);
        let mut fresh = air(password, crossing);
        let start = kept(&fresh);
        let whole = again(&mut fresh, &visit.said, end);
        let last = kept(&fresh);
        assert_eq!(whole[..visit.came.len()], visit.came, "the same run");
        // The handshake, the lease, the page and the message: before each
        // frame of the station.
        for cut in 0..visit.said.len() {
            let (before, after) = visit.said.split_at(cut);
            fresh.restore(&mut &start[..]).unwrap();
            let at = after[0].at;
            let first = again(&mut fresh, before, at);
            let middle = kept(&fresh);
            let went = again(&mut fresh, after, end);
            assert_eq!(kept(&fresh), last, "at {cut}");
            let mut from = &middle[..];
            fresh.restore(&mut from).unwrap();
            assert_eq!(from, []);
            assert_eq!(again(&mut fresh, after, end), went, "at {cut}");
            assert_eq!(kept(&fresh), last, "at {cut}");
            assert_eq!([first, went].concat(), whole, "at {cut}");
        }
    }
}

#[test]
fn a_state_cut_short_is_refused() {
    let visit = a_whole_visit(None, Crossing::Clear).link;
    let bytes = kept(&visit.air);
    let mut fresh = air(None, Crossing::Clear);
    for end in (0..bytes.len()).step_by(97) {
        assert!(fresh.restore(&mut &bytes[..end]).is_err(), "{end} bytes");
    }
    fresh.restore(&mut &bytes[..]).unwrap();
    assert_eq!(kept(&fresh), bytes);
}
