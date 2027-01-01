//! With programs really compiled, by the toolchain of this computer or the
//! container of `tools/avr-tools`.

use std::sync::Arc;

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;

use super::*;
use crate::{Opened, firmware, sim::Sim};

pub(crate) const C: &str = "#include <avr/io.h>
#include <util/delay.h>
#include <avr/eeprom.h>

typedef struct { int16_t x; uint8_t tag; char name[4]; } Point;
enum Mode { IDLE, BUSY = 5 };

volatile uint16_t count;
static uint8_t hits[4];
Point where = {-3, 7, \"ab\"};
enum Mode mode = BUSY;
float ratio = 1.5f;
const char *said = \"hello\";
uint8_t EEMEM kept = 3;

__attribute__((noinline)) static uint16_t twice(uint16_t n) {
    static uint8_t calls;
    calls++;
    return n * 2 + calls;
}

int main(void) {
    DDRB |= 1 << PB5;
    for (;;) {
        count = twice(count);
        hits[count & 3]++;
        where.x += count;
        PORTB ^= 1 << PB5;
        _delay_ms(10);
    }
}
";

pub(crate) const SKETCH: &str = "int total = 40;
bool lit = false;
String word_said = \"hi\";

void loop() {
  total = add(total);
  lit = !lit;
  digitalWrite(13, lit);
  delay(10);
}

int add(int n) {
  static byte calls = 0;
  calls++;
  return n + calls;
}

void setup() {
  pinMode(13, OUTPUT);
  Serial.begin(9600);
}
";

/// The line of a source that has this in it, counted from 1.
pub(crate) fn line(code: &str, what: &str) -> u32 {
    let at = code.lines().position(|line| line.contains(what)).unwrap();
    u32::try_from(at).unwrap() + 1
}

/// Compiles a source, and answers its HEX and the way back to it.
pub(crate) fn made(code: &str) -> (String, Arc<Map>) {
    let (hex, _) = firmware::compile(protobench_project::Board::default(), code).unwrap();
    (
        hex,
        firmware::way_back(protobench_project::Board::default(), code)
            .unwrap()
            .1,
    )
}

#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn plain_c_has_its_lines_its_functions_and_its_variables() {
    let (hex, map) = made(C);
    let main = map.scopes.iter().find(|s| s.name == "main").unwrap();
    assert!(main.mine && main.inside.is_none());
    assert_eq!(map.functions(), ["twice", "main"]);
    // Each line that does something begins somewhere, and says it is there.
    for what in [
        "calls++",
        "DDRB |=",
        "count = twice",
        "hits[count",
        "PORTB ^=",
        "_delay",
    ] {
        let line = line(C, what);
        let (found, stops) = map.stops_of(line).unwrap();
        assert!(
            found == line || what == "DDRB |=" && found > line,
            "{what}: {found}"
        );
        assert!(!stops.is_empty() && stops.len() < 3, "{what}: {stops:?}");
        for at in stops {
            assert_eq!(map.place(at).line, Some(found), "{what}");
        }
    }
    // One with nothing in the program gives the next that has something.
    let (found, _) = map.stops_of(line(C, "static uint8_t calls")).unwrap();
    assert_eq!(found, line(C, "calls++"));
    assert_eq!(map.stops_of(1_000), None);
    assert_eq!(map.stops_of_function("twice").len(), 1);
    assert_eq!(map.stops_of_function("nothing"), [] as [u16; 0]);

    let variable = |name: &str| map.variables.iter().find(|v| v.name == name).unwrap();
    assert_eq!(variable("count").kind.name(), "uint16_t");
    assert_eq!(variable("hits").kind.name(), "uint8_t[4]");
    assert_eq!(variable("where").kind.name(), "Point");
    assert_eq!(variable("said").kind.name(), "const char *");
    assert_eq!(variable("calls").of.as_deref(), Some("twice"));
    assert!(matches!(variable("kept").space, Space::Eeprom(0)));
    assert!(matches!(variable("mode").kind, Kind::Enum { .. }));
    assert!(map.variables.iter().all(|v| v.name != "UDR0"));
    assert_eq!(map.gone, ["n"]);
    // What it takes is what is in it.
    let words = parse_hex(&hex).unwrap();
    assert_eq!(map.flash as usize, words.len() * 2);
    assert_eq!(u32::from(map.variables_end), 0x100 + map.ram);
    assert!(map.frame(map.stops_of_function("twice")[0]).is_some());
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_has_the_lines_the_person_wrote() {
    let (_, map) = made(SKETCH);
    let mut functions = map.functions();
    functions.sort_unstable();
    assert_eq!(functions, ["add", "loop", "setup"]);
    for what in [
        "total = add",
        "lit = !lit",
        "digitalWrite(13",
        "delay(10",
        "calls++",
        "pinMode",
        "Serial.begin",
    ] {
        let line = line(SKETCH, what);
        let (found, stops) = map.stops_of(line).unwrap();
        assert_eq!(found, line, "{what}");
        // The compiler may write the same call twice, for two ways to it.
        assert!((1..3).contains(&stops.len()), "{what}: {stops:?}");
        assert_eq!(map.place(stops[0]).line, Some(line), "{what}");
    }
    let variable = |name: &str| map.variables.iter().find(|v| v.name == name).unwrap();
    assert_eq!(variable("total").kind.name(), "int");
    assert_eq!(variable("lit").kind, Kind::Bool);
    assert_eq!(variable("word_said").kind.name(), "String");
    assert_eq!(variable("calls").of.as_deref(), Some("add"));
    assert!(variable("calls").mine);
    assert!(!variable("timer0_millis").mine);
    // Nor is what the compiler made for itself in the person's file.
    let made = map.variables.iter().filter(|v| v.mine);
    assert!(made.clone().all(|v| !v.name.starts_with("__")));
}

/// The program of a source on the bench, with the way back to it.
pub(crate) fn bench(code: &str) -> Sim {
    let (hex, map) = made(code);
    let mut opened = Opened::blink().unwrap();
    opened.program = parse_hex(&hex).unwrap();
    let mut sim = Sim::new(opened).unwrap();
    sim.debug.map = Some(map);
    sim.arm();
    sim
}

/// Runs until something stops it, for `ms` at most, and answers the line it
/// is at.
fn runs(sim: &mut Sim, ms: u64) -> Option<u32> {
    for _ in 0..ms {
        if !sim.running {
            break;
        }
        sim.run_for(Span::from_ms(1));
    }
    assert!(!sim.running, "it did not stop");
    assert_eq!(sim.error, None);
    sim.standing().unwrap().0.line
}

fn read(sim: &Sim, what: &str) -> String {
    let map = sim.debug.map.as_deref();
    Reading::of(what, sim.chip().unwrap(), map).unwrap().value
}

#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn plain_c_stops_at_a_line_and_goes_on_by_lines() {
    let mut sim = bench(C);
    let calls = line(C, "count = twice");
    let hits = line(C, "hits[count");
    sim.debug.lines.insert(calls);
    sim.arm();
    assert_eq!(runs(&mut sim, 50), Some(calls));
    assert_eq!(sim.debug.why, Some(Why::Breakpoint));
    assert_eq!(read(&sim, "count"), "0");
    assert_eq!(read(&sim, "where"), "{x = -3, tag = 7, name = \"ab\"}");
    assert_eq!(read(&sim, "where.name[1]"), "98 'b'");
    assert_eq!(read(&sim, "mode"), "BUSY (5)");
    assert_eq!(read(&sim, "ratio"), "1.5");
    assert!(read(&sim, "said").ends_with("\"hello\""));

    // Over the call: to the next line, with the call done.
    sim.step_line(false);
    assert_eq!(runs(&mut sim, 50), Some(hits));
    assert_eq!(sim.debug.why, Some(Why::Step));
    assert_eq!(read(&sim, "count"), "1");
    assert_eq!(read(&sim, "twice::calls"), "1");

    // Around again, and into it.
    sim.run_or_pause();
    assert_eq!(runs(&mut sim, 50), Some(calls));
    sim.step_line(true);
    let inside = runs(&mut sim, 50).unwrap();
    assert!(inside > line(C, "static uint16_t twice") - 1 && inside <= line(C, "return n"));
    let (level, _) = sim.standing().unwrap();
    assert_eq!(level.function.as_deref(), Some("twice"));
    let map = sim.debug.map.clone().unwrap();
    let levels = levels(&map, sim.chip().unwrap());
    let told: Vec<_> = levels
        .iter()
        .map(|l| (l.function.as_deref(), l.line))
        .collect();
    assert_eq!(
        told,
        [(Some("twice"), Some(inside)), (Some("main"), Some(calls))]
    );

    // And out of it: back on the line that called, which is not over.
    assert!(sim.can_step_out());
    sim.step_out();
    assert_eq!(runs(&mut sim, 50), Some(calls));
    assert_eq!(sim.standing().unwrap().0.function.as_deref(), Some("main"));
    assert!(!sim.can_step_out());

    // An instruction at a time, each at its place.
    let before = sim.chip().unwrap().cycles();
    sim.step_instruction();
    let after = sim.chip().unwrap().cycles();
    assert!((1..=5).contains(&(after - before)), "{}", after - before);
    assert!(!sim.running);

    // With the breakpoint gone it runs on.
    sim.debug.lines.clear();
    sim.arm();
    sim.run_or_pause();
    sim.run_for(Span::from_ms(100));
    assert!(sim.running);
    assert_ne!(read(&sim, "count"), "1");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn a_sketch_goes_by_the_lines_the_person_wrote() {
    let mut sim = bench(SKETCH);
    let calls = line(SKETCH, "total = add");
    sim.debug.lines.insert(calls);
    sim.arm();
    assert_eq!(runs(&mut sim, 50), Some(calls));
    assert_eq!(read(&sim, "total"), "40");
    assert_eq!(read(&sim, "word_said"), "\"hi\"");
    sim.step_line(false);
    let mut seen = vec![runs(&mut sim, 50).unwrap()];
    assert_eq!(read(&sim, "total"), "41");
    // Every line in its turn, over what the core of Arduino does.
    while *seen.last().unwrap() != calls && seen.len() < 9 {
        sim.step_line(false);
        seen.push(runs(&mut sim, 50).unwrap());
    }
    let of = |what| line(SKETCH, what);
    let wanted = [
        of("lit = !lit"),
        of("digitalWrite(13"),
        of("delay(10"),
        calls,
    ];
    let turns: Vec<u32> = seen
        .iter()
        .copied()
        .filter(|l| wanted.contains(l))
        .collect();
    assert_eq!(turns, wanted, "{seen:?}");
    assert_eq!(seen.len(), 4, "{seen:?}");
    // Into the function of the sketch, though it was put inside `loop`.
    sim.step_line(true);
    assert_eq!(runs(&mut sim, 50), Some(of("calls++")));
    assert_eq!(sim.standing().unwrap().0.function.as_deref(), Some("add"));
}

#[test]
#[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
fn registers_and_ports_are_what_the_chip_holds() {
    let mut sim = bench(C);
    let after = line(C, "_delay_ms");
    sim.debug.lines.insert(after);
    sim.arm();
    runs(&mut sim, 50);
    let chip = sim.chip().unwrap();
    assert_eq!(read(&sim, "DDRB"), "0x20 (0b00100000)");
    assert_eq!(read(&sim, "PORTB"), "0x20 (0b00100000)");
    for n in 0..32 {
        let held = chip.data(n).unwrap();
        assert_eq!(
            read(&sim, &format!("r{n}")),
            format!("{held:#04x} ({held})")
        );
    }
    assert_eq!(read(&sim, "PC"), format!("{:#06x}", chip.program_counter()));
    assert_eq!(read(&sim, "SP"), format!("{:#06x}", chip.stack_pointer()));
    let map = sim.debug.map.clone().unwrap();
    let count = map.variables.iter().find(|v| v.name == "count").unwrap();
    let Space::Ram(at) = count.space else {
        panic!("{count:?}");
    };
    assert!(read(&sim, &format!("{at:#x}:2")).contains(": 01 00 "));
    let gone = Reading::of("n", chip, Some(&map));
    assert_eq!(gone, Err(Unread::Gone));
    assert_eq!(
        Reading::of("nobody", chip, Some(&map)),
        Err(Unread::Unknown)
    );
    assert_eq!(
        Reading::of("hits[4]", chip, Some(&map)),
        Err(Unread::NoPart)
    );
}
