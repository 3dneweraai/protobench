//! The generators of the bench, which are clipped to the circuit: when it is
//! laid another way, each clip goes along with what it was on.

use protobench_project::{Netlist, Project, Terminal};

/// Puts every clip where what it was on is now. One that was on nothing is
/// left on nothing: there may be something there now.
pub(crate) fn follow(before: &Project, netlist: &Netlist, after: &mut Project) {
    let place = |at: Terminal, after: &Project| {
        if at.is_on_board() {
            return Some(at);
        }
        let net = netlist.nets().get(netlist.of_terminal(at)?)?;
        let leg = |project: &Project, (part, leg): (usize, usize)| {
            let part = project.parts.get(part)?;
            part.legs.get(leg).copied()
        };
        // The very leg it was on, or another of the same net.
        let own = net.legs.iter().find(|one| leg(before, **one) == Some(at));
        let to = own.or(net.legs.first()).and_then(|one| leg(after, *one));
        to.or(net.pins.first().copied())
    };
    let mut clips = after.generators.clone();
    for clip in clips.iter_mut().flat_map(|one| &mut one.to) {
        *clip = clip.and_then(|at| place(at, after));
    }
    after.generators = clips;
}

/// What each clip is on, told by what does not change when a circuit is laid
/// another way: a pin of the board, or the pins and the legs of a net.
pub(crate) fn held(project: &Project, netlist: &Netlist) -> Vec<Option<Held>> {
    let held = |at: Terminal| {
        if at.is_on_board() {
            return Some((vec![at.strip()], Vec::new()));
        }
        let net = netlist.nets().get(netlist.of_terminal(at)?)?;
        let (mut pins, mut legs) = (net.pins.clone(), net.legs.clone());
        pins.sort_unstable();
        legs.sort_unstable();
        Some((pins, legs))
    };
    let clips = project.generators.iter().flat_map(|one| &one.to);
    clips.map(|clip| clip.and_then(held)).collect()
}

/// The pins and the legs of a net.
type Held = (Vec<Terminal>, Vec<(usize, usize)>);
