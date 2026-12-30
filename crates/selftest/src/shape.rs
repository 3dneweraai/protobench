//! What is the same circuit, however it lies on the table.

use protobench_project::{Netlist, Project, Terminal};

/// The pins of the board on a point, and the legs.
type Point = (Vec<Terminal>, Vec<(usize, usize)>);

/// What is joined to what in a project, without what joins nothing: a leg in
/// a row of its own, and the rest of a part of two legs with it. A wire that
/// is not there and a leg one row over are the same, to a pin.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Shape(Vec<Point>);

impl Shape {
    pub(crate) fn of(project: &Project) -> Self {
        let netlist = Netlist::new(project);
        let points = netlist.nets().iter();
        let mut points: Vec<Point> = points
            .map(|net| (net.pins.clone(), net.legs.clone()))
            .collect();
        let is_alone = |(pins, legs): &Point| pins.len() + legs.len() < 2;
        let has_two = |part: usize| project.parts.get(part).is_some_and(|p| p.legs.len() == 2);
        loop {
            let ends = points.iter().filter(|point| is_alone(point));
            let ends = ends.flat_map(|(_, legs)| legs.iter().map(|leg| leg.0));
            let ends: Vec<usize> = ends.filter(|part| has_two(*part)).collect();
            points.retain(|point| !is_alone(point));
            if ends.is_empty() {
                break;
            }
            for (_, legs) in &mut points {
                legs.retain(|leg| !ends.contains(&leg.0));
            }
        }
        for (pins, legs) in &mut points {
            pins.sort_unstable();
            legs.sort_unstable();
        }
        points.sort_unstable();
        Self(points)
    }
}
