//! What is on the other side of the antenna: a Wi-Fi access point and the
//! network behind it, all inside the simulation and the same every run.
//!
//! [`AccessPoint`] has 802.11 on one side and Ethernet on the other;
//! [`Network`] has Ethernet on one side and services on the other: addresses,
//! names, the time, a web server and an MQTT broker. Each works alone.
//! [`Air`] is one with the other behind it, for whoever only has a radio.
//!
//! The three work the same way. What comes goes in with the instant it comes
//! at. `next` says when there is something to do, and `run` does what is due
//! until an instant and gives the frames that left, each with the instant it
//! did. Instants never go back: one before the last counts as the last.
//!
//! Nothing here opens a socket, reads a clock, starts a thread or makes up a
//! number that does not come from the seed it was given. A connection to
//! somewhere outside is handed to the caller, who does with it what it wants
//! and says when each byte comes back.
//!
//! # What is left out
//!
//! 802.11n and later, the priorities of 802.11e on the way to a station,
//! WPA3, the protection of management frames, a new key for the group from
//! time to time, and sending away a station that says nothing for long. IPv6,
//! packets in pieces and multicast.
//!
//! ```
//! use protobench_air::{AccessPoint, Air, Network, NetworkSettings, Page, PointSettings};
//! use protobench_contracts::{Span, Time};
//!
//! let point = AccessPoint::new(PointSettings {
//!     name: "home".into(),
//!     password: Some("a password".into()),
//!     ..PointSettings::default()
//! })?;
//! let mut network = Network::new(NetworkSettings::default());
//! network.web_mut().set("/temperature", Page::json("{\"celsius\": 21}"));
//!
//! let mut air = Air::new(point, network);
//! let beacons = air.run(Time::ZERO + Span::from_ms(1000));
//! assert_eq!(beacons.len(), 9);
//! # Ok::<(), protobench_air::BadPoint>(())
//! ```

pub mod ccmp;
pub mod crypto;

mod asked;
mod broker;
mod browser;
mod frame;
mod handshake;
mod ip;
mod network;
mod point;
mod record;
mod tcp;
mod web;

use protobench_contracts::{Time, state};

pub use asked::Question;
pub use broker::{Broker, Message};
pub use browser::{Asking, Opened, Went};
pub use frame::{EVERYBODY, Leaving, Mac};
pub use ip::Ip;
pub use network::{Datagram, Network, NetworkSettings, Outside, OutsideEvent};
pub use point::{AccessPoint, BadPoint, Crossing, Event, PointOut, PointSettings, Sought, Visit};
pub use record::RECORDS;
pub use web::{ECHO, Page, Request, Web};

/// An access point with a network behind it.
#[derive(Debug)]
pub struct Air {
    point: AccessPoint,
    network: Network,
    /// What left the access point and was not taken yet.
    left: Vec<Leaving>,
}
state!(struct Air { point, network, left });

impl Air {
    /// Puts the network behind the access point.
    pub fn new(point: AccessPoint, network: Network) -> Self {
        Self {
            point,
            network,
            left: Vec::new(),
        }
    }

    /// The access point.
    pub fn point(&self) -> &AccessPoint {
        &self.point
    }

    /// The access point, to turn it off or send somebody away.
    pub fn point_mut(&mut self) -> &mut AccessPoint {
        &mut self.point
    }

    /// The network.
    pub fn network(&self) -> &Network {
        &self.network
    }

    /// The network, to change what its services say.
    pub fn network_mut(&mut self) -> &mut Network {
        &mut self.network
    }

    /// A station sent this 802.11 frame at that instant.
    pub fn hear(&mut self, at: Time, frame: &[u8]) {
        self.settle(at);
        self.point.hear(at, frame);
    }

    /// The next instant there is something to do, or a frame leaves.
    pub fn next(&self) -> Option<Time> {
        let left = self.left.first().map(|one| one.at);
        let all = [left, self.point.next(), self.network.next()];
        all.into_iter().flatten().min()
    }

    /// Does what is due until `now`, and gives the 802.11 frames that left
    /// until then.
    pub fn run(&mut self, now: Time) -> Vec<Leaving> {
        self.settle(now);
        std::mem::take(&mut self.left)
    }

    /// Passes what is due from one to the other, in the order it happens.
    fn settle(&mut self, to: Time) {
        let next = |air: &Self| {
            let both = [air.point.next(), air.network.next()];
            both.into_iter().flatten().min()
        };
        while let Some(now) = next(self).filter(|now| *now <= to) {
            let out = self.point.run(now);
            self.left.extend(out.air);
            for one in out.wire {
                self.network.take(one.at, &one.frame);
            }
            for one in self.network.run(now) {
                self.point.take(one.at, &one.frame);
            }
        }
    }
}
