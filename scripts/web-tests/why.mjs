// "Why doesn't it work?" opens with its key, says of an LED the wrong way
// around what it does not say of one that works, and closes with the same key.

import { read, wait } from "../web-page.mjs";

export const order = 55;

export const test = async (web) => {
  const works = JSON.parse(await read("examples/blink/blink.json"));
  const backwards = structuredClone(works);
  backwards.parts.find((part) => part.kind === "led").legs.reverse();

  // Only where the panel comes up: beside the name of the project it is told
  // whether it was sent to GitHub, which happens when it happens.
  const panel = async () => {
    await wait(1500);
    const wide = await web.evaluate("innerWidth");
    return web.shoot({ x: wide - 300, y: 66, width: 290, height: 380 });
  };
  // GitHub does not answer: that it does not know who asks would close the
  // bench.
  web.answer = () => new Promise(() => {});
  const told = [];
  for (const project of [works, backwards]) {
    await web.open({ project });
    // Paused, nothing but the panel changes the picture.
    await web.type(" ", "Space", 32);
    const before = await panel();
    if ((await panel()) !== before) throw new Error("a paused bench does not stand still");
    await web.type("w", "KeyW", 87);
    told.push(await panel());
    await web.save(project === works ? "why-works" : "why-backwards");
    if (told.at(-1) === before) throw new Error("W opened nothing");
    await web.type("w", "KeyW", 87);
    if ((await panel()) !== before) throw new Error("W did not close it");
  }
  if (told[0] === told[1]) throw new Error("it says the same of an LED that is backwards");
};
