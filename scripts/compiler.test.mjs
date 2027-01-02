// The compiler of the page, tried with Node: every example in C has to be the
// same to the last byte as the same GCC makes it on a computer. An avr-gcc of a
// distribution is not that one: Debian's has fixes of after the release.
// `node --test scripts/compiler.test.mjs`; it needs `web/avr/`. To compare, it
// needs the image of tools/avr-tools too, and `PROTOBENCH_NATIVE`, the folder
// of what `docker build --target native --output <folder> tools/avr-web` makes.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { copyFile, mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { test } from "node:test";

import { KEPT } from "../web/compiler/kept.js";
import { functions, includes, source } from "../web/compiler/sketch.js";
import { here, hex } from "./page-compiler.mjs";

const read = (path) => readFile(new URL(`../${path}`, import.meta.url), "utf8");
const examples = (await readdir(new URL("../examples/", import.meta.url), { recursive: true }));
/// What is in the flash, whatever lines the file has it in.
const bytes = (text) => {
  let high = 0;
  return text.trim().split(/\s+/).flatMap((line) => {
    const kind = line.slice(7, 9);
    if (kind === "02") high = parseInt(line.slice(9, 13), 16) * 16;
    if (kind === "04") high = parseInt(line.slice(9, 13), 16) * 0x10000;
    if (kind !== "00") return [];
    const at = high + parseInt(line.slice(3, 7), 16);
    return [...Buffer.from(line.slice(9, -2), "hex")].map((byte, n) => `${(at + n).toString(16)}: ${byte.toString(16)}`);
  });
};
/// What is compiled for each chip, and with which options of avr-gcc.
const BOARDS = [
  { chip: "atmega328p", define: "ARDUINO_AVR_UNO", variant: "standard", flash: 32_256 },
  { chip: "atmega2560", define: "ARDUINO_AVR_MEGA2560", variant: "mega", flash: 253_952 },
];

test("what a sketch declares ahead is what the Arduino IDE does", () => {
  const code = `// void no() { }
#define LED 13
struct Point { int x; };
Call later = blink;
const char *names[] = {"a{", "b}"};
void setup() { blink(); }
void loop() { twice<int>(2); }
Point make(int x) { return Point{x}; }
template <typename T> T twice(T a) { return a * 2; }
void def(int a = 3) { (void)a; }
#ifdef NOTHING
void hidden(None t) { }
#endif
ISR(TIMER2_OVF_vect) { }
class Box { public: void put() { } };
void blink() { digitalWrite(LED, '}'); /* } */ }
`;
  assert.deepEqual(functions(code).map(({ name }) => name), ["setup", "loop", "make", "hidden", "blink"]);
  const lines = source(code).split("\n");
  assert.deepEqual(lines.slice(0, 2), ["#include <Arduino.h>", '#line 1 "sketch.ino"']);
  // Before what first names one of them, and the lines go on as they were.
  const at = lines.indexOf("void setup();");
  assert.equal(lines[at - 1], "struct Point { int x; };");
  assert.deepEqual(lines.slice(at, at + 9), ["void setup();", "void loop();", "Point make(int x);",
    "#ifdef NOTHING", "void hidden(None t);", "#endif", "void blink();", '#line 4 "sketch.ino"', "Call later = blink;"]);
  assert.equal(source("#include <Arduino.h>\nint x;\n"), '#line 1 "sketch.ino"\n#include <Arduino.h>\nint x;\n');
  assert.deepEqual(includes('// #include <No.h>\n # include <Servo.h> // yes\n#include "Wire.h"\n'), ["Servo.h", "Wire.h"]);
});

const FAR = `#include <avr/io.h>
#include <avr/pgmspace.h>
#ifdef __AVR_ATmega2560__
#define SOME 30000
const char one[SOME] PROGMEM = {1}, two[SOME] PROGMEM = {2}, three[SOME] PROGMEM = {3};
#else
#define SOME 9
const char one[SOME] PROGMEM = {1}, two[SOME] PROGMEM = {2}, three[SOME] PROGMEM = {3};
#endif
__attribute__((noinline)) static void on(void) { PORTB |= 1; }
__attribute__((noinline)) static void off(void) { PORTB &= ~1; }
void (*volatile what[])(void) = {on, off};
int main(void) {
  for (unsigned n = 0;; n++) {
    what[(pgm_read_byte(one + n % SOME) + pgm_read_byte(two + n % SOME) + pgm_read_byte(three + n % SOME)) & 1]();
  }
}
`;
const all = here();
const native = process.env.PROTOBENCH_NATIVE;
// On GitHub nothing is left out.
const skip = !native && !process.env.CI && "PROTOBENCH_NATIVE does not say where the GCC to compare with is";
test("every example in C is the same as on a computer", { skip }, async (t) => {
  const written = examples.filter((path) => /^(\w+)\/\1\.c$/.test(path));
  assert.ok(written.length > 10);
  const folder = await mkdtemp(join(tmpdir(), "protobench-c-"));
  for (const path of written) await copyFile(new URL(`../examples/${path}`, import.meta.url), join(folder, basename(path)));
  // One that no example here has: a program past the first 64 KB of a Mega,
  // called by its address, which then goes by a jump the linker makes.
  await writeFile(join(folder, "far.c"), FAR);
  written.push("far/far.c");
  // As crates/app/src/firmware/here.rs does, with `cc1` from that folder,
  // which does not know where Debian keeps the headers.
  execFileSync("docker", ["run", "--rm", "--network", "none", "-v", `${folder}:/work`, "-v", `${native}:/native:ro`, "-w", "/work",
    "-u", `${process.getuid()}:${process.getgid()}`, "protobench-avr-tools", "sh", "-ec", `for chip in ${BOARDS.map(({ chip }) => chip).join(" ")}; do for source in *.c; do
      avr-gcc -B/native/ -mmcu=$chip -DF_CPU=16000000UL -Os -g -std=gnu11 -Wall \\
        -isystem /usr/lib/gcc/avr/14.2.0/include -isystem /usr/lib/avr/include -o one.elf $source 2> \${source%.c}.$chip.said \\
        || continue
      avr-objcopy -O ihex -R .eeprom one.elf \${source%.c}.$chip.hex
    done; done`]);
  for (const { chip, define, variant } of BOARDS) {
    let same = 0;
    for (const path of written) {
      await t.test(`${path} for the ${chip}`, async () => {
        const made = join(folder, `${basename(path, ".c")}.${chip}`);
        const theirs = await readFile(`${made}.hex`, "utf8").catch(() => null);
        const { elf, said } = await all.compile(await readFile(join(folder, basename(path)), "utf8"), false, define, variant);
        // What one refuses the other does: a program for a chip may not be one
        // for the other.
        assert.equal(Boolean(elf), Boolean(theirs), said);
        if (!elf) return;
        assert.equal(Boolean(said), Boolean(await readFile(`${made}.said`, "utf8")), said);
        assert.deepEqual(bytes(hex(elf)), bytes(theirs));
        same++;
      });
    }
    assert.ok(same > 10, `${same} for the ${chip}`);
  }
  await rm(folder, { recursive: true });
});

test("every library of the container is here, with what a sketch includes", { skip: !process.env.CI && "web/avr/ may be of before the last one" }, async () => {
  const lines = (await read("tools/avr-tools/Dockerfile")).matchAll(/^ {4}'([^@']+)@([^|']+)\|([^|']+)\|[^|']+' \\$/gm);
  const { version } = KEPT;
  const { libraries } = JSON.parse(await read(`web/avr/${version}/files.json`));
  const asked = [...lines].map(([, name, version, header]) => ({ name, version, header }));
  assert.ok(asked.length > 20);
  for (const { name, version, header } of asked) {
    const there = libraries.find((one) => one.name === name);
    assert.equal(there?.version, version, name);
    assert.ok(there.headers.includes(header), `${name} has no ${header}`);
  }
});

test("every sketch compiles, with nothing to warn of, and fits", async (t) => {
  for (const { chip, define, variant, flash } of BOARDS) {
    for (const path of examples.filter((path) => path.endsWith(".ino"))) {
      await t.test(`${path} for the ${chip}`, async () => {
        const { elf, said } = await all.compile(await read(`examples/${path}`), true, define, variant);
        assert.ok(elf, said);
        assert.equal(said, "");
        const { length } = bytes(hex(elf));
        assert.ok(length > 400 && length <= flash, `${length} bytes`);
      });
    }
  }
});

test("a sketch for a Mega has the pins, the ports and the room of a Mega", async () => {
  const on = ["ARDUINO_AVR_MEGA2560", "mega"];
  const pins = "void setup() { Serial1.begin(9600); Serial3.begin(9600); pinMode(53, OUTPUT); analogWrite(46, 9); }\n"
    + "void loop() { Serial1.println(analogRead(A15) + digitalPinToInterrupt(21)); digitalWrite(SDA, MOSI == 51); }\n";
  const mega = await all.compile(pins, true, ...on);
  assert.ok(mega.elf, mega.said);
  assert.equal(mega.said, "");
  // An Uno has no Serial1.
  assert.match((await all.compile(pins, true)).said, /'Serial1' was not declared/);
  // More than the whole memory and the whole flash of an Uno.
  const large = "const char much[30000] PROGMEM = {1};\nconst char more[30000] PROGMEM = {1};\nchar all[5000];\n"
    + "void setup() { Serial.begin(9600); }\n"
    + "void loop() { Serial.println(pgm_read_byte(much + millis() % 9) + pgm_read_byte(more + millis() % 9) + all[millis() % 9]); all[1]++; }\n";
  const fits = await all.compile(large, true, ...on);
  assert.ok(fits.elf, fits.said);
  assert.equal((await all.compile(large, true)).elf, null);
});

test("a sketch for a Nano has the pins of a Nano", async () => {
  const pins = "void setup() { Serial.begin(9600); Serial.println(NUM_ANALOG_INPUTS); }\n"
    + "#ifdef ARDUINO_AVR_NANO\nvoid loop() { Serial.println(analogRead(A7)); }\n#endif\n";
  const nano = await all.compile(pins, true, "ARDUINO_AVR_NANO", "eightanaloginputs");
  assert.ok(nano.elf, nano.said);
  assert.equal(nano.said, "");
  // For an Uno it has no loop(), and one that is not here is not guessed.
  assert.equal((await all.compile(pins, true)).elf, null);
  assert.match((await all.compile(pins, true, "ARDUINO_AVR_LEONARDO", "leonardo")).said, /no variant leonardo/);
});

test("a program of more than one file compiles", async () => {
  const main = '#include "pitches.h"\nvoid loop() { more(); other(); }\n';
  // As crates/app/src/firmware/files.rs makes them.
  const others = [
    ["pitches.h", '#line 4 "sketch.ino"\n#include <Servo.h>\n#define NOTE_A4 440\n#ifdef __cplusplus\nextern "C"\n#endif\nvoid count(void);\nvoid more();\n'],
    ["more.cpp", '#line 12 "sketch.ino"\n#include <Arduino.h>\n#include "pitches.h"\nvoid more() { tone(8, NOTE_A4); count(); }\n'],
    ["count.c", '#line 16 "sketch.ino"\nstatic int all;\nvoid count(void) { all++; }\n'],
    ["other.ino", '#line 19 "sketch.ino"\nServo arm;\nvoid setup() { arm.attach(9); }\nvoid other() {}\n'],
  ];
  const ino = await all.compile(main, true, undefined, undefined, others);
  assert.ok(ino.elf, ino.said);
  assert.equal(ino.said, "");
  const wrong = others.map(([name, body]) => [name, body.replace("all++", "none++").replace("other() {}", "other() { half(); }")]);
  const tab = await all.compile(main, true, undefined, undefined, wrong);
  assert.match(tab.said, /^sketch\.ino:21:16: error: 'half' was not declared/m);
  const apart = await all.compile(main, true, undefined, undefined, [...wrong.slice(0, 3), others[3]]);
  assert.match(apart.said, /^sketch\.ino:17:20: error: 'none' undeclared/m);
  const c = await all.compile('#include "lamp.h"\nint main(void) { lamp(); }\n', false, undefined, undefined,
    [["lamp.h", "void lamp(void);\n"], ["lamp.c", "void lamp(void) {}\n"]]);
  assert.ok(c.elf, c.said);
});

test("what is wrong is said of its line", async () => {
  const c = await all.compile("int main(void) {\n  return half;\n}\n", false);
  assert.equal(c.elf, null);
  assert.match(c.said, /^main\.c:2:10: error: 'half' undeclared/m);
  const ino = await all.compile("void setup() {}\nvoid loop() { half(); }\n", true);
  assert.match(ino.said, /^sketch\.ino:2:15: error: 'half' was not declared/m);
  const none = await all.compile("#include <PubSubClient.h>\nvoid setup() {}\nvoid loop() {}\n", true);
  assert.match(none.said, /^sketch\.ino:1:10: fatal error: PubSubClient\.h: No such file or directory/m);
  const main = await all.compile("int x;\n", false);
  assert.match(main.said, /undefined reference to `main'/);
  const large = await all.compile("char all[3000];\nint main(void) { return all[1]; }\n", false);
  assert.match(large.said, /not within region `data'|will not fit in region `/);
  assert.match(large.said, /data:/);
});
