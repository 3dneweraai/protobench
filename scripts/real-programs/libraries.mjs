// Every example of the libraries that people use first, as the version that the
// bench compiles with has them. Each list is whole, as the one of the IDE is.

import { all, in_place, knob, nothing, says, see, servo, turn, type, wait } from "./with.mjs";

const lists = [];
/// A list, and what adds to it: one program, by the folder it is in.
const library = (id, name, address, commit, license, { end = "ino", under = "examples" } = {}) => {
  const programs = [];
  lists.push({ id, name: { en: name, pt: name }, address, commit, license, programs });
  const add = (path, circuit, sees, more = {}) => {
    const last = path.split("/").at(-1);
    programs.push({ id: path.replaceAll("/", "-"), path: `${path.includes("/examples/") ? path : `${under}/${path}`}/${last}.${end}`, circuit, sees, ...more });
  };
  add.lacks = (path, en, pt) => add(path, null, null, { gap: { all: { en, pt } } });
  add.not = (path, en, pt) => add(path, null, null, { not: { all: { en, pt } } });
  return add;
};

const [SDA, SCL] = [(board) => (board === "mega" ? "D20" : "A4"), (board) => (board === "mega" ? "D21" : "A5")];
/// A part on the two wires of I²C, which are others on a Mega.
const wired = (kind, id = "U1") => (board) => ({ parts: [{ id, kind }], nets: [["GND", `${id}.GND`], ["5V", `${id}.VCC`], [SDA(board), `${id}.SDA`], [SCL(board), `${id}.SCL`]] });
const quiet = [[see({ problems: "none" })], { isQuiet: true }];
const beyondMega = (en, pt) => ({ not: { uno: { en, pt }, nano: { en, pt } } });

// What comes with the board itself.
const core = library("core", "EEPROM, SoftwareSerial, SPI, Wire", "https://github.com/arduino/ArduinoCore-avr", "86df345b3cf46754a5db38fb983ec2808ce31303", "LGPL-2.1");
const eeprom = (name, ...rest) => core(`libraries/EEPROM/examples/${name}`, nothing, ...rest);
// 1024 bytes of 3.4 ms each, and four times as many on a Mega.
eeprom("eeprom_clear", [see({ L: "dark" }), wait("3 s"), see({ L: "dark" }), see({ L: "lit" }, "12 s")]);
/// The same sum over a memory that was never written, which is all ones.
const sum = (length) => {
  const table = [0x00000000, 0x1db71064, 0x3b6e20c8, 0x26d930ac, 0x76dc4190, 0x6b6b51f4, 0x4db26158, 0x5005713c,
    0xedb88320, 0xf00f9344, 0xd6d6a3e8, 0xcb61b38c, 0x9b64c2b0, 0x86d3d2d4, 0xa00ae278, 0xbdbdf21c];
  let crc = 0xffffffff;
  for (let n = 0; n < length; n++) {
    crc = (table[(crc ^ 0xff) & 15] ^ (crc >>> 4)) >>> 0;
    crc = (table[(crc ^ 0x0f) & 15] ^ (crc >>> 4)) >>> 0;
    crc = ~crc >>> 0;
  }
  return crc.toString(16).toUpperCase();
};
eeprom("eeprom_crc", (board) => [says(["EEPROM length: " + (board === "mega" ? 4096 : 1024), `CRC32 of EEPROM data: 0x${sum(board === "mega" ? 4096 : 1024)}`])]);
eeprom("eeprom_get", [says(["Read float from EEPROM: nan", "Read custom object from EEPROM: ", "nan", "255"])]);
eeprom("eeprom_iteration", ...quiet);
eeprom("eeprom_put", [says(["Written float data type!", "Written custom data type! "])]);
eeprom("eeprom_read", [says(["0\t255", "1\t255", "2\t255"])]);
core("libraries/EEPROM/examples/eeprom_update", knob("A0"), ...quiet);
core("libraries/EEPROM/examples/eeprom_write", knob("A0"), ...quiet);
const talker = (to, text, baud, every) => ({ wave: "serial", text, baud, every, to: [to] });
const other = in_place("a generator that sends what the other device would", "um gerador que envia o que o outro aparelho enviaria");
core("libraries/SoftwareSerial/examples/SoftwareSerialExample", { ...nothing, generators: [talker("D10", "Hello\n", 4800, 0.5)] }, [says(["Goodnight moon!", "Hello"])], other);
core("libraries/SoftwareSerial/examples/TwoPortReceive", { ...nothing, generators: [talker("D10", "A", 9600, 0.007), talker("D8", "B", 9600, 0.007)] },
  [says(["Data from port one:", "A*", "Data from port two:", "B*"])], { ...other, not: { mega: { en: "asks for other pins on a Mega, whose D8 cannot receive", pt: "pede outros pinos em um Mega, cujo D8 não recebe" } } });
core.lacks("libraries/SPI/examples/BarometricPressureSensor", "the bench has no SCP1000", "a bancada não tem o SCP1000");
core.lacks("libraries/SPI/examples/DigitalPotControl", "the bench has no AD5206", "a bancada não tem o AD5206");
core.lacks("libraries/Wire/examples/digital_potentiometer", "the bench has no AD5171", "a bancada não tem o AD5171");
core("libraries/Wire/examples/i2c_scanner", wired("lcd"), [says(["Scanning...", "I2C device found at address 0x27  !", "done"])]);
const two = ["needs a second Arduino, and there is one on the bench", "precisa de um segundo Arduino, e na bancada há um"];
core.lacks("libraries/Wire/examples/master_reader", ...two);
core.lacks("libraries/Wire/examples/master_writer", ...two);
core.lacks("libraries/Wire/examples/SFRRanger_reader", "the bench has no SRF10", "a bancada não tem o SRF10");
core("libraries/Wire/examples/slave_receiver", (board) => ({ ...nothing, generators: [{ wave: "i2c", address: 8, write: [..."x is "].map((c) => c.charCodeAt(0)).concat(5), hertz: 100000, every: 0.5, to: [SDA(board), SCL(board)] }] }),
  [says("x is 5")], { gap: { all: { en: "is called by another master, and that side of the I²C of the chip is not simulated", pt: "é chamado por outro mestre, e esse lado do I²C do chip não é simulado" } } });
core.lacks("libraries/Wire/examples/slave_sender", ...two);

const servos = library("servo", "Servo", "https://github.com/arduino-libraries/Servo", "2862ad9864d0dda5669b264857deafbba624940d", "LGPL-2.1");
// The library gives 0.544 to 2.4 ms, and an SG90 takes 0.5 to 2.5 ms.
servos("Knob", all(knob("A0"), servo("D9")), [see({ M1: { angle: "87°" } }), turn("100%"), see({ M1: { angle: "171°" } }), turn("0%"), see({ M1: { angle: "4°" } })]);
servos("Sweep", servo("D9"), [see({ M1: { angle: "171°" } }, "4 s"), see({ M1: { angle: "4°" } }, "4 s"), see({ M1: { angle: "171°" } }, "4 s")]);

const dht = library("dht", "DHT sensor library", "https://github.com/adafruit/DHT-sensor-library", "f7d625462e6033f373e51f8c67f88fc429535b47", "MIT");
const dht22 = { parts: [{ id: "U1", kind: "dht22", celsius: 24, humidity: 50 }, { id: "R1", kind: "resistor", ohms: 10e3 }], nets: [["5V", "U1.VCC", "R1.1"], ["GND", "U1.GND"], ["D2", "U1.DATA", "R1.2"]] };
dht("DHTtester", dht22, [says(["DHTxx test!", "Humidity: 50.00%  Temperature: 24.00*75.20*Heat index: <23 to 24>*"], "4 s"), { set: "U1", celsius: 31.5, humidity: "70%" }, says("Humidity: 70.00%  Temperature: 31.50*", "5 s")]);
dht("DHT_Unified_Sensor", dht22, [says(["DHTxx Unified Sensor Example", "Temperature: 24.00*", "Humidity: 50.00%"], "5 s")]);

const encoder = library("encoder", "Encoder", "https://github.com/PaulStoffregen/Encoder", "c7627dd2fea62b3585154e430f3c036653a5c745", "MIT");
const dial = (id, one, two) => ({ parts: [{ id, kind: "encoder" }], nets: [["GND", `${id}.GND`], ["5V", `${id}.+`], [one, `${id}.DT`], [two, `${id}.CLK`]] });
const click = (position, set = "K1") => ({ set, position });
encoder("Basic", dial("K1", "D5", "D6"), [says(["Basic Encoder Test:", "0"]), click(3), says("12"), click(-2), says("-8")]);
encoder("NoInterrupts", dial("K1", "D5", "D6"), [says(["Basic NoInterrupts Test:", "0"]), click(3), says("12"), click(-2), says("-8")]);
// Its voltmeter, on D12.
encoder("SpeedTest", all(dial("K1", "D5", "D6"), { parts: [{ id: "R1", kind: "resistor", ohms: 1e6 }], nets: [["D12", "R1.1"], ["R1.2", "GND"]] }), [see({ "pin 12": { frequency: "above 20 kHz" } })]);
encoder("TwoKnobs", all(dial("K1", "D5", "D6"), dial("K2", "D7", "D8")), [says(["TwoKnobs Encoder Test:", "Left = 0, Right = 0"]), // Slowly: it reads no step while it waits for the serial port.
  click(1), says("Left = 4, Right = 0"), wait("200 ms"), click(2), says("Left = 8, Right = 0"), wait("200 ms"),
  click(-1, "K2"), says("Left = 8, Right = -4"), type("x"), says(["Reset both knobs to zero", "Left = 0, Right = 0"])]);

const keypad = library("keypad", "Keypad", "https://github.com/Chris--A/Keypad", "801285059681542c43d35fb56c3847c11ce0023f", "GPL-3.0");
const keys = (rows, columns) => ({ parts: [{ id: "K1", kind: "keypad" }], nets: [...rows.map((pin, n) => [`D${pin}`, `K1.R${n + 1}`]), ...columns.map((pin, n) => [`D${pin}`, `K1.C${n + 1}`])] });
const key = (key, time = "100 ms") => [{ press: "K1", key, for: time }, wait("100 ms")];
const phone = keys([5, 4, 3, 2], [8, 7, 6]);
// Two of its rows are the pins of the serial port it prints by: on a real board
// those do not work either.
keypad("CustomKeypad", keys([3, 2, 1, 0], [7, 6, 5, 4]), [...key("1"), says("0"), ...key("5"), says("5"), ...key("B"), says("7")]);
keypad("DynamicKeypad", phone, [...key("5"), ...key("#"), says("5"), ...key("#", "700 ms"), see({ L: { blinks: "5 Hz" } }, "3 s"), ...key("5"), ...key("5"), ...key("#"), says("mn")]);
keypad("EventKeypad", phone, [see({ L: "lit" }), ...key("5"), says("5"), ...key("#"), see({ L: "dark" }), { press: "K1", key: "*" }, see({ L: { blinks: "5 Hz" } }, "3 s"), { release: "K1", key: "*" }, wait("200 ms"), see({ L: "dark" })]);
keypad("HelloKeypad3", keys([5, 4, 3, 2], [7, 6, 8]), [says("start"), ...key("1"), says("1"), ...key("5"), says("4"), ...key("7"), says("a"), ...key("0"), says("d"), ...key("3"), says("M"), ...key("#"), says("K")]);
keypad("HelloKeypad", phone, [..."1590"].flatMap((one) => [...key(one), says(one)]).concat(key("*"), says("*"), key("#"), says("#")));
keypad("loopCounter", phone, [says("Your loop code ran <number> times over the last second"), ...key("8"), says("8")]);
keypad("MultiKey", phone, [{ press: "K1", key: "5" }, says("Key 5 PRESSED."), { press: "K1", key: "9" }, says(["Key 9 PRESSED.", "Key 5 HOLD."]), { release: "K1", key: "5" }, says("Key 5 RELEASED."), { release: "K1", key: "9" }, says("Key 9 RELEASED.")]);

const lcd = library("lcd-i2c", "LiquidCrystal I2C", "https://github.com/johnrickman/LiquidCrystal_I2C", "738765e388816fb2a687d40436cd2604febce1b1", { en: "which tells no license", pt: "que não diz a licença" }, { end: "pde" });
const small = in_place("a display of two lines of 16 in the place of one of four of 20", "um display de duas linhas de 16 no lugar de um de quatro de 20");
lcd("CustomChars", wired("lcd"), [see({ U1: { shows: ["Hello world...", " i * arduinos!"] } }, "2 s"), see({ U1: { shows: "Codes 0x40-0x4F" } }, "30 s"), see({ U1: { shows: "@ABCDEFGHIJKLMNO" } })], small);
lcd("HelloWorld", wired("lcd"), [see({ U1: { shows: ["Hello, world!", "Ywrobot Arduin"] } }, "2 s")], small);
lcd("SerialDisplay", wired("lcd"), [see({ U1: "lit" }), type("Hello there"), see({ U1: { shows: "Hello there*" } }, "2 s"), type("Bye"), see({ U1: { shows: "Bye*" } })], small);

const ping = library("newping", "NewPing", "https://bitbucket.org/teckel12/arduino-new-ping", "8619f2b1fcfe4c28b239c7b65b744a8f49cd2d3e", { en: "to be used as it is", pt: "para usar como está" });
const far = (trig, echo, cm = 30, id = "U1") => ({ parts: [{ id, kind: "distance_sensor", cm }], nets: [["5V", `${id}.VCC`], ["GND", `${id}.GND`], [`D${trig}`, `${id}.TRIG`], [`D${echo}`, `${id}.ECHO`]] });
const fifteen = [[41, 42], [43, 44], [45, 20], [21, 22], [23, 24], [25, 26], [27, 28], [29, 30], [31, 32], [34, 33], [35, 36], [37, 38], [39, 40], [50, 51], [52, 53]];
ping("NewPing15SensorsTimer", all(...fifteen.map(([trig, echo], n) => far(trig, echo, 20 + 10 * n, `U${n + 1}`))),
  [says(fifteen.map((_, n) => `${n}=<${19 + 10 * n} to ${21 + 10.2 * n}>cm `).join(""), "3 s")], beyondMega("is for the Mega, which has thirty pins for it", "é para o Mega, que tem trinta pinos para isso"));
ping("NewPing3Sensors", all(far(4, 5, 20, "U1"), far(6, 7, 50, "U2"), far(8, 9, 120, "U3")), [says("0=<19 to 20>cm 1=<49 to 52>cm 2=<118 to 123>cm "), { set: "U2", cm: 90 }, says("0=<19 to 20>cm 1=<88 to 92>cm 2=<118 to 123>cm ")]);
ping("NewPingEventTimer", far(12, 11), [says("Ping: <29 to 30>cm"), { set: "U1", cm: 100 }, says("Ping: <98 to 103>cm")]);
ping("NewPingExample", far(12, 11), [says("Ping: <29 to 30>cm"), { set: "U1", cm: 100 }, says("Ping: <98 to 103>cm")]);
ping("NewPingTimerMedian", far(12, 11), [says("<29 to 30>cm"), { set: "U1", cm: 100 }, says("<98 to 103>cm")]);
ping("TimerExample", nothing, [see({ L: { blinks: "1 Hz" } }, "5 s")]);

const neopixel = library("neopixel", "Adafruit NeoPixel", "https://github.com/adafruit/Adafruit_NeoPixel", "3a8bb927cfe1106f7c66856b18a5fbd7fedffa45", "LGPL-3.0");
const stick = { parts: [{ id: "L1", kind: "ws2812" }, { id: "R9", kind: "resistor", ohms: 470 }], nets: [["5V", "L1.VCC"], ["GND", "L1.GND"], ["D6", "R9.1"], ["R9.2", "L1.DIN"]] };
const eight = (n) => in_place(`eight lights in the place of ${n}`, `oito luzes no lugar de ${n}`);
const shine = (color, within, lit = 8) => see({ L1: { colors: Array.from({ length: 8 }, (_, n) => (n < lit ? color : "off")) } }, within);
neopixel("buttoncycler", all(stick, { parts: [{ id: "S1", kind: "button" }], nets: [["D2", "S1.1"], ["S1.2", "GND"]] }),
  [see({ L1: "dark" }), { press: "S1", for: "100 ms" }, shine("#ff0000", "1 s"), wait("1 s"), { press: "S1", for: "100 ms" }, shine("#00ff00", "1 s")], eight(16));
neopixel.lacks("RGBWstrandtest", "the bench has no lights with a white of their own", "a bancada não tem luzes com branco próprio");
neopixel("simple_new_operator", stick, [shine("#009600", "1 s", 1), shine("#009600", "2 s", 3), shine("#009600", "4 s")], eight(16));
neopixel("simple", stick, [shine("#009600", "1 s", 1), shine("#009600", "2 s", 3), shine("#009600", "4 s")], eight(16));
for (const name of ["StrandtestArduinoBLECallback", "StrandtestArduinoBLE", "StrandtestBLE_nodelay", "StrandtestBLE"]) neopixel.not(name, "needs a chip with Bluetooth", "precisa de um chip com Bluetooth");
for (const name of ["strandtest_nodelay", "strandtest", "strandtest_wheel"]) neopixel(name, stick, [shine("#320000", "1 s", 2), shine("#320000", "2 s"), shine("#003200", "5 s"), shine("#000032", "5 s")], eight(60));

const ssd1306 = library("ssd1306", "Adafruit SSD1306", "https://github.com/adafruit/Adafruit_SSD1306", "67dee7c809a9b1442362f1ba331cf4105e222526", "BSD-3-Clause");
const tall = { gap: { all: { en: "the bench has no OLED of 128 × 32, and the one of 64 rows is not simulated driven as one of 32", pt: "a bancada não tem OLED de 128 × 32, e o de 64 linhas não é simulado quando comandado como um de 32" } } };
const press = (pin, id) => ({ parts: [{ id, kind: "button" }], nets: [[pin, `${id}.1`], [`${id}.2`, "GND"]] });
ssd1306("OLED_featherwing", (board) => all(wired("oled")(board), press("D9", "S1"), press("D6", "S2"), press("D5", "S3")), [says(["OLED FeatherWing test", "OLED begun", "IO test"], "4 s"), see({ U1: { dots: "above 300" } })], tall);
ssd1306("ssd1306_128x32_i2c", wired("oled"), [see({ U1: { dots: "above 300" } }, "2 s"), see({ U1: { dots: 1 } }, "4 s"), see({ U1: { dots: "above 800" } }, "6 s")], tall);
const noSpi = ["the OLED of the bench is one of I²C", "o OLED da bancada é de I²C"];
ssd1306.lacks("ssd1306_128x32_spi", ...noSpi);
ssd1306("ssd1306_128x64_i2c", wired("oled"), [see({ U1: { dots: "above 300" } }, "2 s"), see({ U1: { dots: 1 } }, "4 s"), see({ U1: { dots: "above 800" } }, "6 s")],
  { gap: { all: { en: "asks for an OLED at the address 0x3D, and the one of the bench is at 0x3C", pt: "pede um OLED no endereço 0x3D, e o da bancada fica no 0x3C" } } });
ssd1306.lacks("ssd1306_128x64_spi", ...noSpi);
ssd1306.lacks("ssd1306_64x32_i2c", "the bench has no OLED of 64 × 32", "a bancada não tem OLED de 64 × 32");

export default lists;
