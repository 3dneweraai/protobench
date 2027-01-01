//! The ways of joining, and of not joining.

use protobench_air::{
    AccessPoint, Air, Crossing, EVERYBODY, Event, Network, NetworkSettings, PointSettings, ccmp,
};
use protobench_contracts::{Span, Time};

use crate::{
    host::{CARD, Host, Link},
    station::{Away, BEACON, DATA, PROTECTION, Station},
    whole::{NAME, PASSWORD, air},
};

fn events(station: &Station) -> Vec<Event> {
    let visits = station.air.point().visits().iter();
    visits.map(|visit| visit.event).collect()
}

#[test]
fn another_password_never_gets_in() {
    let mut station = Station::new(air(Some(PASSWORD), Crossing::Clear));
    let away = station.join(NAME, Some("not the password"));
    assert_eq!(away, Err(Away::SentAway(15)), "the handshake took too long");
    let mut expected = vec![Event::Associated];
    expected.extend([Event::WrongPassword; 4]);
    expected.push(Event::GivenUp);
    assert_eq!(events(&station), expected);
    let started = station.air.point().visits()[0].at;
    let took = station.air.point().visits()[5].at - started;
    assert_eq!(took, Span::from_ms(4030));
    // It is free to come back with the right one.
    assert_eq!(station.join(NAME, Some(PASSWORD)), Ok(()));
}

#[test]
fn who_asks_in_the_wrong_way_is_told_so() {
    let mut station = Station::new(air(Some(PASSWORD), Crossing::Clear));
    assert!(station.look_for("another").is_none());
    assert!(station.look_for("another").is_none());
    assert!(station.look_for("").is_some(), "whoever is there");
    assert!(station.look_for(NAME).is_some());
    let sought = station.air.point().sought();
    let names: Vec<&str> = sought.iter().map(|one| &one.name[..]).collect();
    assert_eq!(names, ["another", NAME], "each once");
    let out = station.associate(NAME, &PROTECTION);
    assert_eq!(out, Err(Away::SentAway(9)), "it did not say who it is");
    assert_eq!(station.authenticate(3), 13, "WPA3 is not here");
    assert_eq!(station.authenticate(0), 0);
    let mut with = |place: usize, value| {
        let mut old = PROTECTION;
        old[place] = value;
        station.associate(NAME, &old)
    };
    assert_eq!(with(7, 2), Err(Away::Refused(41)), "TKIP for the group");
    assert_eq!(with(13, 2), Err(Away::Refused(42)), "TKIP");
    assert_eq!(with(19, 1), Err(Away::Refused(43)), "no password");
    assert_eq!(station.associate(NAME, &[]), Err(Away::Refused(1)));
    assert_eq!(station.associate("another", &[]), Err(Away::Refused(1)));
    assert_eq!(station.associate(NAME, &PROTECTION), Ok(()));
}

#[test]
fn who_is_not_in_the_network_is_sent_away() {
    let mut station = Station::new(air(None, Crossing::Clear));
    let ethernet = [&EVERYBODY[..], &CARD, &[8, 6], &[0; 28]].concat();
    station.send(ethernet.clone());
    let answer = station.wait(0xc0, Span::from_ms(5)).unwrap();
    assert_eq!(answer[24..], [7, 0]);
    station.join(NAME, None).unwrap();
    // It is sent away by hand, and again as it goes on talking.
    let now = station.now;
    station.air.point_mut().send_away(now, CARD, 5);
    let answer = station.wait(0xc0, Span::from_ms(5)).unwrap();
    assert_eq!(answer[24..], [5, 0]);
    station.send(ethernet);
    assert!(station.wait(0xc0, Span::from_ms(5)).is_some());
    station.join(NAME, None).unwrap();
    let goodbye = station.header(0xa0, 0, station.point);
    station.say([goodbye, vec![8, 0]].concat());
    assert_eq!(station.air.point().joined().count(), 0);
}

#[test]
fn a_network_that_goes_off_forgets_who_was_there() {
    let mut station = Station::new(air(None, Crossing::Clear));
    station.join(NAME, None).unwrap();
    let now = station.now;
    station.air.point_mut().switch(now, false);
    assert!(station.wait(BEACON, Span::from_ms(1000)).is_none());
    let now = station.now;
    station.air.point_mut().switch(now, true);
    assert!(station.wait(BEACON, Span::from_ms(110)).is_some());
    assert_eq!(station.air.point().joined().count(), 0);
}

#[test]
fn data_that_is_not_of_the_station_is_dropped() {
    let mut station = Station::new(air(Some(PASSWORD), Crossing::Encrypted));
    station.join(NAME, Some(PASSWORD)).unwrap();
    let mut host = Host::new(station);
    host.lease();
    let router = [192, 168, 1, 1];
    assert!(host.card_of(router).is_some());
    let asked = host
        .link
        .said
        .iter()
        .rfind(|one| one.frame[0] & 0xf == DATA && one.frame[1] & 0x40 != 0)
        .unwrap()
        .frame
        .clone();
    let quiet = |host: &mut Host<Station>, frame: Vec<u8>| {
        host.link.say(frame);
        host.wait(Span::from_ms(5), |_| Some(())).is_none()
    };
    assert!(quiet(&mut host, asked.clone()), "a packet that was heard");
    let mut clear = asked.clone();
    clear[1] &= !0x40;
    assert!(quiet(&mut host, clear), "one in the clear");
    let other = ccmp::make_room(
        &{
            let mut frame = asked[..24].to_vec();
            frame[0] = DATA;
            frame[1] = 1;
            frame.extend_from_slice(&[0xaa; 40]);
            frame
        },
        1000,
        0,
    );
    assert!(quiet(&mut host, other.unwrap()), "one of another key");
}

/// An access point that keeps what is for a station that sleeps.
fn patient() -> Air {
    let point = AccessPoint::new(PointSettings {
        name: NAME.into(),
        keeps_for_sleepers: true,
        ..PointSettings::default()
    });
    Air::new(point.unwrap(), Network::new(NetworkSettings::default()))
}

#[test]
fn what_is_for_a_station_that_sleeps_waits_for_it() {
    let mut station = Station::new(patient());
    station.join(NAME, None).unwrap();
    let mut host = Host::new(station);
    host.lease();
    let mut station = host.link;
    station.sleep(true);
    let to_it = |n: u8| [&CARD[..], &[2; 6], &[8, 0, n]].concat();
    let now = station.now;
    for n in 1..=3 {
        station.air.point_mut().take(now, &to_it(n));
    }
    let to_all = [&EVERYBODY[..], &[2; 6], &[8, 0, 9]].concat();
    station.air.point_mut().take(now, &to_all);

    let beacon = station.wait(BEACON, Span::from_ms(110)).unwrap();
    let who = beacon.windows(2).position(|part| part == [5, 4]).unwrap();
    assert_eq!(
        beacon[who..who + 6],
        [5, 4, 0, 1, 1, 2],
        "all, and the first"
    );
    // What is for all comes after the beacon, and what is for it as it asks.
    let next = station.hear(station.now + Span::from_ms(5)).unwrap();
    assert_eq!((next[4], next[32]), (0xff, 9));
    assert!(station.hear(station.now + Span::from_ms(5)).is_none());
    let poll = |station: &mut Station| {
        let mut poll = vec![0xa4, 0x10, 1, 0xc0];
        poll.extend_from_slice(&station.point);
        poll.extend_from_slice(&CARD);
        station.say(poll);
        station.hear(station.now + Span::from_ms(5)).unwrap()
    };
    let first = poll(&mut station);
    assert_eq!((first[1], first[32]), (0x22, 1), "and there is more");
    station.sleep(false);
    for n in 2..=3 {
        let next = station.hear(station.now + Span::from_ms(5)).unwrap();
        assert_eq!((next[1], next[32]), (0x02, n));
    }
    assert_eq!(poll(&mut station)[0], 0x48, "there is nothing");
    let beacon = station.wait(BEACON, Span::from_ms(110)).unwrap();
    assert!(beacon.windows(6).any(|part| part == [5, 4, 0, 1, 0, 0]));
}

#[test]
fn frames_leave_one_after_the_other() {
    let mut station = Station::new(air(Some(PASSWORD), Crossing::Clear));
    station.join(NAME, Some(PASSWORD)).unwrap();
    let now = station.now;
    let ethernet = [&CARD[..], &[2; 6], &[8, 0], &[7; 1000]].concat();
    for _ in 0..5 {
        station.air.point_mut().take(now, &ethernet);
    }
    let mut last = Time::ZERO;
    let mut packets = Vec::new();
    for one in station.air.run(now + Span::from_ms(3)) {
        assert!(one.at - last >= AccessPoint::SPACING);
        last = one.at;
        packets.push(ccmp::take_room(&one.frame).unwrap().0);
    }
    assert_eq!(packets, [1, 2, 3, 4, 5]);
}
