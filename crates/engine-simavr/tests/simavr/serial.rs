//! The serial ports of the Rust engine against those of simavr.
//!
//! simavr 1.6 has no wave on TXD and reads none on RXD: it tells of a byte
//! when UDR0 is written, and is given one whole. So the bytes on the wire of
//! the Rust engine, frame by frame, are compared with the bytes simavr tells
//! of, and what a program sees of them on both: the flags, the interrupts
//! and their vectors, in the same order.
//!
//! Not the times, but for one case below. To simavr a frame always has a
//! parity bit, there or not; UDR0 has room again only when the frame is
//! over, where the chip has room as soon as the byte moves on to be shifted
//! out; and a byte that comes is there a whole frame after it is given,
//! where the chip has it in the middle of its first stop bit. The exact
//! times are in the tests of the Rust engine, counted by hand.

use protobench_conformance::{Scenario, Trace, trace};
use protobench_contracts::{Drive, Engine, Input, Output, PinId, Span, Stop, Time, Volt};
use protobench_engine_avr::Atmega2560;

use super::asm::serial::{
    Format, RXD, TXB8, TXD, UCSR0A, UDR0, USART_RX, USART_TX, USART_UDRE, add, andi, cycle, frames,
    line, open_at, sbrs, wave,
};
use super::asm::{
    DDRB, DDRC, NOP, PORTB, PORTC, SEI, SLEEP, SMCR, ldi, lds, out, rjmp, sts, words,
};
use super::rig::{C, Rig, UNO};
use super::{Random, agreed, alike, handled, on_each};

/// A serial port.
#[derive(Debug, Clone, Copy)]
pub(super) struct Port {
    rig: Rig,
    pub(super) n: u8,
    /// `UCSRnA`, from which the others are counted.
    at: u16,
    pub(super) rxd: PinId,
    pub(super) txd: PinId,
    /// The vectors of a byte that came, of room for the next, and of a frame
    /// that is over.
    vectors: [usize; 3],
}

/// The one of an `ATmega328P`.
pub(super) const ONLY: Port = Port {
    rig: UNO,
    n: 0,
    at: UCSR0A,
    rxd: RXD,
    txd: TXD,
    vectors: [USART_RX, USART_UDRE, USART_TX],
};

impl Port {
    pub(super) fn all(rig: Rig) -> Vec<Self> {
        if !rig.is_mega() {
            return vec![ONLY];
        }
        let ports = [
            (0xc0, ('E', 0), 25),
            (0xc8, ('D', 2), 36),
            (0xd0, ('H', 0), 51),
            (0x130, ('J', 0), 54),
        ];
        let port = |(n, (at, (letter, bit), first))| Self {
            rig,
            n,
            at,
            rxd: Atmega2560::pin(letter, bit).unwrap(),
            txd: Atmega2560::pin(letter, bit + 1).unwrap(),
            vectors: [first, first + 1, first + 2],
        };
        (0..).zip(ports).map(port).collect()
    }

    /// `UDRn`.
    fn data(self) -> u16 {
        self.at + (UDR0 - UCSR0A)
    }
}

/// Any way of making frames, and any rate: the divisor, whether the rate is
/// doubled, and the cycles a bit takes.
fn framing(random: &mut Random, most: u16) -> (Format, u16, bool, u64) {
    let format = Format {
        bits: 5 + random.below(most - 4),
        parity: [None, Some(false), Some(true)][usize::from(random.below(3))],
        stops: 1 + random.below(2),
    };
    let double = random.below(2) == 1;
    // From the fastest there is to a few hundred baud.
    let divisor = match random.below(4) {
        0 => random.below(3),
        1 => random.below(40),
        2 => random.below(300),
        _ => 255 + random.below(2_000),
    };
    let bit = (u64::from(divisor) + 1) * if double { 8 } else { 16 };
    (format, divisor, double, bit)
}

/// What the Rust engine did to its pins but for the two of the serial port,
/// and the frames it sent on TXD.
pub(super) fn ours(
    port: Port,
    program: &[u16],
    inputs: Vec<(Time, Input)>,
    cycles: u64,
    (bit, format): (u64, Format),
    what: &str,
) -> (Trace, Vec<u16>) {
    let scenario = Scenario {
        length: Span::from_ps(cycles * 62_500),
        inputs,
    };
    let mut rust = port.rig.ours(program);
    let mut all =
        trace(&mut *rust, &scenario, scenario.length).unwrap_or_else(|e| panic!("{e}, {what}"));
    let edges: Vec<_> = line(&all, port.txd)
        .into_iter()
        .filter_map(|(at, level)| Some((at, level?)))
        .collect();
    let sent = frames(&edges, bit, format, cycles);
    for (_, outputs) in &mut all {
        outputs.retain(
            |output| !matches!(output, Output::Drive { pin, .. } if [port.rxd, port.txd].contains(pin)),
        );
    }
    all.retain(|(_, outputs)| !outputs.is_empty());
    (all, sent.into_iter().map(|(_, data)| data).collect())
}

/// What simavr did to its pins, given each of these bytes at its cycle, and
/// the bytes it was told to send.
pub(super) fn theirs(
    port: Port,
    program: &[u16],
    comes: &[(u64, u8)],
    cycles: u64,
    what: &str,
) -> (Trace, Vec<u8>) {
    let mut chip = port.rig.simavr(program);
    let mut all = Trace::new();
    let mut run = |chip: &mut protobench_engine_simavr::Simavr, until: u64| {
        loop {
            let mut outputs = Vec::new();
            let stop = chip
                .advance(cycle(until), &mut outputs)
                .unwrap_or_else(|e| panic!("simavr: {e}, {what}"));
            if stop == Stop::Deadline {
                break;
            }
            all.push((chip.now(), outputs));
        }
    };
    for &(at, byte) in comes {
        run(&mut chip, at);
        chip.receive_on(port.n, byte);
    }
    run(&mut chip, cycles);
    let sent = chip.sent_on(port.n.into()).iter();
    let sent = sent.map(|(_, byte)| *byte).collect();
    (all, sent)
}

/// The number that port C, all outputs and all low, shows after this.
fn shown(port: Port, outputs: &[Output]) -> usize {
    let first = port.rig.first(C);
    let bits = outputs.iter().map(|output| match output {
        Output::Drive {
            pin,
            drive: Drive::Source { voltage, .. },
        } if voltage.0 > 2.5 => 1 << (usize::from(pin.0) - first),
        _ => 0,
    });
    bits.sum()
}

/// What was done to the pins, whenever it was.
fn done(trace: &Trace) -> Vec<&Vec<Output>> {
    trace.iter().map(|(_, outputs)| outputs).collect()
}

/// A program that sends, and how.
struct Sender {
    program: Vec<u16>,
    /// The cycles of a bit, and the frames it makes.
    bit: u64,
    format: Format,
    /// Looking at UDRE0, from its interrupt, or from that of TXC0.
    style: u16,
    asleep: bool,
    ninth: bool,
    what: String,
}

/// A program that sends a byte after the other, each `step` more than the
/// last: looking at UDRE0 until there is room, or from the interrupt that
/// says so, or from the one that says a frame is over.
///
/// The interrupt that says there is room always writes a byte: on the chip
/// it asks again and again for as long as there is room, and simavr asks
/// once a frame.
fn sender(port: Port, random: &mut Random) -> Sender {
    const TXEN: u16 = 1 << 3;
    let (format, divisor, double, bit) = framing(random, 9);
    let style = random.below(3);
    let asleep = random.below(2) == 1;
    let (first, step) = (random.below(256), 1 + random.below(255));
    let ninth = if random.below(2) == 1 { TXB8 } else { 0 };

    let mut main = words![ldi(16, 0xff), out(DDRB, 16), out(DDRC, 16)];
    main.extend(words![ldi(17, first), ldi(19, step)]);
    let asks = [0, 1 << 5, 1 << 6][usize::from(style)];
    main.extend(open_at(
        port.at,
        divisor,
        double,
        format,
        TXEN | ninth | asks,
    ));
    if style == 0 {
        main.extend(words![
            lds(18, port.at),
            sbrs(18, 5),
            rjmp(-4),
            sts(port.data(), 17),
            add(17, 19),
            out(PORTB, 17),
            rjmp(-9),
        ]);
    } else {
        if style == 2 {
            main.extend(words![sts(port.data(), 17), add(17, 19)]);
        }
        main.extend(words![ldi(16, 1), out(SMCR, 16), SEI]);
        main.extend([if asleep { SLEEP } else { NOP }, rjmp(-2)]);
    }
    let body = words![
        sts(port.data(), 17),
        add(17, 19),
        ldi(16, 0),
        out(PORTC, 16)
    ];
    let what = format!(
        "{port:?}, {format:?}, divisor {divisor}, double {double}, style {style}, the ninth bit \
         {ninth}, {}",
        if asleep { "asleep" } else { "awake" }
    );
    Sender {
        program: handled(random.rig, main, PORTB, &body),
        bit,
        format,
        style,
        asleep,
        ninth: ninth != 0,
        what,
    }
}

/// The bytes a program sends are the same on the wire of the Rust engine as
/// simavr says they are, and the interrupts that ask for each come from the
/// same vector, as often.
///
/// And once a frame, to the cycle or two that simavr is off by when waking,
/// where simavr has the length of a frame right: with a parity bit, and the
/// program asleep until there is room in UDR0.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_serial_port_sends_as_in_simavr() {
    on_each(sends);
}

fn sends(rig: Rig) {
    let mut ports = Port::all(rig).into_iter().cycle();
    let (mut bytes, mut timed, mut worst) = (0, 0, 0);
    for seed in 1..=400 {
        let mut random = rig.random(0xbb67_ae85_84ca_a73b ^ seed);
        let port = ports.next().unwrap();
        let Sender {
            program,
            bit,
            format,
            style,
            asleep,
            ninth,
            what,
        } = sender(port, &mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");
        let cycles = 800 + 16 * format.length() * bit;
        let (ours, sent) = ours(port, &program, Vec::new(), cycles, (bit, format), &what);
        let (theirs, told) = theirs(port, &program, &[], cycles, &what);

        // The ninth bit is not in UDR0, and simavr tells only what was
        // written there. A byte it was told of may still be on its way.
        let low = format.mask() & 0xff;
        let both = sent.len().min(told.len());
        assert!(both >= 8, "{} and {} bytes, {what}", sent.len(), told.len());
        for (n, (ours, theirs)) in sent.iter().zip(&told).enumerate() {
            assert_eq!(ours & low, u16::from(*theirs) & low, "byte {n}, {what}");
            if format.bits == 9 {
                assert_eq!(ours >> 8 == 1, ninth, "byte {n}, {what}");
            }
        }
        bytes += both;

        // The two ports made outputs, and then whatever the program shows:
        // each byte it is about to send, or the vector, how many times it
        // came and that it went back.
        assert_eq!(ours[..2], theirs[..2], "{what}");
        let (did, they_did) = (done(&ours), done(&theirs));
        let both = did.len().min(they_did.len());
        assert!(
            both >= 8,
            "{} and {} changes, {what}",
            did.len(),
            they_did.len()
        );
        assert_eq!(did[..both], they_did[..both], "{what}");
        if style != 0 {
            let vector = port.vectors[usize::from(style)];
            assert_eq!(shown(port, &ours[2].1), vector, "{what}");
        }

        // From the third time there is room: the first two bytes follow one
        // another at once on the chip, which has a place for one waiting.
        // Not with nine bits: simavr counts the bits of a frame when UBRR0L
        // is written, and UCSZ02 is written after it here.
        let frame = format.length() * bit;
        let right = format.parity.is_some() && format.bits < 9;
        let exact = style == 1 && right && asleep && frame > 400;
        if exact {
            let from = 2 + 3 * 2;
            let rebased = |trace: &Trace| {
                let start = trace[from].0;
                let after = trace[from..].iter();
                after
                    .map(|(at, outputs)| (Time::ZERO + (*at - start), outputs.clone()))
                    .collect::<Trace>()
            };
            let (ours, theirs) = (rebased(&ours), rebased(&theirs));
            let slack = Span::from_ps(2 * 62_500);
            worst = worst.max(alike(&ours, &theirs, slack, &what));
            timed += ours.len().min(theirs.len());
        }
    }
    assert!(bytes > 400 * 10, "only {bytes} bytes compared");
    assert!(timed > 300, "only {timed} changes compared in time");
    let name = "the bytes the serial port sends, not the time";
    agreed(rig, "sent", name, 400, bytes, 0);
    let name = "when the serial port has room for the next byte";
    agreed(rig, "sent-time", name, 400, timed, worst);
}

/// A program that takes each byte that comes and shows it, with the flags
/// before and after: looking at RXC0 until one is there, or from the
/// interrupt that says so. And that may send each one back.
fn receiver(port: Port, random: &mut Random) -> (Vec<u16>, (u64, Format), (bool, bool), String) {
    const RXEN: u16 = 1 << 4;
    const TXEN: u16 = 1 << 3;
    // Not nine bits: simavr has no RXB80.
    let (format, divisor, double, bit) = framing(random, 8);
    let interrupts = random.below(2) == 1;
    let asleep = random.below(2) == 1;
    let echo = random.below(2) == 1;

    let mut main = words![ldi(16, 0xff), out(DDRB, 16), out(DDRC, 16)];
    let control = RXEN | if echo { TXEN } else { 0 } | u16::from(interrupts) << 7;
    main.extend(open_at(port.at, divisor, double, format, control));
    // The flags, but for UDRE0 with the transmitter off: there simavr says
    // UDR0 has no room, and the chip that it has. And the flags after the
    // byte is taken, but not with one on its way back: simavr says UDR0 has
    // no room for the whole of a frame.
    let flags = |shows: u16| {
        let known = if echo { 0xff } else { 0xff & !(1 << 5) };
        words![lds(18, port.at), andi(18, known), out(shows, 18)]
    };
    let taken = |shows: u16| {
        let mut taken = flags(shows);
        taken.extend(words![lds(17, port.data()), out(PORTB, 17)]);
        if echo {
            taken.extend(sts(port.data(), 17));
        } else {
            taken.extend(flags(shows));
        }
        taken
    };
    let mut body = Vec::new();
    if interrupts {
        main.extend(words![ldi(16, 1), out(SMCR, 16), SEI]);
        main.extend([if asleep { SLEEP } else { NOP }, rjmp(-2)]);
        body = taken(PORTB);
        body.extend(words![ldi(16, 0), out(PORTC, 16)]);
    } else {
        main.extend(words![lds(18, port.at), sbrs(18, 7), rjmp(-4)]);
        let taken = taken(PORTC);
        let back = i16::try_from(taken.len()).unwrap() + 5;
        main.extend(taken);
        main.push(rjmp(-back));
    }
    let what = format!(
        "{port:?}, {format:?}, divisor {divisor}, double {double}, interrupts {interrupts}, asleep \
         {asleep}, echo {echo}"
    );
    let how = (interrupts, echo);
    (
        handled(random.rig, main, PORTB, &body),
        (bit, format),
        how,
        what,
    )
}

/// Bytes that come on RXD, at any moment and any rate, are the same to a
/// program on the Rust engine, which reads them off the wire bit by bit, as
/// on simavr, which is handed each one: the same bytes in the same order,
/// with the same flags, each from the interrupt of the same vector, and sent
/// back the same.
///
/// The frames are good ones: simavr has no frame error and no parity error,
/// and loses a byte only after 64 are waiting. What the Rust engine does
/// with a bad frame is checked against the datasheet alone.
///
/// Each within three bits of the other's: simavr has a byte a whole frame
/// after it is given, and counts a parity bit in every frame.
#[test]
#[ignore = "needs tools/simavr-bridge"]
fn the_serial_port_receives_as_in_simavr() {
    on_each(receives);
}

fn receives(rig: Rig) {
    let mut ports = Port::all(rig).into_iter().cycle();
    let (mut compared, mut back, mut worst) = (0, 0, 0);
    for seed in 1..=400 {
        let mut random = rig.random(0x3c6e_f372_fe94_f82b ^ seed);
        let port = ports.next().unwrap();
        let (program, (bit, format), (interrupts, echo), what) = receiver(port, &mut random);
        let what = format!("{what}, seed {seed}, program {program:04x?}");

        // The line rests high. Then frames at any picosecond, far enough
        // apart for each to be shown, and sent back, before the next is in.
        let high = Input::Pin {
            pin: port.rxd,
            voltage: Some(Volt(5.0)),
        };
        let mut inputs = vec![(Time::ZERO, high)];
        let mut comes = Vec::new();
        let mut data: Vec<u16> = Vec::new();
        let mut at = 700 * 62_500;
        for _ in 0..8 {
            at += u64::from(random.below(2_000)) * 62_500 + u64::from(random.below(62_500));
            let mut byte = random.below(256) & format.mask();
            if data.last() == Some(&byte) {
                byte ^= 1;
            }
            data.push(byte);
            let levels = format.levels(byte);
            let edges = wave(port.rxd, 0, bit, &levels).into_iter();
            inputs.extend(
                edges.map(|(after, input)| (Time::from_ps(at) + (after - Time::ZERO), input)),
            );
            comes.push((at / 62_500, u8::try_from(byte).unwrap()));
            at += (3 * (format.length() + 1) * bit + 300) * 62_500;
        }
        let cycles = at / 62_500;

        let (ours, sent) = ours(port, &program, inputs, cycles, (bit, format), &what);
        let (theirs, told) = theirs(port, &program, &comes, cycles, &what);
        assert_eq!(ours.len(), theirs.len(), "{what}");
        // The two ports made outputs. Then each byte, which is never the one
        // before it; from an interrupt, with the vector, how many times it
        // came, the flags, and that it went back. One of these may be the
        // number port B already shows, as a first byte of zero is.
        let each = if interrupts { 3 } else { 1 };
        assert!(ours.len() >= 2 + 7 * each, "{} changes, {what}", ours.len());
        if interrupts {
            assert_eq!(shown(port, &ours[2].1), port.vectors[0], "{what}");
        }
        let slack = Span::from_ps((3 * bit + 12) * 62_500);
        worst = worst.max(alike(&ours, &theirs, slack, &what));
        compared += ours.len();
        if echo {
            let told: Vec<u16> = told
                .into_iter()
                .map(|byte| u16::from(byte) & format.mask())
                .collect();
            assert_eq!(sent, data, "{what}");
            assert_eq!(told, data, "{what}");
            back += sent.len();
        } else {
            assert!(sent.is_empty() && told.is_empty(), "{what}");
        }
    }
    assert!(compared > 400 * 25, "only {compared} changes compared");
    assert!(back > 100 * 8, "only {back} bytes sent back");
    agreed(
        rig,
        "received",
        "the bytes the serial port takes",
        400,
        compared,
        worst,
    );
}
