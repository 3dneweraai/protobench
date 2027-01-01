//! Parts that are not on the bench yet, each with the library most people use
//! for it: the sketch as a tutorial has it, compiled and run by the chip, with
//! the part wired to its pins.
//!
//! Once a part has its folder and an example, what is here goes there.

use protobench_contracts::{Element, Engine, Hertz, NodeId, Ohm, PinId, Span, Volt};
use protobench_core::{Bench, EngineId, NetId, PartId};
use protobench_engine_avr::{Atmega328p, parse_hex, pb, pc, pd};
use protobench_parts::{
    BipolarStepper, Card, Clock, ClockChip, Dial, Disk, Eye, Framing, GearedStepper, Glass, Hand,
    I2c, Line, Load, Moment, Mpu6050, Remote, Spi, StepDriver, Tft, TftChip, UsbSerial,
};

use crate::firmware;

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
        part: impl Engine + 'static,
        [ground, supply]: [PinId; 2],
        wires: &[(PinId, PinId)],
    ) -> EngineId {
        let part = self.bench.add(part);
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

    /// What a part takes from the supply, as a resistance.
    fn load(&mut self) -> PartId {
        let element = Element::Resistor {
            a: NodeId(0),
            b: NodeId(0),
            resistance: Ohm(1e6),
        };
        self.bench.part(element, self.supply, self.ground).unwrap()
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

/// The geared motor on pins 8 to 11, IN1 on 8.
struct Turning {
    table: Table,
    motor: EngineId,
    load: PartId,
}

impl Turning {
    fn new(code: &str) -> Self {
        let mut table = Table::new(code);
        let wires: Vec<(PinId, PinId)> =
            GearedStepper::IN.into_iter().zip((0..4).map(pb)).collect();
        let feet = [GearedStepper::GND, GearedStepper::VCC];
        let motor = table.put(GearedStepper::new(), feet, &wires);
        let load = table.load();
        Self { table, motor, load }
    }

    fn motor(&self) -> &GearedStepper {
        self.table.bench.engine(self.motor).unwrap()
    }

    /// What it takes changes with its coils, and is felt by the supply.
    fn wait(&mut self, ms: u64) {
        for _ in 0..ms {
            self.table.wait(1);
            let amperes = self.motor().amperes().max(5e-6);
            let bench = &mut self.table.bench;
            bench.set_resistance(self.load, Ohm(5.0 / amperes)).unwrap();
        }
    }
}

/// The sketch of every tutorial, with its pins in the order it asks for.
fn stepped(pins: &str, turns_a_minute: u32) -> String {
    format!(
        "#include <Stepper.h>\nStepper motor(2048, {pins});\nvoid setup() {{\n  \
         motor.setSpeed({turns_a_minute});\n  motor.step(512);\n  delay(300);\n  \
         motor.step(-256);\n}}\nvoid loop() {{}}\n"
    )
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_stepper_library_turns_the_geared_motor_and_brings_it_back() {
    // 512 steps at 341 a second.
    let mut table = Turning::new(&stepped("8, 10, 9, 11", 10));
    table.wait(1_700);
    let quarter = table.motor().degrees();
    // A tutorial says 2,048 steps to a turn, and it has some 2,038.
    assert!((quarter - 90.4).abs() < 0.5, "{quarter}°");
    let takes = table.motor().amperes();
    assert!((0.15..0.18).contains(&takes), "{takes} A");
    table.wait(1_200);
    let back = table.motor().degrees();
    assert!((back - quarter / 2.0).abs() < 0.5, "{back}°");
    assert!(table.motor().lost().abs() < 0.1);
    assert!(table.motor().fought() < Span::from_ms(10));
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_stepper_library_with_the_pins_as_printed_makes_its_coils_fight() {
    let mut table = Turning::new(&stepped("8, 9, 10, 11", 10));
    table.wait(1_500);
    // Every other step of them all.
    let fought = table.motor().fought().as_secs_f64();
    assert!((0.7..0.8).contains(&fought), "{fought} s");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn the_stepper_library_asked_for_too_much_loses_steps() {
    // 683 a second, from a standstill.
    let mut table = Turning::new(&stepped("8, 10, 9, 11", 20));
    table.wait(1_000);
    let (steps, lost) = (table.motor().steps(), table.motor().lost());
    assert!(steps < 400.0 && lost > 100.0, "{steps} taken, {lost} lost");
}

#[test]
#[ignore = "needs arduino-cli, or the container of tools/avr-tools"]
fn accel_stepper_takes_it_past_the_speed_it_starts_at() {
    let code = "#include <AccelStepper.h>\nAccelStepper motor(AccelStepper::FULL4WIRE, 8, 10, 9, \
                11);\nvoid setup() {\n  motor.setMaxSpeed(850);\n  motor.setAcceleration(800);\n  \
                motor.moveTo(2038);\n}\nvoid loop() { motor.run(); }\n";
    let mut table = Turning::new(code);
    table.wait(1_700);
    let before = table.motor().steps();
    table.wait(100);
    let speed = (table.motor().steps() - before) * 10.0;
    assert!((800.0..900.0).contains(&speed), "{speed} steps a second");
    table.wait(2_200);
    let turned = table.motor().degrees();
    assert!((turned - 360.0).abs() < 0.5, "{turned}°");
    assert!(table.motor().lost().abs() < 0.1);
}

/// A clock on the pins of the bus, A4 and A5, and its SQW on pin 2, with the
/// pull-ups its board has; and what the sketch prints.
fn ticking(chip: ClockChip, start: Option<Moment>, code: &str) -> (Table, EngineId, Line) {
    type Bus = I2c<Clock>;
    let mut table = Table::new(code);
    let wires = [(Bus::SDA, pc(4)), (Bus::SCL, pc(5)), (Bus::OWN, pd(2))];
    let clock = Bus::new("clock", Clock::new(chip, start));
    let clock = table.put(clock, [Bus::GND, Bus::VCC], &wires);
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
    let start = Moment {
        year: 2028,
        month: 2,
        day: 28,
        hour: 23,
        minute: 59,
        second: 59,
    };
    for (chip, code) in [
        (ClockChip::Ds3231, code("DS3231", "rtc.lostPower()")),
        (ClockChip::Ds1307, code("DS1307", "!rtc.isrunning()")),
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
        let now = table.bench.now();
        let clock = table.bench.engine::<I2c<Clock>>(clock).unwrap();
        assert_eq!(clock.device().shows(now).day, 29);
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
    let start = Moment {
        year: 2026,
        month: 12,
        day: 31,
        hour: 12,
        minute: 0,
        second: 10,
    };
    let (mut table, _, line) = ticking(ClockChip::Ds3231, Some(start), code);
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
    table.put(slot, [Bus::GND, Bus::VCC], &wires);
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
    table.put(sensor, [Bus::GND, Bus::VCC], &wires);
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
    table.put(eye, [Eye::GND, Eye::VCC], &[(Eye::OUT, pd(2))]);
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
        table.put(display, [Bus::GND, Bus::VCC], &wires);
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
    let wires = [(StepDriver::STEP, pd(3)), (StepDriver::DIR, pd(2))];
    let driver = StepDriver::new(Dial::new(1.5));
    let driver = table.put(driver, [StepDriver::GND, StepDriver::VDD], &wires);
    for pin in [StepDriver::SLEEP, StepDriver::RESET] {
        table.bench.connect(table.supply, driver, pin).unwrap();
    }
    let motor = table.bench.add(BipolarStepper::new());
    let twelve = table.bench.net("12 V");
    let supply = table.bench.add(Load::new(Volt(12.0), Ohm(0.05)));
    table.bench.connect(twelve, supply, Load::PIN).unwrap();
    table
        .bench
        .connect(twelve, driver, StepDriver::VMOT)
        .unwrap();
    for (from, to) in [
        (StepDriver::COIL_1, BipolarStepper::A),
        (StepDriver::COIL_2, BipolarStepper::B),
    ] {
        let ends = [0, 1].map(|n| {
            let net = table.bench.net(format!("coil {}", to[n].0));
            table.bench.connect(net, driver, from[n]).unwrap();
            table.bench.connect(net, motor, to[n]).unwrap();
            net
        });
        let coil = Element::Resistor {
            a: NodeId(0),
            b: NodeId(0),
            resistance: Ohm(BipolarStepper::COIL),
        };
        table.bench.part(coil, ends[0], ends[1]).unwrap();
    }
    table.wait(2_000);
    let motor = table.bench.engine::<BipolarStepper>(motor).unwrap();
    // Two turns, and half a turn back. The driver starts between two steps.
    let took = motor.steps();
    assert!((took - 300.5).abs() < 0.1, "{took}");
    assert!(motor.lost().abs() < 0.1);
}
