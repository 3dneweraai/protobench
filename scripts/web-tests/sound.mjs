// A buzzer plays a tune. A page starts muted, as browsers want: nothing is
// asked of the browser's sound until the loudspeaker is clicked.

import { read, wait } from "../web-page.mjs";

export const order = 80;

/// The five notes the tune is of, in hertz, a little under their names: a beat
/// of the chip is not quite a millionth of a second.
const TUNE = [261.6, 293.7, 329.6, 349.2, 392.0];

export const test = async (web) => {
  const { evaluate } = web;
  // Takes note of the sound the page asks the browser for: each note an
  // oscillator is given, and how loud each is to be.
  await web.inEveryPage(`
    window.sound = { contexts: [], notes: [], loud: [] };
    window.AudioContext = class extends window.AudioContext {
      constructor(...given) { super(...given); window.sound.contexts.push(this); }
    };
    for (const [name, kept] of [["setValueAtTime", "notes"], ["setTargetAtTime", "loud"]]) {
      const real = AudioParam.prototype[name];
      AudioParam.prototype[name] = function (value, ...rest) {
        window.sound[kept].push(value);
        return real.call(this, value, ...rest);
      };
    }
  `);
  await web.open({ project: JSON.parse(await read("examples/melody/melody.json")) });
  await wait(1500);
  if (await evaluate("sound.contexts.length")) throw new Error("the page sounds before a click");
  await web.press("sound");
  const isOfTheTune = `${JSON.stringify(TUNE)}.some((one) => Math.abs(note - one) < 1)`;
  await web.until(`sound.contexts.length === 1 && sound.contexts[0].state === "running"
    && sound.loud.some((loud) => loud > 0)
    && sound.notes.some((note) => ${isOfTheTune})`,
  "no tune after a click", { tries: 20, every: 500, tell: "JSON.stringify(sound)" });
  if (await evaluate(`sound.notes.some((note) => !${isOfTheTune})`)) {
    throw new Error(`a note that is not of the tune: ${await evaluate("JSON.stringify(sound.notes)")}`);
  }
  // A page that is not seen draws nothing: its last note does not go on.
  const seen = async (is, state) => {
    await evaluate(`Object.defineProperty(document, "hidden", { configurable: true, get: () => ${!is} });
      document.dispatchEvent(new Event("visibilitychange"))`);
    await web.until(`sound.contexts[0].state === "${state}"`,
      `the sound of a page ${is ? "seen again" : "not seen"} is not ${state}`, { tries: 10, every: 200 });
  };
  await seen(false, "suspended");
  await seen(true, "running");
  // Clicked again, it is quiet again.
  await web.press("sound");
  // The click counts from the frames after it, however long one takes here.
  await web.drawn(5);
  await evaluate("sound.loud.length = 0");
  await web.drawn(5);
  await web.until("sound.loud.length > 0", "muted, the page asks for nothing at all", { tell: "sound.contexts[0].state" });
  if (await evaluate("sound.loud.some((loud) => loud > 0)")) {
    throw new Error(`muted, it still sounds: ${await evaluate("JSON.stringify(sound.loud)")}`);
  }
  if (web.asked.length) throw new Error(`GitHub was asked for ${web.asked[0].url} too soon`);
};
