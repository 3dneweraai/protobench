// The projects one person built, photographed and wrote down one by one, in the
// folder of their repository that is for the Arduino.

import { all, button, eye, inTurn, in_place, knob, light, lights, nothing, says, SCL, SDA, see, servo, shelf, shines, speaker, turn, type, wait, wired } from "./with.mjs";

const { lists, library } = shelf();
const little = library("little-projects", "LittleArduinoProjects", "https://github.com/tardate/LittleArduinoProjects", "b4a7fbe8cf7a4861a71e30b50be0c44a281218bf", "MIT", { under: "playground" });

const not = (boards, en, pt) => ({ not: Object.fromEntries(boards.map((board) => [board, { en, pt }])) });
/// It goes straight to the ports or the timers of the chip of an Uno.
const ofAnUno = not(["mega"], "goes straight to pins that are others on the chip of a Mega", "vai direto a pinos que são outros no chip do Mega");
/// A button to ground, held up by the chip.
const low = (pin, id = "S1") => ({ parts: [{ id, kind: "button" }], nets: [[pin, `${id}.1`], [`${id}.2`, "GND"]] });
/// An LED fed from 5 V, which its pin lights when it is low.
const fromAbove = (pin) => ({ parts: [{ id: `D${pin}`, kind: "led", color: "red" }, { id: `R${pin}`, kind: "resistor", ohms: 220 }], nets: [["5V", `D${pin}.+`], [`D${pin}.-`, `R${pin}.1`], [`R${pin}.2`, `D${pin}`]] });
const SEGMENTS = ["A", "B", "C", "D", "E", "F", "G", "DP"];
/// A digit, each of its segments behind a resistor to one of these.
const digit = (from) => ({ parts: [{ id: "D1", kind: "seven_segment" }, ...SEGMENTS.map((leg) => ({ id: `R${leg}`, kind: "resistor", ohms: 220 }))],
  nets: [["GND", "D1.-"], ...SEGMENTS.flatMap((leg, n) => [[from[n], `R${leg}.1`], [`R${leg}.2`, `D1.${leg}`]])] });
/// A 74HC595, its data, its clock and its latch on these pins.
const register = (data, clock, latch, id = "U1") => ({ parts: [{ id, kind: "shift_register" }], nets: [["5V", `${id}.VCC`, `${id}.MR`], ["GND", `${id}.GND`, `${id}.OE`], [data, `${id}.DS`], [clock, `${id}.SHCP`], [latch, `${id}.STCP`]] });
const OUTPUTS = [0, 1, 2, 3, 4, 5, 6, 7].map((n) => `U1.Q${n}`);
const shown = (shows, within) => see({ D1: { shows } }, within);
const [data, clock] = [(board) => (board === "mega" ? "D51" : "D11"), (board) => (board === "mega" ? "D52" : "D13")];
/// A motor with its transistor and its diode.
const driven = (pin) => ({ parts: [{ id: "M1", kind: "motor" }, { id: "Q1", kind: "transistor" }, { id: "D1", kind: "diode" }, { id: "R1", kind: "resistor", ohms: 1e3 }],
  nets: [["5V", "M1.1", "D1.-"], ["M1.2", "D1.+", "Q1.C"], ["Q1.B", "R1.1"], ["R1.2", pin], ["Q1.E", "GND"]] });
const damp = (kind) => ({ parts: [{ id: "U1", kind }, { id: "R1", kind: "resistor", ohms: 10e3 }], nets: [["5V", "U1.VCC", "R1.1"], ["D2", "U1.DATA", "R1.2"], ["GND", "U1.GND"]] });
const duty = (pin, duty, within) => see({ [`pin ${pin}`]: { duty } }, within);
const notes = (...notes) => notes.map((hertz) => see({ B1: { sounds: `${hertz} Hz` } }));
/// The comparator of the chip: a knob on its positive input, and half of 5 V on the other.
const half = { parts: [{ id: "R1", kind: "resistor", ohms: 10e3 }, { id: "R2", kind: "resistor", ohms: 10e3 }], nets: [["5V", "R1.1"], ["D7", "R1.2", "R2.1"], ["R2.2", "GND"]] };
const comparator = not(["mega"], "asks for AIN0, which a Mega does not bring to a pin", "pede o AIN0, que o Mega não leva a nenhum pino");

little("AnalogComparator", all(knob("D6"), half, light("D8")), [says("Started."), turn("20%"), wait("200 ms"), see({ D1: "dark" }), turn("80%"), says("Triggered! ACSR=* RISING EDGE (as expected)"), see({ D1: "lit" })], comparator);
little("AppleSilicon", nothing, [see({ L: { blinks: "1 Hz" } }, "5 s")]);
little("ATmegaISPShield", lights(11, 12, 13), [...inTurn(11), see({ D11: "dark", D12: "lit" }, "500 ms"), see({ D12: "dark", D13: "lit" }, "500 ms"), see({ D13: "dark", D11: "lit" }, "500 ms")]);
little("AvrHardwarePWM/ATmega", button("D12"), [says(["Reset..", "TCCR2B : 100"]), { press: "S1", for: "30 ms" }, says("2b> Switching to Timer2 on pin 3, 11"), see({ "pin 11": { duty: "50%", frequency: "977 Hz" }, "pin 3": { duty: "75%" } })], ofAnUno);
little("Blink", nothing, [see({ L: { blinks: "1.43 Hz" } }, "5 s")]);
little("ClassicNokia", speaker("D6"), [wait("1 s"), ...notes(1319, 1175, 740, 831)]);
for (const name of ["ShiftDrive", "ShiftDriveModule"]) little(`LED7Segment/${name}`, all(register("D3", "D5", "D4"), digit(OUTPUTS)), [1, 3, 5, 7, 9].map((n) => shown(n, "1200 ms")));
little("LED7Segment/ShiftDriveSPI", (board) => all(register(data(board), clock(board), "D4"), digit(OUTPUTS)), [1, 3, 5, 7, 9].map((n) => shown(n, "1200 ms")));
little("LED7Segment/DirectDrive", digit([2, 3, 4, 5, 6, 7, 8, 9].map((n) => `D${n}`)), [says("digit:9"), ...[9, 8, 7, 6, 5, 4, 3, 2, 1, 0].map((n) => shown(n, "1100 ms"))]);
little("LED7Segment/CombinationalLogicDriver", lights(2, 3, 4, 5), [see({ D5: "lit", D4: "dark" }), see({ D4: "lit", D5: "dark" }), see({ D3: "lit", D4: "dark" }), see({ D2: "lit", D3: "dark" }, "3 s")],
  in_place("an LED on each of its four lines in the place of the logic chips and the digit they drive", "um LED em cada uma das quatro linhas no lugar dos chips de lógica e do dígito que eles acionam"));
little("LedChaser", lights(2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13), inTurn(2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13));
little("LedCurrentControl", all(knob("A0"), light("D6")), [duty(6, "73%"), turn("100%"), duty(6, "above 99%"), turn("0%"), duty(6, "47%")]);
little("LEDx16Module", (board) => all(register(data(board), clock(board), "D4"), register("U1.Q7S", clock(board), "D4", "U2")),
  [see({ U1: { outputs: "1111 1111" }, U2: { outputs: "1111 1111" } }), see({ U1: { outputs: "1111 0000" }, U2: { outputs: "1111 0000" } }), see({ U1: { outputs: "0000 1111" } }), see({ U1: { outputs: "1010 1010" }, U2: { outputs: "1010 1010" } }, "4 s"), see({ U1: { outputs: "1111 1110" }, U2: { outputs: "1111 1111" } }, "4 s"), see({ U1: { outputs: "1111 1111" }, U2: { outputs: "0111 1111" } }, "2 s")],
  in_place("the two 74HC595 of the module, read at their outputs, without its sixteen LEDs", "os dois 74HC595 do módulo, lidos nas saídas, sem os dezesseis LEDs"));
little("LightOrNot", all(eye("A0"), light("D2")), [shines("45%"), says("<300 to 450>"), see({ D1: { blinks: "1.1 to 1.7 Hz" } }, "5 s"), shines("100%"), says("<700 to 1000>", "3 s")]);
little("MakerUno", all(low("D2"), speaker("D8"), ...[3, 4, 5, 6, 7, 9, 10, 11, 12, 13].map((pin) => light(`D${pin}`, `D${pin}`))),
  [see({ D3: "lit", B1: { sounds: "131 Hz" } }), see({ D4: "lit", D3: "dark" }), see({ D5: "lit" }), see({ D6: "lit", B1: { sounds: "175 Hz" } }), { press: "S1", for: "20 ms" }, see({ D5: "lit", D6: "dark" }), see({ D4: "lit" })]);
little("MotorControlPWM", driven("D3"), [says("Pulse: 64"), duty(3, "25%"), says("Pulse: 128", "5 s"), duty(3, "50%"), see({ M1: "turning" }), says("Pulse: 240", "8 s"), see({ "pin 3": "low" }, "2 s"), says("Pulse: 64")]);
little("MPU6050/AccelGyroTest", wired("mpu6050"), [says(["Accelerometer x,y,z: 0, 0, 16384", "Gyroscope x,y,z: 0, 0, 0", "Temperature: <24.9 to 25.1>"]), { set: "U1", roll: 90 }, says("Accelerometer x,y,z: 0, 16384, 0")]);
little("DHT11/Basics", damp("dht11"), [says(["Read sensor: OK", "Humidity (%): 50.00", "Temperature (°C): 24.00"], "5 s"), { set: "U1", celsius: 31 }, says("Temperature (°C): 31.00", "5 s")]);
little("DHT11/Tester", damp("dht11"), [says(["DHT11 test!", "Humidity: 50.00%\tTemperature: 24.00˚C 75.20˚F\tHeat index: *"], "5 s")]);
little("DHT11/UnifiedSensorTest", damp("dht11"), [says(["Unique ID:   -1", "Resolution:  *%", "Humidity: 50.00%\tTemperature: 24.00˚C Heat index: *"], "5 s")]);
little("DHT21/Tester", damp("dht22"), [says(["AM2301 test!", "Humidity: 50.00%\tTemperature: 24.00˚C 75.20˚F\tHeat index: *"], "5 s")],
  in_place("a DHT22 in the place of the AM2301, which speaks as it does", "um DHT22 no lugar do AM2301, que fala como ele"));
little("DigitalInputWithAnalogPins", all(button("A5"), ...[0, 1, 2, 3, 4].map((n) => light(`A${n}`, `D${n}`))), [see({ D4: "lit" }), see({ D3: "lit", D4: "dark" }), { press: "S1" }, see({ D0: "lit" }, "3 s"), see({ D1: "lit", D0: "dark" }), see({ D2: "lit" }), see({ D3: "lit" }), see({ D4: "lit" })],
  not(["mega"], "counts on the analog pins being 14 to 18 too, as on an Uno", "conta com os pinos analógicos serem também o 14 ao 18, como no Uno"));
little("ElectretTrigger", all(knob("A0"), speaker("D3")), [see({ B1: "silent" }), wait("200 ms"), see({ B1: "silent" }), turn("10%"), see({ B1: { sounds: "523 Hz" } }, "2 s"), turn("50%"), see({ B1: "silent" }, "2 s"), wait("200 ms"), see({ B1: "silent" })],
  in_place("a knob in the place of the microphone and its amplifier", "um botão de girar no lugar do microfone e do amplificador"));
little("FastAnalogRead", knob("A0"), [says(["Initial ADC Settings: ADMUX = 0b0, ADCSRA = 0b10000111, ADCSRB = 0b0", "Duration = <11000 to 11600>us", "Read = <505 to 518>, min = <505 to 518>, max = <505 to 518>", "Duration = <1300 to 2200>us", "Read = <500 to 522>, min = *"])]);
little("I2CScanner", (board) => all(wired("lcd")(board), wired("ds1307", "U2")(board)), [says(["Scanning I2C addresses 0x1 to 0x7F...", "I2C device found at address 0x27", "I2C device found at address 0x68", "Done"])]);
little("Internals", nothing, [says(["A Rundown of the Board Internals", "Signature: 0x1E 0x95 0x0F *", "Processor: ATmega328P", "Clock speed: 16 MHz", "  Low:  11111111", "0: (pin:14)", "EEPROM memory: 1024 bytes"], "5 s")]);
little("JarabeTapatio", speaker("D6"), [wait("1 s"), ...notes(880, 831, 880, 740)]);
little("KeyboardMatrixModule/KeyMatrixInput", { parts: [{ id: "KP1", kind: "keypad" }], nets: [1, 2, 3, 4].flatMap((n) => [[`D${n + 1}`, `KP1.R${n}`], [`D${n + 5}`, `KP1.C${n}`]]) },
  [says("Scanning for key presses.."), { press: "KP1", key: "1" }, says("Key pressed: K1"), { release: "KP1", key: "1" }, { press: "KP1", key: "5" }, says("Key pressed: K6"), { release: "KP1", key: "5" }, { press: "KP1", key: "D" }, says("Key pressed: K16")]);
little("KeyboardMatrixModule/LedControl", all(...[2, 3, 4, 5, 6, 7, 8, 9].map(fromAbove)), [2, 3, 4, 5, 6, 7, 8, 9].map((pin) => see({ [`D${pin}`]: "lit", ...(pin > 2 && { [`D${pin - 1}`]: "dark" }) }, "600 ms")));
little("PiezoVibrationDetector", { ...half, generators: [{ wave: "square", hertz: 2, duty: 0.1, to: ["D6"] }] }, [says("Started."), says("Current BPM: <119 to 121>, ms per beat: <499 to 501>", "8 s")],
  { ...comparator, ...in_place("a generator of two beats a second in the place of the piezo", "um gerador de duas batidas por segundo no lugar do piezo") });
little("Popcorn", speaker("D6"), [wait("1 s"), ...notes(262, 233, 262, 196)]);
little("PrecisionTimer", low("D2"), [says("* press the button to start and stop a timing operation"), wait("300 ms"), { press: "S1", for: "100 ms" }, wait("2 s"), { press: "S1", for: "100 ms" },
  says(["Timing started .. timing ended.", "Results:", "millis: <2098 to 2102>ms", "micros: *us, <2098 to 2102>*ms", "microTimer2: *us, <2098 to 2102>*ms"])]);
little("PushbuttonLED", all(button("D2"), light("D11")), [says("ledStatus: 0, buttonStatus: 0, buttonState: 0"), { press: "S1", for: "100 ms" }, see({ D1: "lit" }), says("ledStatus: 1, buttonStatus: 0, buttonState: 0"), { press: "S1", for: "100 ms" }, see({ D1: "dark" })]);
little("RGBLedModule", { parts: [{ id: "D1", kind: "rgb_led" }, ...["R", "G", "B"].map((leg) => ({ id: `R${leg}`, kind: "resistor", ohms: 220 }))], nets: [["GND", "D1.-"], ...["R", "G", "B"].flatMap((leg, n) => [[`D${9 + n}`, `R${leg}.1`], [`R${leg}.2`, `D1.${leg}`]])] },
  [see({ D1: { color: "red" } }), duty(9, "above 90%"), see({ D1: { color: "green" } }, "2 s"), duty(10, "above 90%"), see({ D1: { color: "blue" } }, "2 s"), duty(11, "above 90%"), see({ "pin 9": { duty: "63%" }, "pin 11": { duty: "63%" } }, "5 s")]);
/// A rotary encoder that turns to the right when its clicks go up, and a light for each side.
const dial = all({ parts: [{ id: "S1", kind: "encoder" }], nets: [["5V", "S1.+"], ["GND", "S1.GND"], ["D2", "S1.DT"], ["D3", "S1.CLK"]] }, light("D5", "D5"), light("D6", "D6"));
/// So many counts a click, from where it begins.
const clicks = (each, from = 0) => [says(`CURRENT encoder_position: ${from}, *`), { set: "S1", position: 3, over: "300 ms" }, says(`CURRENT encoder_position: ${from + 3 * each}, delta: 1, direction: right`), see({ D5: "lit", D6: "dark" }),
  { set: "S1", position: 1, over: "300 ms" }, says(`CURRENT encoder_position: ${from + each}, delta: -1, direction: left`), see({ D5: "dark", D6: "lit" })];
little("RotaryEncoderMethods/FallingEdgeDirectPortAccessISR", dial, clicks(1), ofAnUno);
little("RotaryEncoderMethods/FallingEdgeISR", dial, clicks(1));
little("RotaryEncoderMethods/OnChangeDirectPortAccessISR", dial, clicks(2), ofAnUno);
little("RotaryEncoderMethods/OnChangeISR", dial, clicks(2));
little("RotaryEncoderMethods/Polling", dial, clicks(1, 1));
little("SerialControl", nothing, [says("SerialControl ready"), type("t"), says("LED on pin 13: turning LED ON"), see({ L: "lit" }), type("t"), see({ L: "dark" }), type("i"), says(["Random Integer:", "<0 to 127>"]), type("s5"), says("Random String with length=5:"), type("d"), says(["CPU Frequency: 16 MHz", "13: (internal LED)*"])]);
little("Shifty", register("D8", "D11", "D10"), ["0000 0001", "0000 0010", "0000 0100", "0000 1000", "0001 0000", "0010 0000", "0100 0000", "1000 0000"].map((outputs) => see({ U1: { outputs } })),
  in_place("its 74HC595 read at the outputs, without the eight LEDs", "o 74HC595 lido nas saídas, sem os oito LEDs"));
little("SolenoidControl", light("D6"), [see({ D1: { blinks: "0.4 Hz" } }, "10 s")], in_place("an LED in the place of the solenoid and its transistor", "um LED no lugar do solenoide e do transistor dele"));
little("StereoLightTrigger", all(eye("D2", "E1"), eye("D3", "E2"), light("D7", "D7"), light("D8", "D8")), [shines("0%", "E1"), shines("0%", "E2"), wait("300 ms"), see({ D7: "dark", D8: "dark" }), shines("100%", "E1"), see({ D7: "lit", D8: "dark" }, "250 ms"), see({ D7: "dark" }, "250 ms"), shines("100%", "E2"), see({ D8: "lit", D7: "dark" }, "250 ms")]);
little("SwitchInputs", all(button("D2"), { parts: [{ id: "S2", kind: "button" }, { id: "R9", kind: "resistor", ohms: 10e3 }], nets: [["5V", "R9.1"], ["D4", "R9.2", "S2.1"], ["S2.2", "GND"]] }, low("D6", "S3"), light("D3", "D3"), light("D5", "D5"), light("D7", "D7")),
  [see({ D3: "dark", D5: "lit", D7: "lit" }), { press: "S1" }, { press: "S2" }, { press: "S3" }, see({ D3: "lit", D5: "dark", D7: "dark" })]);
little("tin_counter", all({ parts: [{ id: "U1", kind: "distance_sensor", cm: 30 }], nets: [["5V", "U1.VCC"], ["GND", "U1.GND"], ["D13", "U1.TRIG"], ["D12", "U1.ECHO"]] }, knob("A0"), light("D11", "D11", "green"), light("D10", "D10"), speaker("D9")),
  [see({ D11: "lit", D10: "dark" }, "3 s"), { set: "U1", cm: 8 }, says(["1", "<505 to 518>", "2"], "4 s"), turn("0%"), see({ D10: "lit" }, "3 s"), see({ B1: { sounds: "490 Hz" } }, "2 s")]);
little("UsingTemplates", nothing, [says(["10101011110011010000000100100011", "100010101000101"]), see({ L: "lit" }, "3 s")]);
little("VariableFrequencyRunwayLEDs", light("D10"), [duty(10, "2%"), duty(10, "10%", "6 s"), duty(10, "61%", "6 s"), duty(10, "above 99%", "6 s")], in_place("one LED in the place of the row of them and the timer chip that runs it", "um LED no lugar da fileira deles e do chip temporizador que a aciona"));
little("VariableLED", all(knob("A0"), light("D9")), [says("Sensor: <505 to 518>, LED: <125 to 130>"), duty(9, "50%"), turn("80%"), duty(9, "80%")]);
little("VoltageSelfMeasurement", nothing, [says(["10 seconds to measure the actual 1.1V voltage reference in the AREF pin..", "If that was not exactly 1.1V, modify VBG_REF accordingly.", "<4700 to 5100>"], "13 s")]);

/// The pump of its author: four stages of a diode and a capacitor, pushed by two pins in turn.
const stage = (n, from, pushed) => ({ parts: [{ id: `D${n}`, kind: "diode" }, { id: `C${n}`, kind: "capacitor", farads: 220e-9 }], nets: [[from, `D${n}.+`], [`D${n}.-`, `C${n}.1`], [`C${n}.2`, pushed]] });
little("DicksonChargePump", all(stage(1, "5V", "D3"), stage(2, "D1.-", "D11"), stage(3, "D2.-", "D3"), stage(4, "D3.-", "D11"), { parts: [{ id: "D5", kind: "diode" }, { id: "C5", kind: "capacitor", farads: 1e-6 }, { id: "R1", kind: "resistor", ohms: 10e3 }], nets: [["D4.-", "D5.+"], ["D5.-", "C5.1", "R1.1"], ["GND", "C5.2", "R1.2"]] }),
  [see({ C5: { voltage: "above 11 V" } }, "4 s"), see({ C5: { voltage: "below 5 V" } }, "3 s")], { ...ofAnUno, ...in_place("nothing for its zener of 12 V, so that it goes above that", "nada no lugar do zener de 12 V, e por isso passa disso") });

/// The pedals of its shield: the guitar on A0, two pins that make one sound, and a pedal to step on.
const pedal = all(knob("A0"), low("D12"), low("D2", "S2"), low("A5", "S3"), low("A4", "S4"));
const plays = (name, ...sees) => little(`pedalShieldUno/examples/pedalshield_uno_${name}`, pedal, sees, { ...ofAnUno, ...in_place("a knob in the place of the guitar, and the two pins of the sound read as they are", "um botão de girar no lugar da guitarra, e os dois pinos do som lidos como são") });
const stepped = [see({ L: "lit" }), { press: "S1" }, see({ L: "dark" }), { release: "S1" }];
const through = [duty(9, "50%"), turn("25%"), duty(9, "25%"), turn("80%"), duty(9, "80%")];
plays("clean", ...stepped, ...through);
plays("bit_crusher", ...stepped, ...through);
plays("daft_punk_octaver", ...stepped, ...through);
plays("tremolo", ...stepped, ...through);
plays("booster", ...stepped, turn("0%"), duty(9, "35%"), turn("100%"), duty(9, "65%"));
plays("distortion", ...stepped, turn("25%"), duty(9, "25%"), turn("100%"), duty(9, "59%"));
plays("fuzz", ...stepped, turn("53%"), duty(9, "53%"), turn("25%"), duty(9, "below 2%"));
plays("delay", ...stepped);
plays("monitor", turn("75%"), says([" guitar signal: <16000 to 16800>", " push-button_1: 1", " push-button_2: 1", " toggle switch: 1", " foot-switch  : 1"]));
plays("signal_generator", ...stepped, see({ "pin 9": { duty: "above 90%" } }), see({ "pin 9": { duty: "below 10%" } }));
plays("metronome", see({ L: "lit" }), see({ L: "dark" }));

const of = (names, en, pt) => { for (const name of names) little.lacks(name, en, pt); };
const its = (library) => [`its library, ${library}, is not among those of the bench`, `a biblioteca dele, ${library}, não está entre as da bancada`];
const less = (part, peça = part) => [`the bench has no ${part}`, `a bancada não tem ${peça}`];
of(["BlinkPrecision", "ElectretADC", "LED7Segment/CD4026BucketBrigade", "LED7Segment/CD4026Drive", "Led4Digit7Segment/DoubleShift", "Led4Digit7Segment/DoubleShiftWithFETs", "Led4Digit7Segment/SingleShift", "LEDCubes/Mini4", "LedTemperatureDisplay", "MonostablePulseExtender", "OLED/ArdWinVaders", "PlotNValues", "RelayControlTest", "RelayModuleTest", "RgbOhmMeter", "LedPanelDisplay72R02", "AD9833/BasicDemoCycle"], ...its("FlexiTimer2"));
of(["CurrentSensorModule", "VoltageSensorModule", "TemperatureLoggerTypeK", "Lcd5110/JuliansU8glibDemo", "VL53L0X/LaserTapeMeasure"], ...its("U8glib"));
of(["RotaryEncoderMethods/RotaryISR", "RotaryEncoderMethods/RotaryPolling", "RotaryEncoderModule", "move-nums"], ...its("Rotary"));
of(["AudioDSP/Boost", "AudioDSP/Crunch", "AudioDSP/Distortion", "AudioDSP/SuperCrunch", ...["bit_crusher", "booster", "clean", "daft_punk_octaver", "delay", "distortion", "fuzz", "metronome", "monitor", "signal_generator", "tremelo"].map((name) => `pedalShieldUno/AudioDSP/${name}`)], ...its("AudioDspDriver"));
of(["AS3935", "GpsBasics/GpsBasics", "Lcd5110/AdafruitHardwareSPI", "Lcd5110/AdafruitSoftwareSPI", "Lcd5110/DIYShield", "nRF24/Scanner"], ...its("Adafruit_PCD8544"));
of(["RFID/CardCounter", "RFID/Concentration", "RFID/DeviceDumper"], ...its("MFRC522"));
of(["DataLogging/VoltageToAdafruitIO", "HeartQuotes", "NTP/NtpClientDemo"], ...its("Ethernet"));
of(["LED7Segment/MAX7219/LedControlDemo", "LED8x8/LedControlDemo"], ...its("LedControl"));
for (const [name, library] of [["Audio/SimpleSamplePlayer", "PCM"], ["CapacitiveTouchOrgan", "Adafruit_MPR121"], ["DS3231RTC/TimeDemo", "DS3232RTC"], ["KeyboardMatrixModule/SwitchInterrupts", "EnableInterrupt"], ["nRF24/PingPong", "RF24"], ["TFT/Color128x128/ArduinoTFTDemo", "TFT"], ["TFT/Color128x128/TFT_ILI9163C_Demo", "TFT_ILI9163C"],
  ["ThermalPrinter/QR701Basics", "Adafruit_Thermal"], ["UsingTextFinder", "TextFinder"], ["VL53L0X/TheToneRanger", "Adafruit_VL53L0X"], ["WaterQualityMonitor", "DallasTemperature"]]) little.lacks(name, ...its(library));
of(["BetterWithBacon", "HitTheLights", "RangeFinder"], "the bench has no LCD wired by its sixteen pins, only by I²C", "a bancada não tem LCD ligado pelos dezesseis pinos, só por I²C");
of(["2d6", "LED7Segment/TM1638/RawDrive"], ...less("TM1638", "o TM1638"));
of(["LED7Segment/MAX7219/RawDrive", "LED8x8/MaxRawDemo"], ...less("MAX7219", "o MAX7219"));
of(["CounterModule", "MultiSlaveSPI", "RingCounterController"], ...less("CD4017", "o CD4017"));
of(["ChainBlocks", "XYplotter/tree"], ...less("digital potentiometer", "potenciômetro digital"));
of(["OLED/SSD1306BareBack", "OLED/SSD1306WithAdaFruitLibraries"], ...less("OLED wired by SPI", "OLED ligado por SPI"));
of(["OLED/SSD1306BareBackI2C", "OLED/SSD1306_u8g2/DemoU8g2", "OLED/SSD1306_u8g2/DemoU8x8"], ...less("OLED of 128 × 32", "OLED de 128 × 32"));
of(["IR/Dumper", "IR/TestIR"], ...less("infrared receiver", "receptor de infravermelho"));
of(["LCD/I2CAdapter"], "asks for an LCD at the address 0x3F, and the one of the bench is at 0x27", "pede um LCD no endereço 0x3F, e o da bancada está no 0x27");
of(["EEPROM/AT24C02/BasicReadWrite"], ...less("AT24C02, a memory", "a memória AT24C02"));
of(["EEPROM/AT28C16/PEProgrammer"], ...less("AT28C16, a memory", "a memória AT28C16"));
of(["Lcd5110/BareBack"], ...less("display of a Nokia 5110", "o visor de um Nokia 5110"));
of(["LevelIndicatorLM3915"], ...less("LM3915", "o LM3915"));
of(["Power/MultiVoltageGPIO"], ...less("P-channel MOSFET", "MOSFET de canal P"));
of(["R2RDAC"], "has a ladder of resistors for sixteen bits, not tried here yet", "tem uma escada de resistores para dezesseis bits, ainda não experimentada aqui");
of(["ThermalPrinter/Lucky4DOracle"], ...less("thermal printer", "impressora térmica"));
for (const name of ["ATtiny/AnalogComparator", "ATtiny/At8MHz", "ATtiny/FlickeringFireEffect", "ATtiny/HardwareInterrupt", "ATtiny/PinChangeInterrupts", "ATtiny/PwmMotorControl", "ATtiny/SleepMode", "ATtiny/SoftwarePWM", "ATtiny/SSD1306/BasicDemo", "ATtiny/TinyBlink", "ATtiny/TotalSleep", "AvrHardwarePWM/ATtiny"]) little.not(name, "is for another chip, an ATtiny", "é para outro chip, um ATtiny");

export default lists;
