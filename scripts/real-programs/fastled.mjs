// The examples of FastLED.

import { all, eight, in_place, nothing, says, see, shelf, shine, strip, wait } from "./with.mjs";

const { lists, library } = shelf();
const fast = library("fastled", "FastLED", "https://github.com/FastLED/FastLED", "de02bc1829df15a13babe88f457e2316fb3e2e39", "MIT");

/// What the eight lights of a strip show.
const shows = (colors, within, id = "L1") => see({ [id]: { colors } }, within);
/// One of them lit, and the others dark.
const alone = (n, color) => Array.from({ length: 8 }, (_, at) => (at === n ? color : "off"));
const lit = (within) => see({ L1: "lit" }, within);
const teensy = ["is for a Teensy", "é para um Teensy"];
const clocked = ["the bench has no lights with a wire for the clock, as the APA102", "a bancada não tem luzes com fio de relógio, como as APA102"];
const white = ["the bench has no lights with a white of their own", "a bancada não tem luzes com branco próprio"];

const color = { parts: [{ id: "D1", kind: "rgb_led" }, ...["R", "G", "B"].map((c) => ({ id: `R${c}`, kind: "resistor", ohms: 220 }))],
  nets: [["GND", "D1.-"], ...[["R", 5], ["G", 6], ["B", 3]].flatMap(([c, pin]) => [[`D${pin}`, `R${c}.1`], [`R${c}.2`, `D1.${c}`]])] };
fast("AnalogOutput", color, [see({ D1: { color: "red" } }, "400 ms"), see({ D1: { color: "green" } }, "700 ms"), see({ D1: { color: "blue" } }, "700 ms"), see({ D1: "dark" }, "700 ms"), see({ D1: { color: "red" } }, "700 ms"), see({ D1: { color: "green" } }, "3 s")]);
for (const name of ["Apa102HD", "Apa102HDOverride"]) fast.lacks(name, ...clocked);
fast("Blink", strip("D3"), [shine("#ff0000", "100 ms", 1), shine("off", "600 ms"), shine("#ff0000", "600 ms", 1)]);
fast.not("_bugs/1653_S3_Apa102_Hardware_Pins", "is for an ESP32-S3", "é para um ESP32-S3");
fast("ColorPalette", strip("D5"), [see({ L1: "dark" }), lit("4 s")], eight(50));
fast("ColorTemperature", strip("D3"), [wait("3500 ms"), lit("1 s")], eight(60));
// It gives red first, and the strip takes green first.
fast("Cylon", strip("D2"), [says("resetting"), lit("1 s")], eight(64));
fast("DemoReel100", strip("D3"), [see({ L1: "dark" }), lit("4 s")], eight(64));
for (const name of ["Esp32Rmt51", "EspI2SDemo"]) fast.not(name, "is for an ESP32", "é para um ESP32");
for (const name of ["Fire2012", "Fire2012WithPalette"]) fast(name, strip("D5"), [see({ L1: "dark" }), lit("4 s")], eight(30));
fast("FirstLight", strip("D3"), [see({ L1: "dark" }), ...[0, 1, 2, 7].map((n) => shows(alone(n, "#ffffff"), n ? "600 ms" : "3 s")), shine("off", "300 ms")], eight(60));
const [three, four] = [[2, 3, 4], [4, 5, 6, 7]].map((pins) => all(...pins.map((pin, n) => strip(`D${pin}`, `L${n + 1}`))));
const goes = (id, color, within) => [0, 3, 7].map((n, at) => shows(alone(n, color), at ? "600 ms" : within, id));
fast("Multiple/ArrayOfLedArrays", three, [...goes("L1", "#ff0000", "1 s"), ...goes("L2", "#ff0000", "7 s"), ...goes("L3", "#ff0000", "7 s")], eight(60));
fast("Multiple/MirroringSample", four, [see(Object.fromEntries([1, 2, 3, 4].map((n) => [`L${n}`, { colors: alone(5, "#ff0000") }])), "2 s")], eight(60));
fast("Multiple/MultiArrays", all(...[10, 11, 12].map((pin, n) => strip(`D${pin}`, `L${n + 1}`))),
  [see({ L1: { colors: alone(5, "#ff0000") }, L2: { colors: alone(5, "#008000") }, L3: { colors: alone(5, "#0000ff") } }, "2 s")], eight(60));
fast("Multiple/MultipleStripsInOneArray", three, [...goes("L1", "#ff0000", "1 s"), ...goes("L2", "#ff0000", "7 s"), ...goes("L3", "#ff0000", "7 s")], eight(60));
for (const name of ["Multiple/OctoWS2811Demo", "OctoWS2811", "Ports/PJRCSpectrumAnalyzer", "SmartMatrix"]) fast.not(name, ...teensy);
fast.not("Multiple/ParallelOutputDemo", "is for an Arduino Due or a Teensy", "é para um Arduino Due ou um Teensy");
for (const [name, pin] of [["Noise", "D2"], ["NoisePlayground", "D2"], ["NoisePlusPalette", "D3"]]) fast(name, strip(pin), [see({ L1: "dark" }), lit("4 s")], eight(256));
fast("Pacifica", strip("D3"), [see({ L1: "dark" }), lit("4 s")], eight(60));
// It holds the library to what the board says of each pin.
fast("Pintest", nothing, [says(["resetting!", "0", "Pin 0: Port valid & mask valid.", "Pin 13: Port valid & mask valid."], "7 s"), says("------", "5 s")]);
fast("Pride2015", strip("D3"), [see({ L1: "dark" }), lit("4 s")], eight(200));
// It only asks for the lights once its line for them is no comment.
fast("RGBCalibrate", nothing, [wait("3 s"), see({ problems: "none" })], { isQuiet: true });
fast("RGBSetDemo", strip("D2"), [lit("1 s")], eight(40));
for (const name of ["RGBWEmulated", "RGBW"]) fast.lacks(name, ...white);
fast("TwinkleFox", strip("D3"), [see({ L1: "dark" }), lit("6 s")], eight(100));
fast("XYMatrix", strip("D3"), [lit("2 s")], eight(256));

export default lists;
