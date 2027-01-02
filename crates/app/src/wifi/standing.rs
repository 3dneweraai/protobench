//! How a program is doing with the network around it.

use protobench_project::air::{Air, Event, Ip};

/// Where the board is, on its way into the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Standing {
    /// The network is off.
    Off,
    /// It is in it, at this address.
    In(Ip),
    /// It is in it, and has no address yet.
    Joining,
    /// It looks for this network, and is not in it.
    Looking,
    /// It looks for a network of another name.
    Elsewhere(String),
    /// It has another password than the network.
    WrongPassword,
    /// It asked to join as a network with a password is joined, and this one
    /// is open, or in some way that it does not have.
    Refused,
    /// It was not heard yet.
    Quiet,
}

impl Standing {
    pub(super) fn of(air: &Air) -> Self {
        let point = air.point();
        if !point.is_on() {
            return Self::Off;
        }
        if let Some(station) = point.joined().next() {
            let address = air.network().lease(station);
            return address.map_or(Self::Joining, Self::In);
        }
        let sought = point.sought().back();
        let visit = point.visits().back();
        // What came last is how it is.
        let is_later = |at| sought.is_none_or(|one| one.at <= at);
        let refused = visit.filter(|visit| {
            is_later(visit.at) || sought.is_some_and(|one| one.name == point.settings().name)
        });
        match refused.map(|visit| visit.event) {
            Some(Event::WrongPassword | Event::GivenUp) => return Self::WrongPassword,
            Some(Event::Refused) => return Self::Refused,
            Some(Event::Associated) => return Self::Joining,
            _ => {}
        }
        match sought {
            Some(one) if one.name == point.settings().name => Self::Looking,
            Some(one) => Self::Elsewhere(one.name.clone()),
            None => Self::Quiet,
        }
    }

    /// Whether it gets nowhere until the network is set as the program has it.
    pub(super) const fn is_stuck(&self) -> bool {
        matches!(
            self,
            Self::Elsewhere(_) | Self::WrongPassword | Self::Refused
        )
    }
}
