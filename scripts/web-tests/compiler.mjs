// Somebody with nothing installed changes a line of the blink in the page and
// builds it: the LED follows the new timing, with nothing asked of any other
// place. An error is said of its line, in the language of the page, a sketch
// with a library runs too, and with no compiler to be reached the code stays
// as it was written and the page says why nothing was built.

import { read, wait } from "../web-page.mjs";

export const order = 75;

const SEEN = (part) => `import("./pkg/protobench.js").then((bench) => bench.seen_by_a_test("${part}"))`;
const SKETCH = `#include <Servo.h>

Servo arm;

void setup() { pinMode(8, OUTPUT); arm.attach(9); }

void loop() {
  // Half a second on, and half off.
  bool on = millis() % 1000 < 500;
  digitalWrite(8, on);
  arm.write(on ? 0 : 180);
}
`;
const PROGRAM = "JSON.parse(localStorage.getItem('protobench.program') ?? '{}')";

/// Somewhere in the first lines of the code, in the panel of the files.
const TEXT = [300, 200];

export const test = async (web) => {
  const seen = async (part = "D1") => JSON.parse(await web.evaluate(SEEN(part)));

  /// Puts the cursor in the text, and opens the panel if it is not.
  const open = async (name, more = {}) => {
    const project = JSON.parse(await read(`examples/${name}/${name}.json`));
    await web.open({ project, kept: more });
    await seen();
    await web.press("files");
    for (let tries = 0; !(await seen()).text; tries++) {
      if (tries > 120) throw new Error("the code is not shown");
      await wait(500);
    }
    // The panel comes in with a movement.
    await wait(1000);
    await web.drawn(3);
  };
  const press = async (key, code, number, times = 1, more) => {
    for (let n = 0; n < times; n++) await web.type(key, code, number, more);
  };
  /// Goes to the end of a line of the text, counted from one.
  const goTo = async (line) => {
    await web.click(TEXT);
    await press("Home", "Home", 36, 1, { ctrl: true });
    await press("ArrowDown", "ArrowDown", 40, line - 1);
    await press("End", "End", 35);
  };
  const write = async (text) => { for (const key of text) await web.type(key, "", key.toUpperCase().charCodeAt(0)); };
  /// Changes the text of a line, as a person does: takes away what is after
  /// `before` and writes the rest.
  const change = async (line, from, to) => {
    const { text } = await seen();
    const was = text.split("\n")[line - 1];
    const at = was.indexOf(from);
    if (at < 0) throw new Error(`line ${line} is ${was}`);
    await goTo(line);
    await press("Backspace", "Backspace", 8, was.length - at);
    const will = was.slice(at).replace(from, to);
    await write(will);
    await web.drawn(3);
    const now = (await seen()).text.split("\n")[line - 1];
    if (now !== was.slice(0, at) + will) throw new Error(`the line became ${now}`);
  };
  /// Puts this in the place of all the text, as somebody does with a sketch of
  /// a tutorial.
  const paste = async (text) => {
    await web.click(TEXT);
    await press("a", "KeyA", 65, 1, { ctrl: true });
    await web.evaluate(`{ const clipboardData = new DataTransfer();
      clipboardData.setData("text/plain", ${JSON.stringify(text)});
      document.activeElement.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true })); }`);
    await web.drawn(3);
    if ((await seen()).text !== text) throw new Error("the text was not pasted");
  };
  const build = async () => {
    const { built } = await seen();
    await web.type("Enter", "Enter", 13, { ctrl: true });
    for (let tries = 0; tries < 400; tries++) {
      await wait(250);
      const now = await seen();
      if (now.built > built) return now;
    }
    throw new Error("the build did not begin, or did not end");
  };
  /// How long the light takes from one time it comes on to the next, in the
  /// seconds of the bench. A slow machine sees it ten times in one of those:
  /// it is counted over as much as makes that little.
  const period = async (part = "D1") => {
    let light = [];
    for (let tries = 0; tries < 240; tries++) {
      for (const [at, shines] of (await seen(part)).light) {
        // It was turned on again.
        if (light.length && at < light.at(-1)[0]) light = [];
        light.push([at, shines]);
      }
      const on = light.filter(([, now], n) => n && now > 0.5 && light[n - 1][1] <= 0.5).map(([at]) => at);
      const all = on.at(-1) - on[0];
      if (all >= 1.5) return all / (on.length - 1);
      await wait(250);
    }
    throw new Error("the light does not come on and off");
  };
  const near = (is, wanted, why) => {
    if (Math.abs(is - wanted) > 0.15 * wanted) throw new Error(`${why}: ${is.toFixed(2)} s and not ${wanted} s`);
  };

  // A project that changes goes to GitHub by itself. Here it is away, and the
  // person goes on being who they are.
  web.answer = () => ({ code: 503, body: {} });
  await open("blink");
  near(await period(), 0.5, "the blink of the example");
  await web.save("code");
  const line = (await seen()).text.split("\n").findIndex((line) => line.includes("ms == 499")) + 1;
  await change(line, "499", "1999");
  await web.save("code-changed");
  const began = Date.now();
  const { said } = await build();
  console.log(`built in ${((Date.now() - began) / 1000).toFixed(1)} s, the first time`);
  await web.save("code-built");
  if (said) throw new Error(`the compiler said ${said}`);
  near(await period(), 2, "the light after the change");
  if (!(await web.evaluate(`${PROGRAM}.source?.text.includes("ms == 1999")`))) throw new Error("what was built is not kept");

  // What is wrong is said of its line, and the light goes on as it was.
  await change(line, "1999", "nine");
  const wrong = await build();
  if (!wrong.said.includes(`main.c:${line}:`) || !wrong.said.includes("nine")) throw new Error(`the error is ${wrong.said}`);
  await web.save("code-wrong");
  near(await period(), 2, "the light with an error in the code");

  // With no compiler to be reached nothing is lost, and it is asked again.
  const tool = "/avr/" + (await read("web/compiler/kept.js")).match(/version: "([^"]+)"/)[1] + "/cc1plus.wasm.gz";
  web.served.set(tool, null);
  await open("blink", { "protobench.language": "pt" });
  await paste(SKETCH);
  const none = await build();
  if (!/^O compilador não pôde ser buscado/.test(none.said)) throw new Error(`with no compiler it says ${none.said}`);
  if (none.text !== SKETCH) throw new Error("the code was lost with the compiler");
  await web.save("code-unreachable");
  near(await period(), 0.5, "the light with no compiler");
  web.served.delete(tool);

  // A sketch, with a library, once there is one.
  const sketch = await build();
  if (sketch.said) throw new Error(`the compiler said ${sketch.said}`);
  await web.save("code-sketch");
  near(await period(), 1, "the light of the sketch");
  await paste(SKETCH.replace("millis()", "milis()"));
  const typo = await build();
  if (!typo.said.includes("sketch.ino:9:") || !typo.said.includes("milis")) throw new Error(`the error is ${typo.said}`);
};
