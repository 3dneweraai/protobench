//! From looking for a network to a message on the broker.

use protobench_air::{
    AccessPoint, Air, Crossing, Event, Message, Network, NetworkSettings, Page, PointSettings,
};
use protobench_contracts::Span;

use crate::{
    host::{CARD, Host, Link, hello, mqtt, text},
    station::Station,
};

pub(crate) const NAME: &str = "the network";
pub(crate) const PASSWORD: &str = "a good password";

pub(crate) fn air(password: Option<&str>, crossing: Crossing) -> Air {
    let point = AccessPoint::new(PointSettings {
        name: NAME.into(),
        password: password.map(Into::into),
        crossing,
        seed: 7,
        ..PointSettings::default()
    })
    .unwrap();
    let mut network = Network::new(NetworkSettings {
        seed: 7,
        ..NetworkSettings::default()
    });
    let page = "warm ".repeat(1000);
    network.web_mut().set("/long", Page::text(&page));
    Air::new(point, network)
}

/// A station that joins, gets an address, finds the services by name, gets a
/// page and publishes a message.
pub(crate) fn a_whole_visit(password: Option<&str>, crossing: Crossing) -> Host<Station> {
    let mut station = Station::new(air(password, crossing));
    station.join(NAME, password).unwrap();
    let mut host = Host::new(station);
    assert_eq!(host.lease(), [192, 168, 1, 100]);
    let web = host.resolve("web.test").expect("it is there");
    assert_eq!(host.resolve("nobody.test"), None);

    let asked = "GET /long?how=hot HTTP/1.1\r\nHost: web.test\r\n\r\n";
    let page = host.get(web, asked);
    assert!(page.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(page.ends_with(&"warm ".repeat(1000)));

    let broker = host.resolve("mqtt.test").expect("it is there");
    let socket = host.connect(broker, 1883);
    host.say(socket, &hello("thermometer", 60, true));
    assert_eq!(host.read(socket, 4), [0x20, 2, 0, 0]);
    host.say(socket, &mqtt(0x30, &[&text("room/warmth"), b"21.5"]));
    host.say(socket, &mqtt(0xe0, &[]));
    host.listen(Span::from_ms(20));
    assert!(host.sockets[socket].ended, "the broker hangs up first");
    host.hang_up(socket);
    host.listen(Span::from_ms(5));
    host
}

#[test]
fn a_station_joins_and_the_other_side_saw_what_it_did() {
    let ways = [
        (None, Crossing::Clear),
        (Some(PASSWORD), Crossing::Clear),
        (Some(PASSWORD), Crossing::Encrypted),
    ];
    for (password, crossing) in ways {
        let mut host = a_whole_visit(password, crossing);
        let visits = host.link.air.point().visits();
        let events: Vec<Event> = visits.iter().map(|visit| visit.event).collect();
        let expected: &[Event] = match password {
            None => &[Event::Joined],
            Some(_) => &[Event::Associated, Event::Joined],
        };
        assert_eq!(events, expected);
        assert_eq!(host.link.air.point().joined().collect::<Vec<_>>(), [CARD]);

        let network = host.link.network();
        let asked: Vec<_> = network
            .questions()
            .iter()
            .map(|one| &one.name[..])
            .collect();
        assert_eq!(asked, ["web.test", "nobody.test", "mqtt.test"]);
        let request = network.web().requests().back().unwrap();
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/long?how=hot");
        assert_eq!(request.header("host"), Some("web.test"));
        assert_eq!((request.from, request.status), ([192, 168, 1, 100], 200));
        let message = network.broker().messages().back().unwrap();
        let expected = Message {
            at: message.at,
            from: "thermometer".into(),
            topic: "room/warmth".into(),
            content: b"21.5".to_vec(),
            quality: 0,
            kept: false,
        };
        assert_eq!(*message, expected);
        assert_eq!(network.broker().clients().count(), 0);
        assert_eq!(network.connections(), 0);
    }
}
