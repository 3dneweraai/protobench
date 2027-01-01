// Every example that comes with the Arduino IDE, the built-in ones, and not
// only those that go well. They are in the public domain (CC0-1.0).
// https://docs.arduino.cc/built-in-examples/ has the circuit of each.

const programs = [];
/// One of them: the circuit it expects, and what is seen when it works.
const ide = (path, circuit, sees, more = {}) => {
  const name = path.split("/").at(-1);
  programs.push({ id: name, path: `examples/${path}/${name}.ino`, circuit, sees, ...more });
};
/// One that is counted and not tried, for the bench has not what it is about.
const lacks = (path, en, pt) => ide(path, null, null, { gap: { all: { en, pt } } });

// What a circuit is made of.
const all = (...some) => ({ parts: some.flatMap((one) => one.parts), nets: some.flatMap((one) => one.nets) });
const nothing = { parts: [], nets: [] };
const knob = (pin, id = "P1", ends = ["GND", "5V"]) => ({
  parts: [{ id, kind: "potentiometer", turn: 0.5 }],
  nets: [[ends[0], `${id}.1`], [pin, `${id}.OUT`], [ends[1], `${id}.2`]],
});
const light = (pin, id = "D1", color = "red") => ({
  parts: [{ id, kind: "led", color }, { id: `R${id}`, kind: "resistor", ohms: 220 }],
  nets: [[pin, `R${id}.1`], [`R${id}.2`, `${id}.+`], [`${id}.-`, "GND"]],
});
const lights = (...pins) => all(...pins.map((pin) => light(`D${pin}`, `D${pin}`)));
/// A button to 5 V, and 10 kΩ that hold the pin low.
const button = (pin, id = "S1", kind = "button") => ({
  parts: [{ id, kind }, { id: `R${id}`, kind: "resistor", ohms: 10e3 }],
  nets: [["5V", `${id}.1`], [pin, `${id}.2`, `R${id}.1`], [`R${id}.2`, "GND"]],
});
/// A light sensor to 5 V, and 10 kΩ to ground.
const eye = (pin, id = "E1", ohms = 10e3) => ({
  parts: [{ id, kind: "light_sensor" }, { id: `R${id}`, kind: "resistor", ohms }],
  nets: [["5V", `${id}.1`], [pin, `${id}.2`, `R${id}.1`], [`R${id}.2`, "GND"]],
});
const speaker = (pin, id = "B1") => ({
  parts: [{ id, kind: "passive_buzzer" }, { id: `R${id}`, kind: "resistor", ohms: 100 }],
  nets: [[pin, `R${id}.1`], [`R${id}.2`, `${id}.+`], [`${id}.-`, "GND"]],
});
const servo = (pin, id = "M1") => ({ parts: [{ id, kind: "servo" }], nets: [["GND", `${id}.GND`], ["5V", `${id}.VCC`], [pin, `${id}.SIG`]] });

// What is done and seen.
const wait = (time) => ({ wait: time });
const see = (expect, within = "1 s") => ({ expect, within });
const says = (prints, within = "2 s") => see({ serial: { prints } }, within);
const turn = (turn, set = "P1") => ({ set, turn });
const shines = (light, set = "E1") => ({ set, light });
const type = (text) => ({ type: text });
/// One light after the other, each once the last one is dark.
const inTurn = (...pins) => pins.map((pin, n) => see({ [`D${pin}`]: "lit", ...(n && { [`D${pins[n - 1]}`]: "dark" }) }, "250 ms"));

const noUsb = { all: { en: "needs a chip with USB of its own, such as that of a Leonardo", pt: "precisa de um chip com USB próprio, como o do Leonardo" } };
const second = { en: "has one serial port, and this one needs two", pt: "só tem uma porta serial, e este precisa de duas" };
const oneFile = { all: { en: "has a second file beside it, `pitches.h`, and a program here is one file", pt: "tem um segundo arquivo ao lado, `pitches.h`, e aqui um programa é um arquivo só" } };
const noRoom = { en: "the one breadboard there is has no room for it beside the Nano", pt: "a única protoboard que há não tem lugar para ele ao lado do Nano" };
const in_place = (en, pt) => ({ stands: { en: `with ${en}`, pt: `com ${pt}` } });

ide("01.Basics/AnalogReadSerial", knob("A0"), [says("<505 to 518>"), turn("100%"), says("1023"), turn("0%"), says("0")]);
ide("01.Basics/BareMinimum", nothing, [see({ L: "dark", problems: "none" })], { isBlank: true });
ide("01.Basics/Blink", nothing, [see({ L: { blinks: "0.5 Hz" } }, "8 s")]);
ide("01.Basics/DigitalReadSerial", button("D2"), [says("0"), { press: "S1" }, says("1"), { release: "S1" }, says("0")]);
ide("01.Basics/Fade", light("D9"), [see({ "pin 9": { duty: "above 95%" } }, "2 s"), see({ "pin 9": { duty: "below 5%" } }, "2 s"), see({ "pin 9": { duty: "above 95%" } }, "2 s")]);
ide("01.Basics/ReadAnalogVoltage", knob("A0"), [says("<2.45 to 2.55>"), turn("100%"), says("5.00"), turn("0%"), says("0.00")]);

ide("02.Digital/BlinkWithoutDelay", nothing, [see({ L: { blinks: "0.5 Hz" } }, "8 s")]);
ide("02.Digital/Button", button("D2"), [see({ L: "dark" }), { press: "S1" }, see({ L: "lit" }), { release: "S1" }, see({ L: "dark" })]);
ide("02.Digital/Debounce", button("D2"), [see({ L: "lit" }), { press: "S1", for: "200 ms" }, see({ L: "dark" }), wait("200 ms"), { press: "S1", for: "200 ms" }, see({ L: "lit" }), wait("200 ms"),
  // Too short to be a press.
  { press: "S1", for: "20 ms" }, wait("200 ms"), see({ L: "lit" })]);
ide("02.Digital/DigitalInputPullup", { parts: [{ id: "S1", kind: "button" }], nets: [["D2", "S1.1"], ["S1.2", "GND"]] },
  [says("1"), see({ L: "dark" }), { press: "S1" }, says("0"), see({ L: "lit" })]);
ide("02.Digital/StateChangeDetection", button("D2"), [see({ L: "lit" }), { press: "S1", for: "100 ms" }, says(["on", "number of button pushes: 1", "off"]), see({ L: "dark" }),
  ...[2, 3, 4].flatMap((n) => [wait("100 ms"), { press: "S1", for: "100 ms" }, says(`number of button pushes: ${n}`)]), see({ L: "lit" })]);
ide("02.Digital/toneKeyboard", all(knob("A0", "P1"), knob("A1", "P2"), knob("A2", "P3"), speaker("D8")),
  [turn("0%", "P2"), turn("0%", "P3"), see({ B1: { sounds: "440 Hz" } }), turn("0%", "P1"), turn("50%", "P2"), see({ B1: { sounds: "494 Hz" } })],
  { gap: oneFile, ...in_place("knobs in the place of its force sensors", "botões de girar no lugar dos sensores de força") });
ide("02.Digital/toneMelody", speaker("D8"), [see({ B1: { sounds: "262 Hz" } }), see({ B1: { sounds: "196 Hz" } }), see({ B1: { sounds: "220 Hz" } })], { gap: oneFile });
ide("02.Digital/toneMultiple", all(speaker("D6", "B1"), speaker("D7", "B2"), speaker("D8", "B3")),
  [see({ B1: { sounds: "440 Hz" } }), see({ B2: { sounds: "494 Hz" } }), see({ B3: { sounds: "523 Hz" } }), see({ B1: { sounds: "440 Hz" } })]);
ide("02.Digital/tonePitchFollower", all(eye("A0", "E1", 4700), speaker("D9")), [shines("100%"), says("<830 to 855>"), see({ B1: { sounds: "1120 to 1160 Hz" } })]);

ide("03.Analog/AnalogInOutSerial", all(knob("A0"), light("D9")), [says("sensor = <505 to 518>\t output = <125 to 130>"), see({ "pin 9": { duty: "50%" } }), turn("80%"), see({ "pin 9": { duty: "80%" } })]);
ide("03.Analog/AnalogInput", knob("A0"), [see({ L: { blinks: "about 1 Hz" } }, "6 s"), turn("10%"), see({ L: { blinks: "about 4.9 Hz" } }, "3 s")]);
ide("03.Analog/AnalogWriteMega", lights(2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13), [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13].map((pin) => see({ [`pin ${pin}`]: { duty: "above 90%" } }, "1500 ms")),
  { not: Object.fromEntries(["uno", "nano"].map((id) => [id, { en: "is for the Mega, which has PWM on those twelve pins", pt: "é para o Mega, que tem PWM nesses doze pinos" }])) });
ide("03.Analog/Calibration", all(knob("A0"), light("D9")), [see({ L: "lit" }), turn("20%"), wait("1 s"), turn("80%"), wait("1 s"), see({ L: "dark" }, "4 s"),
  see({ "pin 9": { duty: "above 97%" } }), turn("50%"), see({ "pin 9": { duty: "50%" } }), turn("10%"), see({ "pin 9": { duty: "below 2%" } })]);
ide("03.Analog/Fading", light("D9"), [see({ "pin 9": { duty: "above 95%" } }, "2 s"), see({ "pin 9": { duty: "below 5%" } }, "2 s")]);
ide("03.Analog/Smoothing", knob("A0"), [says("<505 to 518>"), turn("100%"), says(["<530 to 700>", "<800 to 1000>", "1023"])]);

ide("04.Communication/ASCIITable", nothing, [says(["ASCII Table ~ Character Map", "!, dec: 33, hex: 21, oct: 41, bin: 100001", "A, dec: 65, hex: 41, oct: 101, bin: 1000001", "~, dec: 126, hex: 7E, oct: 176, bin: 1111110"], "6 s")]);
ide("04.Communication/Dimmer", light("D9"), [wait("100 ms"), type("x"), see({ "pin 9": { duty: "between 3 and 5%" } })]);
ide("04.Communication/Graph", knob("A0"), [says("<505 to 518>"), turn("25%"), says("<250 to 262>")]);
ide("04.Communication/Midi", nothing, [see({ serial: { prints: "*E*" } })]);
const joined = { parts: [], nets: [["D18", "D19"]] };
ide("04.Communication/MultiSerial", joined, [wait("100 ms"), type("there and back"), says("there and back")], { not: { uno: second, nano: second } });
ide("04.Communication/PhysicalPixel", nothing, [wait("100 ms"), type("H"), see({ L: "lit" }), type("L"), see({ L: "dark" })]);
const fromAbove = (pin, color) => ({ parts: [{ id: `D${pin}`, kind: "led", color }, { id: `R${pin}`, kind: "resistor", ohms: 220 }], nets: [["5V", `D${pin}.+`], [`D${pin}.-`, `R${pin}.1`], [`R${pin}.2`, `D${pin}`]] });
ide("04.Communication/ReadASCIIString", all(fromAbove(3, "red"), fromAbove(5, "green"), fromAbove(6, "blue")),
  [wait("100 ms"), type("255,0,0"), says("0FFFF", "5 s"), see({ D3: "lit", D5: "dark", D6: "dark" }), type("0,128,255"), says("FF7F0", "5 s"), see({ D3: "dark", D6: "lit", "pin 5": { duty: "50%" } })],
  in_place("three LEDs in the place of one of three colors with its positive in common", "três LEDs no lugar de um de três cores com o positivo em comum"));
ide("04.Communication/SerialCallResponseASCII", all(knob("A0"), knob("A1", "P2"), button("D2")),
  [says("0,0,0"), turn("25%", "P2"), type("x"), says("<505 to 518>,<250 to 262>,0"), { press: "S1" }, type("x"), says("<505 to 518>,<250 to 262>,255")]);
ide("04.Communication/SerialCallResponse", all(knob("A0"), knob("A1", "P2"), button("D2")), [turn("28.35%"), turn("41.25%", "P2"), wait("700 ms"), type("x"), says("AAA*Hi*")]);
ide("04.Communication/SerialEvent", nothing, [wait("100 ms"), type("hello there"), says("hello there")]);
ide("04.Communication/SerialPassthrough", joined, [wait("100 ms"), type("there and back"), says("there and back")], { not: { uno: second, nano: second } });
ide("04.Communication/VirtualColorMixer", all(knob("A0"), knob("A1", "P2"), knob("A2", "P3")), [turn("0%"), turn("100%", "P3"), says("0,<505 to 518>,1023")]);

ide("05.Control/Arrays", lights(2, 7, 4, 6, 5, 3), inTurn(2, 7, 4, 6, 5, 3, 5, 6, 4, 7, 2));
ide("05.Control/ForLoopIteration", lights(2, 3, 4, 5, 6, 7), inTurn(2, 3, 4, 5, 6, 7, 6, 5, 4, 3, 2));
ide("05.Control/IfStatementConditional", knob("A0"), [turn("30%"), says("<300 to 313>"), see({ L: "dark" }), turn("60%"), says("<606 to 620>"), see({ L: "lit" })]);
ide("05.Control/switchCase2", lights(2, 3, 4, 5, 6), [wait("100 ms"), type("a"), see({ D2: "lit", D3: "dark" }), type("c"), see({ D2: "lit", D4: "lit" }), type("x"), see({ D2: "dark", D4: "dark" })]);
ide("05.Control/switchCase", eye("A0"), [shines("0%"), says("dark"), shines("22%"), says("dim"), shines("45%"), says("medium"), shines("66%"), says("bright")]);
ide("05.Control/WhileStatementConditional", all(knob("A0"), light("D9"), button("D2")), [{ press: "S1" }, see({ L: "lit" }), turn("20%"), wait("200 ms"), turn("80%"), wait("200 ms"), { release: "S1" },
  see({ L: "dark", "pin 9": { duty: "above 97%" } }), turn("50%"), see({ "pin 9": { duty: "50%" } })]);

ide("06.Sensors/ADXL3xx", null, [turn("50%", "X"), turn("30%", "Y"), turn("70%", "Z"), says("<505 to 518>\t<300 to 313>\t<710 to 722>")], {
  circuit: (board) => { const ends = board === "mega" ? ["D18", "D19"] : ["A4", "A5"]; return all(knob("A3", "X", ends), knob("A2", "Y", ends), knob("A1", "Z", ends)); },
  ...in_place("a knob in the place of each axis of the accelerometer", "um botão de girar no lugar de cada eixo do acelerômetro") });
ide("06.Sensors/Knock", knob("A0"), [turn("0%"), wait("500 ms"), see({ serial: { "does not print": "Knock!" } }), turn("50%"), says("Knock!"), see({ L: "lit" }), says("Knock!"), see({ L: "dark" })],
  in_place("a knob in the place of the piezo", "um botão de girar no lugar do piezo"));
// pulseIn() counts turns of a loop, and the clock of millis() takes some of them.
ide("06.Sensors/Memsic2125", { ...nothing, generators: [{ wave: "square", hertz: 100, duty: 0.6, to: ["D2"] }, { wave: "square", hertz: 100, duty: 0.5, to: ["D3"] }] }, [says("<760 to 808>\t<-40 to 8>")],
  in_place("the two pulses of the accelerometer made by generators", "os dois pulsos do acelerômetro feitos por geradores"));
// An HC-SR04 is no stand-in: it asks for 10 µs, and this gives the 5 µs of a Ping.
lacks("06.Sensors/Ping", "the bench has no Ping))), the distance sensor of three pins", "a bancada não tem o Ping))), o sensor de distância de três pinos");

ide("07.Display/barGraph", all(knob("A0"), lights(2, 3, 4, 5, 6, 7, 8, 9, 10, 11)), [turn("45%"), see({ D2: "lit", D5: "lit", D6: "dark", D11: "dark" }), turn("100%"), see({ D2: "lit", D11: "lit" }), turn("0%"), see({ D2: "dark", D11: "dark" })], { gap: { nano: noRoom } });
lacks("07.Display/RowColumnScanning", "the bench has no matrix of 8 × 8 LEDs", "a bancada não tem matriz de 8 × 8 LEDs");

ide("08.Strings/CharacterAnalysis", nothing, [says("send any byte and I'll tell you everything I can about it"), type("A"), says(["You sent me: 'A'  ASCII Value: 65", "it's alphanumeric", "it's alphabetic", "it's upper case", "it's a valid hexadecimaldigit (i.e. 0 - 9, a - F, or A - F)", "Give me another byte:"])]);
ide("08.Strings/StringAdditionOperator", knob("A0"), [says(["Adding Strings together (concatenation):", "You added 123", "You added 123456789", "You added A", "You added abc", "You added this string", "Sensor value: <505 to 518>", "millis() value: <number>"])]);
ide("08.Strings/StringAppendOperator", knob("A0"), [says(["Appending to a String:", "Sensor ", "Sensor value", "Sensor value for input A0: <505 to 518>", "changing the Strings' values", "A long integer: 123456789", "The millis(): <number>"])]);
ide("08.Strings/StringCaseChanges", nothing, [says(["<html><head><body>", "<HTML><HEAD><BODY>", "</BODY></HTML>", "</body></html>"])]);
ide("08.Strings/StringCharacters", nothing, [says(["SensorReading: 456", "Most significant digit of the sensor reading is: 4", "SensorReading= 456"])]);
ide("08.Strings/StringComparisonOperators", all(knob("A0"), knob("A5", "P2")), [says(["StringOne == \"this\"", "this =! that", "This =! this", "This does not equal this", "This equals (ignoring case) this", "1 = 1", "2 >= 1", "Brown < Charles", "Brown > Adams", "Brown <= Browne", "Brown >= Brow", "Cucumber comes before Cucuracha"]),
  turn("20%"), turn("80%", "P2"), says("Sensor: <198 to 211> comes before Sensor: <812 to 825>", "12 s")]);
ide("08.Strings/StringConstructors", knob("A0"), [says(["Hello String", "a", "This is a string", "This is a string with more", "13", "<505 to 518>", "2d", "11111111", "<number>", "5.698", "5.70"])]);
ide("08.Strings/StringIndexOf", nothing, [says(["The index of > in the string * is 5", "The index of  the second > in the string * is 11", "The index of the body tag in the string * is 12", "The index of the second list tag in the string * is 12", "The index of the last < in the string * is 28", "The index of the last list tag in the string * is 20", "The index of the second to last paragraph tag * is 33"], "3 s")]);
ide("08.Strings/StringLength", nothing, [wait("200 ms"), type("hello"), says(["6", "That's a perfectly acceptable text message"])]);
ide("08.Strings/StringLengthTrim", nothing, [says(["Hello!       <--- end of string. Length: 13", "Hello!<--- end of trimmed string. Length: 6"])]);
ide("08.Strings/StringReplace", nothing, [says(["Original string: <html><head><body>", "Modified string: </html></head></body>", "normal: bookkeeper", "l33tspeak: b00kk33p3r"])]);
ide("08.Strings/StringStartsWithEndsWith", knob("A0"), [turn("100%"), says(["HTTP/1.1 200 OK", "Server's using http version 1.1", "Got an OK from the server", "sensor = 1023. This reading is not divisible by ten"])]);
ide("08.Strings/StringSubstring", nothing, [says(["Content-Type: text/html", "It's an html file", "It's a text-based file"])]);
ide("08.Strings/StringToInt", nothing, [says("String toInt():"), type("123"), says(["Value:123", "String: 123"])]);

for (const path of ["KeyboardAndMouseControl", "Keyboard/KeyboardLogout", "Keyboard/KeyboardMessage", "Keyboard/KeyboardReprogram", "Keyboard/KeyboardSerial", "Mouse/ButtonMouseControl", "Mouse/JoystickMouseControl"]) {
  ide(`09.USB/${path}`, null, null, { not: noUsb });
}

const kit = (path, ...more) => ide(`10.StarterKit_BasicKit/${path}`, ...more);
kit("p02_SpaceshipInterface", all(button("D2"), light("D3", "D3", "green"), light("D4", "D4"), light("D5", "D5")),
  [see({ D3: "lit", D4: "dark", D5: "dark" }), { press: "S1" }, see({ D3: "dark", D5: "lit" }), see({ D4: "lit", D5: "dark" }), { release: "S1" }, see({ D3: "lit", D4: "dark", D5: "dark" })]);
kit("p03_LoveOMeter", all(knob("A0"), lights(2, 3, 4)), [turn("14%"), says("sensor Value: 143, Volts: 0.70, degrees C: <19 to 21>"), see({ D2: "dark" }), turn("14.6%"), see({ D2: "lit", D3: "dark" }), turn("15%"), see({ D3: "lit", D4: "dark" }), turn("15.6%"), see({ D4: "lit" })],
  in_place("a knob in the place of the TMP36", "um botão de girar no lugar do TMP36"));
const color = { parts: [{ id: "D1", kind: "rgb_led" }, ...["G", "R", "B"].map((c) => ({ id: `R${c}`, kind: "resistor", ohms: 220 }))],
  nets: [["GND", "D1.-"], ...["G", "R", "B"].flatMap((c, n) => [[`D${9 + n}`, `R${c}.1`], [`R${c}.2`, `D1.${c}`]])] };
kit("p04_ColorMixingLamp", all(eye("A0", "E1"), eye("A1", "E2"), eye("A2", "E3"), color), [shines("100%", "E1"), shines("0%", "E2"), shines("0%", "E3"),
  says("Mapped sensor Values \t red: <228 to 236>\t green: <20 to 26>\t Blue: <20 to 26>"), see({ "pin 10": { duty: "91%" }, "pin 9": { duty: "9%" }, "pin 11": { duty: "9%" }, D1: "lit" })]);
kit("p05_ServoMoodIndicator", all(knob("A0"), servo("D9")), [says("potVal: <505 to 518>, angle: <88 to 90>"), see({ M1: { angle: "about 87°" } }, "2 s"), turn("0%"), see({ M1: { angle: "about 4°" } }, "2 s"), turn("100%"), see({ M1: { angle: "about 170°" } }, "2 s")]);
kit("p06_LightTheremin", all(eye("A0"), speaker("D8")), [see({ L: "lit" }), shines("0%"), wait("1 s"), shines("100%"), wait("1 s"), see({ L: "dark" }, "4 s"), see({ B1: { sounds: "4000 Hz" } }), shines("30%"), see({ B1: { sounds: "between 200 and 3500 Hz" } })]);
const keys = [0, 220, 10e3, 1e6];
kit("p07_Keyboard", all(speaker("D8"), { parts: [...keys.map((_, n) => ({ id: `S${n + 1}`, kind: "button" })), ...keys.slice(1).map((ohms, n) => ({ id: `R${n + 2}`, kind: "resistor", ohms })), { id: "R1", kind: "resistor", ohms: 10e3 }],
  nets: [["5V", ...keys.map((_, n) => `S${n + 1}.1`)], ["A0", "S1.2", "R2.2", "R3.2", "R4.2", "R1.1"], ["GND", "R1.2"], ...[2, 3, 4].map((n) => [`S${n}.2`, `R${n}.1`])] }),
  [see({ B1: "silent" }), ...[262, 294, 330, 349].flatMap((hertz, n) => [{ press: `S${n + 1}` }, see({ B1: { sounds: `${hertz} Hz` } }), { release: `S${n + 1}` }, see({ B1: "silent" })])], { gap: { nano: noRoom } });
kit("p08_DigitalHourglass", all(button("D8", "S1", "switch"), lights(2, 3, 4, 5, 6, 7)), [see({ D2: "dark" }), { expect: { D2: "lit", D3: "dark" }, within: "601 s" }, { set: "S1", closed: "yes" }, see({ D2: "dark" })]);
kit("p09_MotorizedPinwheel", all(button("D2"), { parts: [{ id: "M1", kind: "motor" }, { id: "Q1", kind: "transistor" }, { id: "D1", kind: "diode" }, { id: "R1", kind: "resistor", ohms: 1e3 }],
  nets: [["5V", "M1.1", "D1.-"], ["M1.2", "D1.+", "Q1.C"], ["Q1.B", "R1.1"], ["R1.2", "D9"], ["Q1.E", "GND"]] }), [see({ M1: "stopped" }), { press: "S1" }, see({ M1: "turning" }, "2 s"), { release: "S1" }, see({ M1: "stopped" }, "5 s")],
  in_place("a bipolar transistor in the place of the MOSFET, and the motor at 5 V", "um transistor bipolar no lugar do MOSFET, e o motor em 5 V"));
lacks("10.StarterKit_BasicKit/p10_Zoetrope", "the bench has no H-bridge, the L293D", "a bancada não tem ponte H, o L293D");
lacks("10.StarterKit_BasicKit/p11_CrystalBall", "the bench has no LCD wired by its sixteen pins, only by I²C", "a bancada não tem LCD ligado pelos dezesseis pinos, só por I²C");
kit("p12_KnockLock", all(knob("A0"), button("D2"), light("D3", "D3", "yellow"), light("D4", "D4", "green"), light("D5", "D5"), servo("D9")),
  [turn("0%"), says("the box is unlocked!"), see({ D4: "lit", D5: "dark" }), { press: "S1", for: "100 ms" }, says("the box is locked!"), see({ D4: "dark", D5: "lit", M1: { angle: "about 87°" } }, "2 s"),
    turn("50%"), says("Bad knock value <505 to 518>"), turn("5%"), says(["Valid knock of value <48 to 54>", "0 more knocks to go", "the box is unlocked!"], "3 s"), see({ D4: "lit", D5: "dark", M1: { angle: "about 4°" } }, "2 s")],
  in_place("a knob in the place of the piezo", "um botão de girar no lugar do piezo"));
lacks("10.StarterKit_BasicKit/p13_TouchSensorLamp", "its library, CapacitiveSensor, is not among those of the bench", "a biblioteca dele, CapacitiveSensor, não está entre as da bancada");
kit("p14_TweakTheArduinoLogo", knob("A0"), [turn("28.35%"), says("*HHHH*")]);
kit("p15_HackingButtons", light("D2"), [see({ D1: "lit" }, "40 ms"), see({ D1: "dark" }), { expect: { D1: "lit" }, within: "22 s" }, see({ D1: "dark" })], in_place("an LED in the place of the one inside the optocoupler", "um LED no lugar do que há dentro do optoacoplador"));
lacks("11.ArduinoISP/ArduinoISP", "the bench has no second chip to be programmed", "a bancada não tem um segundo chip para ser gravado");

export default {
  id: "arduino-ide",
  name: { en: "The examples of the Arduino IDE", pt: "Os exemplos do Arduino IDE" },
  address: "https://github.com/arduino/arduino-examples",
  commit: "50b66a3ce1e4e5e69cd96d3af5ca41a3383b311a",
  license: "CC0-1.0",
  programs,
};
