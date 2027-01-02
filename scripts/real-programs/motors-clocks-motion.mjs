// The examples of the libraries of stepper motors, of clocks and of motion.

import { all, in_place, knob, nothing, says, SCL, SDA, see, shelf, turn, wait, wired } from "./with.mjs";

const { lists, library } = shelf();

/// A 28BYJ-48 with its driver, on the pins in the order the libraries ask for
/// them: one end and then the other of each coil.
const geared = (pins, id = "M1") => ({
  parts: [{ id, kind: "stepper" }],
  nets: [["5V", `${id}.VCC`], ["GND", `${id}.GND`], ...[1, 3, 2, 4].map((leg, n) => [`D${pins[n]}`, `${id}.IN${leg}`])],
});
/// Where so many steps take its shaft: 32 to a turn of the motor, and 63.68 of
/// those to one of the shaft.
const at = (steps, slack = 2) => ({ angle: `${((steps * 360) / 32 / (25792 / 405)).toFixed(1)}° ± ${slack}` });
const arrives = (steps, within, slack) => see({ M1: at(steps, slack) }, within);

const stepper = library("stepper", "Stepper", "https://github.com/arduino-libraries/Stepper", "cee62bb4de4519f05b68f2a5732cd20e2f324568", "LGPL-2.1");
const four = geared([8, 9, 10, 11]);
// 50 steps in a second, as many as the reading.
stepper("MotorKnob", all(knob("A0"), four), [arrives(512, "12 s"), turn("25%"), arrives(256, "7 s"), turn("0%"), arrives(0, "7 s")]);
stepper("stepper_oneRevolution", four, [says("clockwise"), arrives(200, "1500 ms", 1), says("counterclockwise"), arrives(0, "1500 ms", 1), says("clockwise"), arrives(200, "2 s", 1)]);
stepper("stepper_oneStepAtATime", four, [says("steps:0"), says("steps:10", "6 s"), arrives(11, "400 ms", 0.2), says("steps:20", "6 s"), arrives(21, "400 ms", 0.2)]);
stepper("stepper_speedControl", all(knob("A0"), four), [see({ M1: { angle: "above 29°" } }, "1500 ms"), turn("100%"), see({ M1: { angle: "above 140°" } }, "2200 ms"), turn("0%"), wait("100 ms")]);

const accel = library("accelstepper", "AccelStepper", "https://github.com/waspinator/AccelStepper", "1255ab56820746137aba3d5d788f5d0b9baf6d4a", "GPL-3.0", { end: "pde" });
const two = geared([2, 3, 4, 5]);
const shield = ["asks for the library AFMotor, of a shield the bench has not", "pede a biblioteca AFMotor, de um shield que a bancada não tem"];
accel.lacks("AFMotor_ConstantSpeed", ...shield);
accel.lacks("AFMotor_MultiStepper", ...shield);
accel("Blocking", two, [arrives(500, "5 s"), arrives(100, "5 s"), arrives(120, "2 s", 1), arrives(0, "3 s")]);
accel("Bounce", two, [arrives(500, "12 s"), arrives(0, "9 s"), arrives(-500, "9 s")]);
accel("ConstantSpeed", two, [wait("1 s"), arrives(50, "100 ms"), wait("3 s"), arrives(203, "100 ms")]);
/// A NEMA 17 with its A4988, and the supply both motors share.
const driven = (step, dir, n) => ({
  parts: [{ id: `U${n}`, kind: "a4988" }, { id: `M${n}`, kind: "nema17" }, { id: `C${n}`, kind: "electrolytic", farads: 1e-4 }],
  nets: [[`D${step}`, `U${n}.STEP`], [`D${dir}`, `U${n}.DIR`], [`U${n}.RESET`, `U${n}.SLEEP`], ["5V", `U${n}.VDD`], ["GND", `U${n}.9`, `U${n}.15`, `C${n}.-`], ["PS1.+", `U${n}.VMOT`, `C${n}.+`],
    [`U${n}.1A`, `M${n}.A+`], [`U${n}.1B`, `M${n}.A-`], [`U${n}.2A`, `M${n}.B+`], [`U${n}.2B`, `M${n}.B-`]],
});
const strong = { parts: [{ id: "PS1", kind: "supply", volts: 12 }], nets: [["GND", "PS1.-"]] };
const half = (one, other, within) => see({ M1: { angle: `${one}° ± 3` }, M2: { angle: `${other}° ± 3` } }, within);
accel("DualMotorShield", all(strong, driven(2, 3, 1), driven(6, 7, 2)), [half(180, 149, "2 s"), see({ M2: { angle: "180° ± 3" } }, "2 s"), see({ M1: { angle: "-180° ± 3" } }, "3 s"), see({ M2: { angle: "-180° ± 3" } }, "4 s")]);
accel.lacks("MotorShield", "asks for the motor shield of Adafruit, with a motor of three wires", "pede o shield de motores da Adafruit, com um motor de três fios");
accel("MultipleSteppers", all(two, geared([6, 7, 8, 9], "M2")), [arrives(24, "2 s", 0.5), arrives(-24, "2 s", 0.5), see({ M2: { angle: "above 100°" } }, "4 s")],
  in_place("two of its three motors: the third has two wires only", "dois dos três motores: o terceiro é de dois fios só"));
accel("MultiStepper", all(two, geared([8, 9, 10, 11], "M2")), [see({ M1: at(1000), M2: at(50, 1) }, "12 s"), see({ M1: at(-100), M2: at(100, 1) }, "14 s")]);
// It is going too fast to stop at 300, and comes back.
accel("Overshoot", two, [arrives(300, "4 s"), arrives(412, "3 s"), arrives(0, "7 s")]);
accel("ProportionalControl", all(knob("A0"), two), [arrives(512, "6 s"), turn("25%"), arrives(256, "4 s")]);
accel("Quickstop", two, [arrives(412, "6 s"), arrives(0, "7 s"), arrives(-112, "3 s")]);
// The chance of the chip is the same each time it is turned on: to 7, and to 114 at 11 steps a second.
accel("Random", two, [arrives(7, "3 s", 0.5), arrives(114, "12 s", 0.5)]);

const rtc = library("rtclib", "RTClib", "https://github.com/adafruit/RTClib", "5298434167b770c4602661d682e3b340d565073f", "MIT");
const [old, good] = [wired("ds1307"), wired("ds3231")];
/// The same clock, with its output on a pin.
const ticks = (clock, pin) => (board) => { const { parts, nets } = clock(board); return { parts, nets: [...nets, [pin, "U1.SQW"]] }; };
const today = ["2027/1/1 (Friday) 8:30:<0 to 2>", " since midnight 1/1/1970 = <1798792200 to 1798792202>s = 20819d", " now + 7d + 12h + 30m + 6s: 2027/1/8 21:0:<6 to 8>"];
rtc.not("customWire_DS3231onSAMD21", "is for another chip, the SAMD21", "é para outro chip, o SAMD21");
rtc("datecalc", nothing, [says(["dt0 2000/1/1 0:0:0 = 946684800s / 10957d since 1970", "dt7.5 2009/12/27 1:0:0 = 1261875600s / 14605d since 1970", "dt6-dt5 303 days 0 hours 0 minutes 0 seconds (26179200 total seconds)", "dt10-dt6 0 days 0 hours 42 minutes 42 seconds (2562 total seconds)"])]);
rtc("ds1307", old, [says(today), says("2027/1/1 (Friday) 8:30:<3 to 5>", "4 s")]);
rtc("ds1307nvram", old, [says(["Current NVRAM values:", "Address 0x5 = 0x*", "Writing NVRAM values.", "Reading NVRAM values:", "FE", "ED", "BE", "EF", "1", "2"])]);
// Turned on for the first time, its two bits of the rate are set: a mode the library has no name for.
rtc("ds1307SqwPin", old, [says(["Sqw Pin Mode: UNKNOWN", "Sqw Pin Mode: OFF"]), says(["Sqw Pin Mode: ON", "Sqw Pin Mode: 1Hz", "Sqw Pin Mode: 4.096kHz", "Sqw Pin Mode: 8.192kHz", "Sqw Pin Mode: 32.768kHz"], "26 s")]);
rtc("DS3231_alarm", ticks(good, "D2"), [says(["Alarm will happen in 10 seconds!", "08:30:0* [Alarm1: 01 08:30:10, Mode: Second] SQW: 1 Fired: 0"]),
  says(["Alarm occured!", "SQW: 0 Fired: 1 - Alarm cleared", "SQW: 1 Fired: 0"], "15 s")]);
rtc("ds3231", good, [says([...today, "Temperature: 25.00 C"]), { set: "U1", celsius: 31 }, wait("64 s"), says("Temperature: 31.00 C", "5 s")]);
const less = (chip) => [`the bench has no ${chip}`, `a bancada não tem o ${chip}`];
for (const name of ["interrupts1Hz", "pcf8523Countdown", "pcf8523"]) rtc.lacks(name, ...less("PCF8523"));
for (const name of ["pcf8563_interrupt", "pcf8563"]) rtc.lacks(name, ...less("PCF8563"));
rtc("softrtc", nothing, [says(["<2026 to 2099>/<1 to 12>/<1 to 31> <0 to 23>:<0 to 59>:<0 to 59>", " seconds since 1970: <number>", " now + 7d + 30s: 20*"])]);
rtc("timestamp", old, [says(["DateTime::TIMESTAMP_FULL:\t2027-01-01T08:30:0*", "DateTime::TIMESTAMP_DATE:\t2027-01-01", "DateTime::TIMESTAMP_TIME:\t08:30:0*"])]);
rtc("toString", old, [says(["08:30", "270101-08:30:0*", "Today is Fri, Jan 01 2027", "01-01-2027"])]);

const mpu = library("mpu6050", "Adafruit MPU6050", "https://github.com/adafruit/Adafruit_MPU6050", "502a7caccda630a151dfb03ecbdd4b8452809ef7", "BSD-3-Clause");
const motion = wired("mpu6050");
const G = "<9.7 to 9.9>", still = "<-0.1 to 0.1>";
const onItsSide = { set: "U1", roll: 90 };
mpu("basic_readings", motion, [says(["Adafruit MPU6050 test!", "MPU6050 Found!", "Accelerometer range set to: +-8G", "Gyro range set to: +- 500 deg/s", "Filter bandwidth set to: 21 Hz",
  `Acceleration X: ${still}, Y: ${still}, Z: ${G} m/s^2`, `Rotation X: ${still}, Y: ${still}, Z: ${still} rad/s`, "Temperature: <24.5 to 25.5> degC"]), onItsSide, says(`Acceleration X: ${still}, Y: ${G}, Z: ${still} m/s^2`)]);
// It only tells of it once it is moved.
mpu("motion_detection", motion, [says("MPU6050 Found!"), wait("500 ms"), see({ serial: { "does not print": "AccelX" } }), { set: "U1", push_x: 1 }, says(`AccelX:${G},AccelY:${still},AccelZ:${G}, *`)]);
mpu("MPU6050_oled", (board) => all(motion(board), wired("oled", "U2")(board)), [says("Found a MPU-6050 sensor"), see({ U2: { dots: "above 300" } })], { gap: { all: { en: "the bench has no OLED of 128 × 32", pt: "a bancada não tem OLED de 128 × 32" } } });
mpu("mpu6050_unifiedsensors", motion, [says(["MPU6050 Found!", "Sensor:*MPU6050_T", "Sensor:*MPU6050_A", "Sensor:*MPU6050_G", "\t\tTemperature <24.5 to 25.5> deg C", `\t\tAccel X: ${still} \tY: ${still} \tZ: ${G} m/s^2 `])]);
mpu("plotter", motion, [says(`AccelX:${still},AccelY:${still},AccelZ:${G}, GyroX:*`), onItsSide, says(`AccelX:${still},AccelY:${G},AccelZ:${still}, GyroX:*`)]);
// Asleep, it goes on telling the last it measured.
mpu("sleep_demo", motion, [says(`${still},${still},${G}`), onItsSide, says(`${still},${G},${still}`), wait("7 s"), { set: "U1", roll: 0 }, wait("200 ms"), says(`${still},${G},${still}`), says(`${still},${still},${G}`, "4 s")],
  { gap: { all: { en: "asks the sensor to sleep and wake by itself, which it does from the next version of the parts on", pt: "pede para o sensor dormir e acordar sozinho, o que ele faz a partir da próxima versão das peças" } } });

export default lists;
