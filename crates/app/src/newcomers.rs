//! Parts that are not on the bench yet, each with the library most people use
//! for it: the sketch as a tutorial has it, compiled and run by the chip, with
//! the part wired to its pins.
//!
//! Once a part has its folder and an example, what is here goes there.

use protobench_contracts::{Element, Engine, Hertz, NodeId, Ohm, PinId, Span, Volt};
use protobench_core::{Bench, EngineId, NetId};
use protobench_engine_avr::{Atmega328p, parse_hex, pb, pc, pd};
use protobench_parts::{
    Card, Disk, Eye, Framing, Glass, Hand, I2c, Line, Load, Mpu6050, Remote, Setting, Spi, Tft,
    TftChip, UsbSerial, Works, works,
};
use protobench_project::{Kind, date};

use crate::firmware;

/// A part of our library, set so: its code, and what listens at its legs.
fn ours(id: &str, settings: &[Setting]) -> (Box<dyn Works>, Box<dyn Engine>) {
    let works = works(Kind::new(id).unwrap().package(), settings);
    let works = works.unwrap().unwrap();
    let legs = works.engine().unwrap();
    (works, legs)
}

/// A chip that runs a sketch, and what is wired to it.
struct Table {
    bench: Bench,
    chip: EngineId,
    ground: NetId,
    supply: NetId,
    /// The wires of the last part put on it, in the order they were told.
    wires: Vec<NetId>,
}

impl Table {
    /// With the rails of a board, and nothing on its pins.
    fn new(code: &str) -> Self {
        // What a library is warned of is its own business.
        let (hex, _) = firmware::compile(protobench_project::Board::default(), code)
            .unwrap_or_else(|error| panic!("{error}"));
        let clock = Hertz::new(16_000_000).unwrap();
        let chip = Atmega328p::new(&parse_hex(&hex).unwrap(), clock, Volt(5.0)).unwrap();
        let mut bench = Bench::new();
        let chip = bench.add(chip);
        let mut rail = |name, volts| {
            let net = bench.net(name);
            let rail = bench.add(Load::new(Volt(volts), Ohm(0.05)));
            bench.connect(net, rail, Load::PIN).unwrap();
            net
        };
        let (ground, supply) = (rail("GND", 0.0), rail("5V", 5.0));
        Self {
            bench,
            chip,
            ground,
            supply,
            wires: Vec::new(),
        }
    }

    /// Puts a part on the table, fed, with these of its pins on these of the
    /// chip's.
    fn put(
        &mut self,
        part: Box<dyn Engine>,
        [ground, supply]: [PinId; 2],
        wires: &[(PinId, PinId)],
    ) -> EngineId {
        let part = self.bench.add_boxed(part);
        self.bench.connect(self.ground, part, ground).unwrap();
        self.bench.connect(self.supply, part, supply).unwrap();
        self.wires.clear();
        for (n, (pin, to)) in wires.iter().enumerate() {
            let net = self.bench.net(format!("wire {n}"));
            self.bench.connect(net, self.chip, *to).unwrap();
            self.bench.connect(net, part, *pin).unwrap();
            self.wires.push(net);
        }
        part
    }

    /// What the sketch prints, at 9600 baud.
    fn cable(&mut self) -> Line {
        let line = Line::new(|| Framing {
            bit: Span::from_us(104),
            bits: 8,
            odd: None,
            stops: 1,
            sends: true,
            listens: true,
        });
        let usb = self.bench.add(UsbSerial::new(line.clone(), Volt(5.0)));
        for (name, pin, to) in [("TX", pd(1), UsbSerial::RX), ("RX", pd(0), UsbSerial::TX)] {
            let net = self.bench.net(name);
            self.bench.connect(net, self.chip, pin).unwrap();
            self.bench.connect(net, usb, to).unwrap();
        }
        line
    }

    /// A resistor from a wire to so many volts.
    fn pull_up(&mut self, wire: usize, volts: f64) {
        let up = self.bench.add(Load::new(Volt(volts), Ohm(4_700.0)));
        self.bench.connect(self.wires[wire], up, Load::PIN).unwrap();
    }

    fn wait(&mut self, ms: u64) {
        let until = self.bench.now() + Span::from_ms(ms);
        self.bench.run_until(until).unwrap();
    }
}

/// A clock on the pins of the bus, A4 and A5, and its SQW on pin 2, with the
/// pull-ups its board has; and what the sketch prints. One with nothing to
/// start from has no battery either.
fn ticking(chip: &str, start: Option<&str>, code: &str) -> (Table, Box<dyn Works>, Line) {
    let mut table = Table::new(code);
    let [ground, supply, sda, scl, sqw] = [0, 1, 2, 3, 4].map(PinId);
    let wires = [(sda, pc(4)), (scl, pc(5)), (sqw, pd(2))];
    let start = start.map(|start| date::read(start).unwrap());
    let battery = f64::from(u8::from(start.is_some()));
    let settings = [
        ("time", start.unwrap_or(0.0)),
        ("battery", battery),
        ("celsius", 25.0),
    ];
    // Only the DS3231 knows how warm it is.
    let known = Kind::new(chip).unwrap().package().settings.len();
    let (clock, legs) = ours(chip, &settings[..known]);
    table.put(legs, [ground, supply], &wires);
    for wire in 0..wires.len() {
        table.pull_up(wire, 5.0);
    }
    let line = table.cable();
    (table, clock, line)
}

fn printed(line: &Line) -> String {
    String::from_utf8(line.take()).unwrap()
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn rtclib_sets_a_clock_that_lost_its_power_and_reads_it() {
    let code = |chip: &str, lost: &str| {
        format!(
            "#include <RTClib.h>\nRTC_{chip} rtc;\nvoid setup() {{\n  Serial.begin(9600);\n  if \
             (!rtc.begin()) Serial.println(\"no clock\");\n  if ({lost}) {{\n    \
             Serial.println(\"set\");\n    rtc.adjust(DateTime(2026, 12, 31, 23, 59, 58));\n  \
             }}\n}}\nvoid loop() {{\n  char text[] = \"DDD YYYY-MM-DD hh:mm:ss\";\n  \
             Serial.println(rtc.now().toString(text));\n  delay(1000);\n}}\n"
        )
    };
    let start = "2028-02-28T23:59:59";
    for (chip, code) in [
        ("ds3231", code("DS3231", "rtc.lostPower()")),
        ("ds1307", code("DS1307", "!rtc.isrunning()")),
    ] {
        let (mut table, _, line) = ticking(chip, None, &code);
        table.wait(3_300);
        let told = "set\r\nThu 2026-12-31 23:59:58\r\nThu 2026-12-31 23:59:59\r\nFri 2027-01-01 \
                    00:00:00\r\nFri 2027-01-01 00:00:01\r\n";
        assert_eq!(printed(&line), told, "{chip:?}");
        // One that somebody set is let be.
        let (mut table, clock, line) = ticking(chip, Some(start), &code);
        table.wait(1_500);
        let told = "Mon 2028-02-28 23:59:59\r\nTue 2028-02-29 00:00:00\r\n";
        assert_eq!(printed(&line), told, "{chip:?}");
        let shown = clock.clock().unwrap().shown().unwrap();
        assert!(date::told(shown).starts_with("2028-02-29 "));
    }
}

/// The alarm wakes a program by a pin, and it tells how warm it is.
#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn rtclib_is_woken_by_the_alarm_of_a_ds3231() {
    let code = "#include <RTClib.h>\nRTC_DS3231 rtc;\nvolatile bool rang = false;\nvoid ring() { \
                rang = true; }\nvoid setup() {\n  Serial.begin(9600);\n  rtc.begin();\n  \
                rtc.writeSqwPinMode(DS3231_OFF);\n  rtc.disableAlarm(2);\n  rtc.clearAlarm(1);\n  \
                attachInterrupt(digitalPinToInterrupt(2), ring, FALLING);\n  \
                rtc.setAlarm1(rtc.now() + TimeSpan(2), DS3231_A1_Second);\n}\nvoid loop() {\n  if \
                (!rang) return;\n  rang = false;\n  Serial.println(rtc.now().second());\n  \
                Serial.println(rtc.getTemperature());\n  rtc.clearAlarm(1);\n}\n";
    let (mut table, _, line) = ticking("ds3231", Some("2026-12-31T12:00:10"), code);
    table.wait(1_900);
    assert_eq!(printed(&line), "");
    table.wait(200);
    assert_eq!(printed(&line), "12\r\n25.00\r\n");
}

/// A slot on the pins of the SPI, its select on pin 10, and what the sketch
/// prints.
fn slotted(disk: &Disk, code: &str) -> (Table, Line) {
    type Bus = Spi<Card>;
    let mut table = Table::new(code);
    let wires = [
        (Bus::CS, pb(2)),
        (Bus::MOSI, pb(3)),
        (Bus::MISO, pb(4)),
        (Bus::SCK, pb(5)),
    ];
    let slot = Bus::new("card", Card::new(disk.clone()));
    table.put(Box::new(slot), [Bus::GND, Bus::VCC], &wires);
    let line = table.cable();
    (table, line)
}

/// The library knows nothing of how the card here is made: what it reads was
/// put there by a hand, and what it writes is read by one.
#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_sd_library_reads_a_file_and_writes_another() {
    let code = "#include <SPI.h>\n#include <SD.h>\nvoid setup() {\n  Serial.begin(9600);\n  if \
                (!SD.begin(10)) {\n    Serial.println(\"no card\");\n    return;\n  }\n  File in = \
                SD.open(\"data/hello.txt\");\n  while (in.available()) Serial.write(in.read());\n  \
                in.close();\n  SD.mkdir(\"logs\");\n  File log = SD.open(\"logs/day.csv\", \
                FILE_WRITE);\n  for (int n = 0; n < 300; n++) {\n    log.print(n);\n    \
                log.println(\",reading\");\n  }\n  log.close();\n  SD.remove(\"old.txt\");\n  \
                Serial.println(SD.exists(\"old.txt\") ? \"there\" : \"gone\");\n}\nvoid loop() \
                {}\n";
    let files = [
        ("DATA/HELLO.TXT", &b"from a hand\r\n"[..]),
        ("old.txt", b"x"),
    ];
    let disk = Disk::new(files).unwrap();
    let (mut table, line) = slotted(&disk, code);
    table.wait(1_000);
    assert_eq!(printed(&line), "from a hand\r\ngone\r\n");
    let rows: Vec<_> = (0..300).map(|n| format!("{n},reading\r\n")).collect();
    let log = disk.read("LOGS/DAY.CSV").unwrap();
    assert_eq!(String::from_utf8(log).unwrap(), rows.concat());
    let names = disk.entries().unwrap().into_iter().map(|one| one.path);
    let names: Vec<String> = names.collect();
    assert_eq!(names, ["DATA", "DATA/HELLO.TXT", "LOGS", "LOGS/DAY.CSV"]);

    // Out of its slot, there is none.
    disk.set_in(false);
    let (mut table, line) = slotted(&disk, code);
    table.wait(3_000);
    assert_eq!(printed(&line), "no card\r\n");
}

/// The sensor on the pins of the bus, and its INT on pin 2. Its board has the
/// pull-ups, to its own 3.3 V.
fn held(hand: &Hand, code: &str) -> (Table, Line) {
    type Bus = I2c<Mpu6050>;
    let mut table = Table::new(code);
    let wires = [(Bus::SDA, pc(4)), (Bus::SCL, pc(5)), (Bus::OWN, pd(2))];
    let sensor = Bus::new("mpu6050", Mpu6050::new(hand.clone()));
    table.put(Box::new(sensor), [Bus::GND, Bus::VCC], &wires);
    for wire in 0..2 {
        table.pull_up(wire, 3.3);
    }
    let line = table.cable();
    (table, line)
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn two_libraries_read_how_the_motion_sensor_is_held() {
    let hand = Hand::default();
    hand.turns[0].set(30.0);
    hand.celsius.set(24.0);
    // Of 9.80665 m/s², half on Y and the rest on Z.
    let code = "#include <Adafruit_MPU6050.h>\n#include <Adafruit_Sensor.h>\n#include \
                <Wire.h>\nAdafruit_MPU6050 mpu;\nvoid setup() {\n  Serial.begin(9600);\n  if \
                (!mpu.begin()) { Serial.println(\"none\"); return; }\n  \
                mpu.setAccelerometerRange(MPU6050_RANGE_8_G);\n  \
                mpu.setGyroRange(MPU6050_RANGE_500_DEG);\n  \
                mpu.setFilterBandwidth(MPU6050_BAND_21_HZ);\n  delay(100);\n  sensors_event_t a, g, \
                t;\n  mpu.getEvent(&a, &g, &t);\n  Serial.println(a.acceleration.x);\n  \
                Serial.println(a.acceleration.y);\n  Serial.println(a.acceleration.z);\n  \
                Serial.println(g.gyro.x);\n  Serial.println(t.temperature);\n}\nvoid loop() {}\n";
    let (mut table, line) = held(&hand, code);
    table.wait(1_000);
    assert_eq!(printed(&line), "0.00\r\n4.90\r\n8.49\r\n0.00\r\n24.00\r\n");

    let code = "#include <Wire.h>\n#include <MPU6050.h>\nMPU6050 mpu;\nvoid setup() {\n  \
                Serial.begin(9600);\n  Wire.begin();\n  mpu.initialize();\n  \
                Serial.println(mpu.testConnection() ? \"found\" : \"none\");\n  delay(50);\n  \
                int16_t ax, ay, az, gx, gy, gz;\n  mpu.getMotion6(&ax, &ay, &az, &gx, &gy, \
                &gz);\n  Serial.println(ax);\n  Serial.println(ay);\n  Serial.println(az);\n  \
                Serial.println(gz);\n}\nvoid loop() {}\n";
    let (mut table, line) = held(&hand, code);
    table.wait(500);
    assert_eq!(printed(&line), "found\r\n0\r\n8192\r\n14189\r\n0\r\n");
}

/// The remote of the kits, as a sketch that turns things on with it reads it.
#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn irremote_tells_the_buttons_of_the_remote() {
    let code = "#include <IRremote.hpp>\nvoid setup() {\n  Serial.begin(9600);\n  \
                IrReceiver.begin(2);\n}\nvoid loop() {\n  if (!IrReceiver.decode()) return;\n  if \
                (IrReceiver.decodedIRData.protocol != NEC) Serial.print(\"other \");\n  \
                Serial.print(IrReceiver.decodedIRData.command, HEX);\n  \
                Serial.println(IrReceiver.decodedIRData.flags & IRDATA_FLAGS_IS_REPEAT ? \" \
                still\" : \"\");\n  IrReceiver.resume();\n}\n";
    let mut table = Table::new(code);
    let remote = Remote::default();
    let eye = Eye::new(remote.clone());
    table.put(Box::new(eye), [Eye::GND, Eye::VCC], &[(Eye::OUT, pd(2))]);
    let line = table.cable();
    table.wait(100);
    for (name, command) in Remote::BUTTONS {
        remote.press(command);
        table.wait(30);
        remote.release();
        table.wait(170);
        assert_eq!(printed(&line), format!("{command:X}\r\n"), "{name}");
    }
    remote.press(0x15);
    table.wait(300);
    remote.release();
    table.wait(200);
    assert_eq!(printed(&line), "15\r\n15 still\r\n15 still\r\n");
}

/// The displays of 1.8 inches with a black tab and of 2.4, on the pins of the
/// bus of an Uno and three more, as the libraries' own examples wire them.
#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_colour_displays_show_what_adafruit_gfx_draws() {
    type Bus = Spi<Tft>;
    const BLUE: [u8; 3] = [0, 0, 0xff];
    const YELLOW: [u8; 3] = [0xff, 0xff, 0];
    let small = (
        TftChip::St7735,
        "#include <Adafruit_ST7735.h>\nAdafruit_ST7735 tft(10, 9, 8);\n#define BEGIN \
         initR(INITR_BLACKTAB)\n",
    );
    let large = (
        TftChip::Ili9341,
        "#include <Adafruit_ILI9341.h>\nAdafruit_ILI9341 tft(10, 9, 8);\n#define BEGIN begin()\n",
    );
    for (chip, begins) in [small, large] {
        let code = format!(
            "#include <SPI.h>\n#include <Adafruit_GFX.h>\n{begins}void setup() {{\n  \
             tft.BEGIN;\n  tft.fillScreen(0x001F);\n  \
             tft.fillRect(10, 20, 30, 40, 0xFFE0);\n  tft.setRotation(1);\n  \
             tft.drawPixel(0, 0, 0xFFE0);\n  tft.setTextColor(0xFFE0);\n  \
             tft.setCursor(100, 100);\n  tft.print(\"L\");\n}}\nvoid loop() {{}}\n"
        );
        let mut table = Table::new(&code);
        let glass = Glass::new(chip);
        let display = Bus::new("tft", Tft::new(glass.clone()));
        let wires = [
            (Bus::CS, pb(2)),
            (Bus::MORE, pb(1)),
            (PinId(Bus::MORE.0 + 1), pb(0)),
            (Bus::MOSI, pb(3)),
            (Bus::SCK, pb(5)),
        ];
        table.put(Box::new(display), [Bus::GND, Bus::VCC], &wires);
        table.wait(200);
        assert!(!glass.is_on());
        table.wait(1_800);
        assert!(glass.is_on());
        let last = glass.across() - 1;
        let mut seen = Vec::new();
        for y in 0..glass.down() {
            for x in 0..=last {
                let is_filled = (10..40).contains(&x) && (20..60).contains(&y);
                match glass.dot(x, y) {
                    BLUE => assert!(!is_filled, "{x} {y}"),
                    YELLOW if !is_filled => seen.push((x, y)),
                    other => assert_eq!((other, is_filled), (YELLOW, true), "{x} {y}"),
                }
            }
        }
        // Lying on its side, its first dot is the one at the top right, and an
        // L lies with it: seven dots down its back and four more along its
        // foot.
        let mut told = vec![(last, 0)];
        told.extend((0..7).map(|n| (last - 100 - n, 100)));
        told.extend((1..5).map(|n| (last - 106, 100 + n)));
        told.sort_by_key(|(x, y)| (*y, *x));
        assert_eq!(seen, told, "{chip:?}");
    }
}

/// A motor of two coils on its driver, fed 12 V, with STEP on pin 3 and DIR on
/// pin 2, as the example of the library for a driver has them.
#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn accelstepper_turns_a_motor_through_its_driver() {
    let code = "#include <AccelStepper.h>\nAccelStepper motor(AccelStepper::DRIVER, 3, 2);\nvoid \
                setup() {\n  motor.setMaxSpeed(1500);\n  motor.setAcceleration(4000);\n  \
                motor.runToNewPosition(400);\n  motor.runToNewPosition(300);\n}\nvoid loop() \
                {}\n";
    let mut table = Table::new(code);
    // By their places on the board of the driver, from 0.
    let [reset, sleep, step, dir, ground, logic, power] = [4, 5, 6, 7, 8, 9, 15].map(PinId);
    let (_driver, legs) = ours("a4988", &[("limit", 1.5)]);
    let driver = table.put(legs, [ground, logic], &[(step, pd(3)), (dir, pd(2))]);
    for pin in [sleep, reset] {
        table.bench.connect(table.supply, driver, pin).unwrap();
    }
    let (shaft, legs) = ours("nema17", &[]);
    let motor = table.bench.add_boxed(legs);
    let twelve = table.bench.net("12 V");
    let supply = table.bench.add(Load::new(Volt(12.0), Ohm(0.05)));
    table.bench.connect(twelve, supply, Load::PIN).unwrap();
    table.bench.connect(twelve, driver, power).unwrap();
    // 1A and 1B on one coil, and 2A and 2B on the other.
    for (from, to) in [([11, 10], [0, 1]), ([12, 13], [2, 3])] {
        let (from, to) = (from.map(PinId), to.map(PinId));
        let ends = [0, 1].map(|n| {
            let net = table.bench.net(format!("coil {}", to[n].0));
            table.bench.connect(net, driver, from[n]).unwrap();
            table.bench.connect(net, motor, to[n]).unwrap();
            net
        });
        let coil = Element::Resistor {
            a: NodeId(0),
            b: NodeId(0),
            resistance: Ohm(1.5),
        };
        table.bench.part(coil, ends[0], ends[1]).unwrap();
    }
    table.wait(2_000);
    // Two turns, and half a turn back. The driver starts between two steps.
    let took = shaft.moves().angle / 360.0 * 200.0;
    assert!((took - 300.5).abs() < 0.1, "{took}");
    assert!(shaft.steps().unwrap().lost.abs() < 0.1);
}
