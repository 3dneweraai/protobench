//! The network and its services, on a wire.

use protobench_air::{
    Asking, Datagram, Message, Network, NetworkSettings, OutsideEvent, Page, Went,
};
use protobench_contracts::{Span, Time};

use crate::host::{ACK, CARD, FIN, Host, Link, RST, SYN, Socket, Wire, hello, mqtt, text};

const SERVER: [u8; 4] = [192, 168, 1, 2];

fn host() -> Host<Wire> {
    let settings = NetworkSettings::default();
    let mut host = Host::new(Wire::new(Network::new(settings)));
    host.lease();
    host
}

fn message(at: Time, topic: &str, content: &str) -> Message {
    Message {
        at,
        topic: topic.into(),
        content: content.into(),
        ..Message::default()
    }
}

#[test]
fn an_address_is_lent_and_stays_the_same() {
    let mut host = host();
    assert_eq!(host.lease(), [192, 168, 1, 100]);
    assert_eq!(host.link.network().lease(CARD), Some([192, 168, 1, 100]));
    assert!(host.refused_lease([192, 168, 1, 7]));
    assert_eq!(host.card_of(SERVER), Some([0x02, 0x50, 0x42, 0, 0, 3]));
    assert_eq!(host.card_of([192, 168, 1, 50]), None);
}

#[test]
fn an_echo_comes_back() {
    let mut host = host();
    let asked = host.packet(SERVER, 1, b"\x08\0\0\0\0\x01\0\x02who is there?");
    let started = host.link.now();
    host.link.send(asked);
    let answer = host
        .wait(Span::from_ms(5), |frame| Some(frame.to_vec()))
        .unwrap();
    assert_eq!(answer[34..36], [0, 0]);
    assert_eq!(answer[38..], *b"\0\x01\0\x02who is there?");
    let took = host.link.now() - started;
    assert_eq!(took, Span::from_us(10 + 200));
}

#[test]
fn the_time_of_day_is_the_one_it_was_given() {
    let mut host = host();
    let mut asked = [0; 48];
    asked[0] = 0x23;
    let to = host.resolve("pool.ntp.org").unwrap();
    host.datagram(123, (to, 123), &asked);
    let answer = host.hear_datagram(123).unwrap();
    let seconds = u32::from_be_bytes(*answer[40..].first_chunk().unwrap());
    assert_eq!(u64::from(seconds), 1_767_225_600 + 2_208_988_800);
}

#[test]
fn a_name_and_a_datagram_go_where_the_caller_says() {
    let mut host = host();
    assert_eq!(host.resolve("api.example.com"), None);
    let network = host.link.network();
    network.set_name("api.example.com", Some([9, 9, 9, 9]));
    assert_eq!(host.resolve("api.example.com"), Some([9, 9, 9, 9]));
    assert_eq!(host.link.network().questions().len(), 2);

    host.datagram(5000, (SERVER, 6000), b"to nobody");
    let network = host.link.network();
    let came = network.datagrams().back().unwrap().clone();
    assert_eq!(
        (came.to, &came.content[..]),
        ((SERVER, 6000), &b"to nobody"[..])
    );
    network.send_datagram(&Datagram {
        at: came.at + Span::from_ms(3),
        from: came.to,
        to: came.from,
        content: b"and back".to_vec(),
    });
    assert_eq!(host.hear_datagram(5000).unwrap(), b"and back");
    assert_eq!(host.link.now(), came.at + Span::from_ms(3));
}

#[test]
fn every_other_name_leads_where_the_caller_says() {
    let mut host = host();
    host.link.network().set_other_names(Some(SERVER));
    host.link.network().set_name("here.test", Some([1; 4]));
    assert_eq!(host.resolve("broker.example.com"), Some(SERVER));
    assert_eq!(host.resolve("here.test"), Some([1; 4]));
    host.link.network().set_other_names(None);
    assert_eq!(host.resolve("broker.example.com"), None);
}

/// The program serves what the browser asks for, and says it is somewhere else
/// the first time.
#[test]
fn a_page_of_the_program_is_opened() {
    let mut host = host();
    let now = host.link.now();
    assert_eq!(host.link.network().open(now, Asking::page("/on")), Some(1));
    for (path, answer) in [
        (
            "/on",
            "HTTP/1.1 303 See Other\r\nLocation: /\r\nContent-Length: 0\r\n\r\n",
        ),
        ("/", "HTTP/1.1 200 OK\r\n\r\nit is on"),
    ] {
        let socket = host.taken(80);
        let heard = host.hear_segment(Span::from_ms(100)).unwrap();
        host.accept(&heard);
        let asked = String::from_utf8(heard.data).unwrap();
        assert!(
            asked.starts_with(&format!("GET {path} HTTP/1.1\r\n")),
            "{asked}"
        );
        host.say(socket, answer.as_bytes());
        host.hang_up(socket);
        // No further: where the page sends it, it goes at once.
        while !host.sockets[socket].ended {
            let heard = host.hear_segment(Span::from_ms(100)).unwrap();
            host.accept(&heard);
        }
    }
    host.listen(Span::from_ms(100));
    let opened = host.link.network().opened();
    assert_eq!((opened.len(), opened[0].status), (2, 303));
    assert_eq!((opened[1].went, opened[1].after), (Went::Answered, Some(1)));
    assert_eq!(opened[1].content, b"it is on");
}

#[test]
fn a_program_that_serves_nothing_is_told_as_that() {
    let mut empty = Network::new(NetworkSettings::default());
    assert_eq!(empty.open(Time::ZERO, Asking::page("/")), None);

    let mut host = host();
    let now = host.link.now();
    host.link.network().open(now, Asking::page("/"));
    let heard = host.hear_segment(Span::from_ms(100)).unwrap();
    // As the program of a chip answers for a port nobody listens on.
    host.sockets.push(Socket {
        port: 80,
        to: heard.from,
        next: 0,
        heard: heard.number.wrapping_add(1),
        window: 0,
        got: Vec::new(),
        ended: false,
        broken: false,
    });
    host.segment(0, RST | ACK, &[]);
    assert_eq!(host.link.network().opened()[0].went, Went::Refused);

    let now = host.link.now();
    host.link.network().open(now, Asking::page("/"));
    assert_eq!(host.link.network().opened()[1].went, Went::Waiting);
    while host.hear_segment(Span::from_ms(10_000)).is_some() {}
    assert_eq!(host.link.network().opened()[1].went, Went::Silent);
    assert_eq!(host.link.network().connections(), 0);
}

#[test]
fn a_door_with_nobody_behind_is_closed() {
    let mut host = host();
    for (to, port) in [(SERVER, 81), ([192, 168, 1, 1], 80), ([1, 1, 1, 1], 443)] {
        let (socket, heard) = host.call(to, port);
        assert_eq!(heard.unwrap().flags, RST | ACK, "{to:?}:{port}");
        assert_eq!(host.link.network().connections(), 0);
        // What comes without a connection behind it is refused too.
        host.segment(socket, ACK, b"hello?");
        assert_eq!(host.hear_segment(Span::from_ms(5)).unwrap().flags, RST);
    }
    assert_eq!(host.link.network().take_outside(), []);
}

/// A server with a page of so many different bytes.
fn with_page(length: usize) -> (Host<Wire>, String) {
    let mut host = host();
    let page: String = (0..length)
        .map(|n| char::from(b'a' + u8::try_from(n % 23).unwrap()))
        .collect();
    host.link
        .network()
        .web_mut()
        .set("/page", Page::text(&page));
    (host, page)
}

const ASKED: &[u8] = b"GET /page HTTP/1.1\r\nConnection: close\r\n\r\n";

#[test]
fn nothing_goes_past_the_room_there_is() {
    let (mut host, page) = with_page(20_000);
    let socket = host.connect(SERVER, 80);
    host.sockets[socket].window = 2500;
    host.say(socket, ASKED);
    let mut got = Vec::new();
    while !host.sockets[socket].ended {
        let heard = host.hear_segment(Span::from_ms(100)).unwrap();
        let one = &host.sockets[socket];
        let end = heard.number.wrapping_sub(one.heard) as usize + heard.data.len();
        assert!(heard.data.len() <= 1000 && end <= 2500, "{end}");
        host.accept(&heard);
        got.append(&mut host.sockets[socket].got);
    }
    assert!(String::from_utf8(got).unwrap().ends_with(&page));
}

#[test]
fn what_the_program_lost_is_sent_again() {
    let (mut host, page) = with_page(20_000);
    let socket = host.connect(SERVER, 80);
    host.say(socket, ASKED);
    // The second segment of every five never comes, the first time.
    let mut lost = std::collections::BTreeSet::new();
    let mut count = 0;
    while !host.sockets[socket].ended {
        let heard = host.hear_segment(Span::from_ms(20_000)).unwrap();
        count += 1;
        if count % 5 == 2 && lost.insert(heard.number) {
            continue;
        }
        host.accept(&heard);
    }
    assert!(lost.len() > 3);
    let got = std::mem::take(&mut host.sockets[socket].got);
    assert!(String::from_utf8(got).unwrap().ends_with(&page));
}

#[test]
fn a_program_with_no_room_is_asked_until_it_has() {
    let (mut host, page) = with_page(3000);
    let socket = host.connect(SERVER, 80);
    host.sockets[socket].window = 0;
    host.say(socket, ASKED);
    let mut asked = 0;
    let until = host.link.now() + Span::from_ms(60_000);
    while let Some(heard) = host.hear_segment(until - host.link.now()) {
        assert!(heard.data.len() <= 1);
        if !heard.data.is_empty() {
            asked += 1;
            // It has no room for that byte either.
            host.segment(socket, ACK, &[]);
        }
    }
    assert!((8..12).contains(&asked), "{asked} times in a minute");
    host.sockets[socket].window = 5760;
    host.segment(socket, ACK, &[]);
    let head = "HTTP/1.1 200 OK\r\n";
    let got = host.read(socket, 3000 + head.len());
    host.listen(Span::from_ms(100));
    let rest = std::mem::take(&mut host.sockets[socket].got);
    let all = String::from_utf8([got, rest].concat()).unwrap();
    assert!(all.starts_with(head) && all.ends_with(&page));
}

#[test]
fn what_is_sent_twice_is_heard_once() {
    let mut host = host();
    let socket = host.connect(SERVER, 80);
    let asked = b"POST /echo HTTP/1.1\r\nContent-Length: 10\r\n\r\n0123456789";
    host.say(socket, &asked[..30]);
    let start = host.sockets[socket].next.wrapping_sub(30);
    // The whole of it once more, and then all but the first 30.
    host.sockets[socket].next = start;
    host.say(socket, &asked[..30]);
    host.sockets[socket].next = start;
    host.say(socket, asked);
    // One from ahead of its place waits until the rest is there.
    host.sockets[socket].next += 5;
    host.segment(socket, ACK, b"ahead");
    host.sockets[socket].next -= 5;
    let got = String::from_utf8(host.read(socket, 90)).unwrap();
    assert!(got.ends_with("\r\n\r\n0123456789"), "{got}");
    assert_eq!(host.link.network().web().requests().len(), 1);
}

#[test]
fn many_connections_at_once_do_not_mix() {
    let mut host = host();
    let sockets: Vec<usize> = (0..12).map(|_| host.connect(SERVER, 80)).collect();
    for socket in &sockets {
        let asked = format!("GET /echo?{socket} HTTP/1.1\r\n\r\n");
        host.say(*socket, asked.as_bytes());
    }
    assert_eq!(host.link.network().connections(), 12);
    host.listen(Span::from_ms(50));
    for socket in &sockets {
        let got = std::mem::take(&mut host.sockets[*socket].got);
        let got = String::from_utf8(got).unwrap();
        assert!(got.ends_with(&format!("\r\n\r\n{socket}")), "{got}");
    }
    // One goes without a word, and the others stay.
    host.segment(sockets[3], RST, &[]);
    assert_eq!(host.link.network().connections(), 11);
}

#[test]
fn a_program_that_starts_over_finds_the_door_open() {
    let mut host = host();
    let socket = host.connect(SERVER, 1883);
    host.say(socket, &hello("me", 0, true));
    host.listen(Span::from_ms(20));
    // The chip was reset: the same port, and it knows of no connection.
    host.sockets.clear();
    host.port -= 1;
    let socket = host.connect(SERVER, 1883);
    host.say(socket, &hello("me", 0, true));
    assert_eq!(host.read(socket, 4), [0x20, 2, 0, 0]);
    assert_eq!(host.link.network().connections(), 1);
}

#[test]
fn a_program_that_is_gone_is_given_up() {
    let mut host = host();
    let socket = host.connect(SERVER, 1883);
    host.say(socket, &hello("me", 0, true));
    let mut times = 0;
    while let Some(heard) = host.hear_segment(Span::from_ms(100_000)) {
        times += usize::from(!heard.data.is_empty());
        if heard.flags & RST != 0 {
            break;
        }
    }
    assert_eq!(times, 9, "once, and eight times more");
    assert_eq!(host.link.network().connections(), 0);
    assert_eq!(host.link.network().broker().clients().count(), 0);
}

#[test]
fn outside_is_whatever_the_caller_makes_of_it() {
    let mut host = host();
    let far = [93, 184, 216, 34];
    host.link.network().set_outside(true);
    let (socket, heard) = host.call(far, 7);
    assert_eq!(heard, None, "nobody said yet whether it is there");
    let asked = host.link.network().take_outside().remove(0);
    assert_eq!((asked.event, asked.to), (OutsideEvent::Asked, (far, 7)));
    let connection = asked.connection;
    let yes = host.link.now() + Span::from_ms(30);
    host.link.network().accept(connection, yes);
    let heard = host.hear_segment(Span::from_ms(100)).unwrap();
    assert_eq!((heard.flags, heard.from), (SYN | ACK, (far, 7)));
    assert_eq!(host.link.now(), yes + Span::from_us(100));
    host.sockets[socket].heard = heard.number.wrapping_add(1);
    host.segment(socket, ACK, &[]);

    host.say(socket, b"knock knock");
    host.hang_up(socket);
    let now = host.link.now();
    let network = host.link.network();
    let events: Vec<_> = network.take_outside();
    let events: Vec<_> = events
        .iter()
        .map(|one| (one.event, &one.bytes[..]))
        .collect();
    let sent = (OutsideEvent::Sent, &b"knock knock"[..]);
    assert_eq!(events, [sent, (OutsideEvent::Ended, &[][..])]);
    network.send_from_outside(connection, now + Span::from_ms(9), b"who is ");
    network.send_from_outside(connection, now + Span::from_ms(1), b"there?");
    network.end_from_outside(connection, now);
    assert_eq!(host.read(socket, 13), b"who is there?");
    host.listen(Span::from_ms(5));
    assert!(host.sockets[socket].ended);
    assert_eq!(host.link.network().connections(), 0);

    // Refused, and broken off in the middle.
    let (_, heard) = host.call(far, 8);
    assert_eq!(heard, None);
    let network = host.link.network();
    let asked = network.take_outside().remove(0);
    network.break_off(asked.connection, Time::ZERO);
    let heard = host.hear_segment(Span::from_ms(5)).unwrap();
    assert_eq!(heard.flags, RST | ACK);
    // And an address of this network is never outside.
    let (_, heard) = host.call([192, 168, 1, 1], 8);
    assert_eq!(heard.unwrap().flags, RST | ACK);
}

/// A client on a connection of its own.
fn client(host: &mut Host<Wire>, hello: &[u8]) -> usize {
    let socket = host.connect(SERVER, 1883);
    host.say(socket, hello);
    let answer = host.read(socket, 4);
    assert_eq!((answer[0], answer[3]), (0x20, 0));
    socket
}

fn heard(host: &mut Host<Wire>, socket: usize) -> Vec<u8> {
    host.listen(Span::from_ms(20));
    std::mem::take(&mut host.sockets[socket].got)
}

#[test]
fn a_message_goes_to_who_asked_for_it() {
    let mut host = host();
    let one = client(&mut host, &hello("one", 0, true));
    let two = client(&mut host, &hello("two", 0, true));
    let ear = host.link.network().broker_mut().listen("#");
    let wanted = mqtt(
        0x82,
        &[&[0, 9], &text("room/+/warmth"), &[1], &text("a#"), &[0]],
    );
    host.say(one, &wanted);
    assert_eq!(heard(&mut host, one), [0x90, 4, 0, 9, 1, 0x80]);

    // With quality 1: it is acknowledged, and asks to be on the way out.
    let topic = text("room/big/warmth");
    host.say(two, &mqtt(0x32, &[&topic, &[0, 5], b"20"]));
    assert_eq!(heard(&mut host, two), [0x40, 2, 0, 5]);
    let got = heard(&mut host, one);
    assert_eq!(got, mqtt(0x32, &[&topic, &[0, 1], b"20"]));
    host.say(one, &mqtt(0x40, &[&[0, 1]]));
    // With quality 2 it is heard once, though it is sent twice.
    let twice = mqtt(0x34, &[&topic, &[0, 6], b"21"]);
    host.say(two, &twice);
    host.say(two, &twice);
    host.say(two, &mqtt(0x62, &[&[0, 6]]));
    let answers = [
        mqtt(0x50, &[&[0, 6]]),
        mqtt(0x50, &[&[0, 6]]),
        mqtt(0x70, &[&[0, 6]]),
    ];
    assert_eq!(heard(&mut host, two), answers.concat());
    let got = heard(&mut host, one);
    assert_eq!(got, mqtt(0x32, &[&topic, &[0, 2], b"21"]));

    // From the bench, at an instant.
    let at = host.link.now() + Span::from_ms(7);
    host.link
        .network()
        .publish(message(at, "room/a/warmth", "19"));
    let got = host.read(one, 1);
    assert_eq!(got, mqtt(0x30, &[&text("room/a/warmth"), b"19"]));
    assert_eq!(
        host.link.now(),
        at + Network::BROKER + Span::from_us(100 + 10)
    );

    host.say(one, &mqtt(0xa2, &[&[0, 10], &text("room/+/warmth")]));
    host.say(one, &mqtt(0xc0, &[]));
    assert_eq!(heard(&mut host, one), [0xb0, 2, 0, 10, 0xd0, 0]);
    host.say(two, &mqtt(0x30, &[&topic, b"22"]));
    assert_eq!(heard(&mut host, one), []);
    let broker = host.link.network().broker_mut();
    let all: Vec<_> = broker
        .heard(ear)
        .into_iter()
        .map(|one| (one.from, one.content))
        .collect();
    let from = |name: &str, content: &str| (name.to_owned(), content.as_bytes().to_vec());
    let expected = [
        from("two", "20"),
        from("two", "21"),
        from("", "19"),
        from("two", "22"),
    ];
    assert_eq!(all, expected);
    assert_eq!(broker.heard(ear), []);
}

#[test]
fn a_message_that_is_kept_waits_for_who_comes_later() {
    let mut host = host();
    let one = client(&mut host, &hello("one", 0, true));
    host.say(one, &mqtt(0x31, &[&text("lamp"), b"on"]));
    host.say(one, &mqtt(0x82, &[&[0, 1], &text("+"), &[0]]));
    let expected = [
        mqtt(0x90, &[&[0, 1, 0]]),
        mqtt(0x31, &[&text("lamp"), b"on"]),
    ];
    assert_eq!(heard(&mut host, one), expected.concat());
    assert_eq!(
        host.link.network().broker().kept("lamp").unwrap().content,
        b"on"
    );
    host.say(one, &mqtt(0x31, &[&text("lamp")]));
    host.listen(Span::from_ms(5));
    assert_eq!(host.link.network().broker().kept("lamp"), None);
}

/// Someone whose last words are "gone" on "me".
fn mortal(name: &str) -> Vec<u8> {
    let last = [text("me"), text("gone")].concat();
    mqtt(0x10, &[&text("MQTT"), &[4, 6, 0, 2], &text(name), &last])
}

#[test]
fn the_last_will_is_for_who_goes_without_a_word() {
    let mut host = host();
    let ear = host.link.network().broker_mut().listen("me");
    let gone = |host: &mut Host<Wire>| host.link.network().broker_mut().heard(ear).len();

    let one = client(&mut host, &mortal("polite"));
    host.say(one, &mqtt(0xe0, &[]));
    host.listen(Span::from_ms(10));
    assert_eq!(gone(&mut host), 0);
    let one = client(&mut host, &mortal("rude"));
    host.segment(one, RST, &[]);
    assert_eq!(gone(&mut host), 1);
    // Silent for as long as it said and half as long again.
    let one = client(&mut host, &mortal("silent"));
    host.listen(Span::from_ms(2900));
    assert_eq!(gone(&mut host), 0);
    host.listen(Span::from_ms(200));
    assert_eq!(gone(&mut host), 1);
    assert!(host.sockets[one].ended);
    // Another with the same name takes its place.
    let one = client(&mut host, &mortal("twin"));
    client(&mut host, &mortal("twin"));
    host.listen(Span::from_ms(10));
    assert_eq!(gone(&mut host), 1);
    assert!(host.sockets[one].ended);
}

#[test]
fn a_client_that_is_to_be_remembered_gets_what_it_missed() {
    let mut host = host();
    let one = client(&mut host, &hello("one", 0, false));
    host.say(one, &mqtt(0x82, &[&[0, 1], &text("a"), &[1]]));
    host.listen(Span::from_ms(10));
    host.hang_up(one);
    host.listen(Span::from_ms(10));
    let missed = Message {
        quality: 1,
        ..message(host.link.now(), "a", "missed")
    };
    host.link.network().publish(missed);
    host.listen(Span::from_ms(10));
    let one = host.connect(SERVER, 1883);
    host.say(one, &hello("one", 0, false));
    let expected = [
        mqtt(0x20, &[&[1, 0]]),
        mqtt(0x3a, &[&text("a"), &[0, 1], b"missed"]),
    ];
    assert_eq!(heard(&mut host, one), expected.concat());
}

#[test]
fn who_does_not_speak_mqtt_is_shown_the_door() {
    let mut host = host();
    let broker = host.link.network().broker_mut();
    broker.set_login(Some(("me".into(), "secret".into())));
    let with =
        |flags: u8, more: &[u8]| mqtt(0x10, &[&text("MQTT"), &[4, flags, 0, 0], &text("x"), more]);
    let login = |secret: &str| with(0xc2, &[text("me"), text(secret)].concat());
    let old = mqtt(0x10, &[&text("MQTT"), &[5, 2, 0, 0], &text("x")]);
    let nameless = mqtt(0x10, &[&text("MQTT"), &[4, 0, 0, 0], &text("")]);
    for (said, answer, stays) in [
        (login("secret"), &[0x20, 2, 0, 0][..], true),
        (login("other"), &[0x20, 2, 0, 4], false),
        (with(2, &[]), &[0x20, 2, 0, 4], false),
        (old, &[0x20, 2, 0, 1], false),
        (nameless, &[0x20, 2, 0, 2], false),
        (with(3, &[]), &[], false),
        (mqtt(0xc0, &[]), &[], false),
        (b"GET / HTTP/1.1\r\n\r\n".to_vec(), &[], false),
    ] {
        let socket = host.connect(SERVER, 1883);
        host.say(socket, &said);
        assert_eq!(heard(&mut host, socket), answer, "{said:?}");
        assert_eq!(!host.sockets[socket].ended, stays, "{said:?}");
        host.segment(socket, ACK | FIN, &[]);
        host.listen(Span::from_ms(3000));
    }
}
