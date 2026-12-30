//! What has to be joined, as a list of things to do: for each net, the pins of
//! the board it can take, those it has to reach, and the legs.

use protobench_project::{NetKind, Netlist, Project, Terminal};
use protobench_view::Scene;

use crate::place::{Point, flat, point};

/// Somewhere a wire can end, and where that is.
pub(crate) type Port = (Terminal, Point);

/// One net that has something to join.
#[derive(Debug, Clone)]
pub(crate) struct Joint {
    /// Which net of the project it is.
    pub(crate) net: usize,
    pub(crate) kind: NetKind,
    /// Groups of pins that are joined inside the board, and which of each are
    /// free. Power is the first, and only the grounds are more than one.
    pub(crate) pins: Vec<Vec<Port>>,
    /// The legs to give a place, or that have one in a hole.
    pub(crate) legs: Vec<(usize, usize)>,
    /// The ends of legs that lie on the desk and stay there. Any number of
    /// wires goes on each.
    pub(crate) loose: Vec<Port>,
}

impl Joint {
    pub(crate) fn is_power(&self) -> bool {
        matches!(self.kind, NetKind::Ground | NetKind::Supply)
    }
}

/// What does not let the nets be joined at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stuck {
    /// The part is plugged in the only pin its net has, and there is more to
    /// join.
    Part(usize),
    /// Nothing but pins, more than there are wires for.
    Pins(Vec<Terminal>),
}

/// The three grounds of the board are one pin, and all others are one each.
fn ports(pin: Terminal) -> Vec<Terminal> {
    match pin {
        Terminal::Ground => vec![
            Terminal::Ground,
            Terminal::GroundAlso(2),
            Terminal::GroundAlso(3),
        ],
        pin => vec![pin],
    }
}

/// Every net with something to join. `stays` is whether each part keeps its
/// legs where they are.
pub(crate) fn joints(
    project: &Project,
    netlist: &Netlist,
    scene: &Scene,
    stays: &[bool],
) -> Result<Vec<Joint>, Stuck> {
    let mut joints = Vec::new();
    for (n, net) in netlist.nets().iter().enumerate() {
        let mut joint = Joint {
            net: n,
            kind: net.kind,
            pins: Vec::new(),
            legs: Vec::new(),
            loose: Vec::new(),
        };
        // The legs that are in pins already, and stay there.
        let mut plugged: Vec<(usize, Terminal)> = Vec::new();
        for &(part, leg) in &net.legs {
            let end = project.parts.get(part).and_then(|part| part.legs.get(leg));
            let stays = stays.get(part).copied().unwrap_or_default();
            match end {
                Some(end @ Terminal::Loose(_)) if stays => {
                    // Two legs of the same name are one point already.
                    if joint.loose.iter().all(|(other, _)| other != end) {
                        joint.loose.push((*end, flat(scene.place(*end))));
                    }
                }
                Some(end) if stays && end.is_on_board() => plugged.push((part, *end)),
                _ => joint.legs.push((part, leg)),
            }
        }
        for pin in &net.pins {
            let free = ports(*pin).into_iter();
            let free = free.filter(|port| !plugged.iter().any(|(_, end)| end == port));
            joint
                .pins
                .push(free.map(|port| (port, point(port))).collect());
        }
        // The pins power comes from go first.
        let is_main = |pins: &Vec<Port>| {
            let power = [Terminal::Ground, Terminal::Five];
            pins.iter().any(|(pin, _)| power.contains(&pin.strip()))
        };
        joint.pins.sort_by_key(|pins| !is_main(pins));

        let (pins, ends) = (joint.pins.len(), joint.legs.len() + joint.loose.len());
        if pins + ends < 2 {
            continue;
        }
        // Nothing more goes in a pin that has a leg in it.
        if joint.pins.iter().any(Vec::is_empty)
            && let Some((part, _)) = plugged.first()
        {
            return Err(Stuck::Part(*part));
        }
        if ends == 0
            && joint
                .pins
                .first()
                .is_some_and(|first| first.len() + 1 < pins)
        {
            return Err(Stuck::Pins(net.pins.clone()));
        }
        joints.push(joint);
    }
    Ok(joints)
}

/// Whether a part stays because it is in the pins of the board and nowhere
/// else: no wire is fewer than that.
pub(crate) fn is_plugged(project: &Project, part: usize) -> bool {
    let legs = project.parts.get(part).map(|part| &part.legs);
    legs.is_some_and(|legs| !legs.is_empty() && legs.iter().all(|leg| leg.is_on_board()))
}
