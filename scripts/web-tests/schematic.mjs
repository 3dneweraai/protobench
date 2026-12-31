// The schematic opens at the first click on its button, while the project is on
// its way to GitHub too, and goes away at the next.

import { read, wait } from "../web-page.mjs";

export const order = 95;

/// Where it is, over the list of the parts, which nothing else changes.
const BESIDE = { x: 30, y: 200, width: 240, height: 300 };

export const test = async (web) => {
  const project = JSON.parse(await read("examples/blink/blink.json"));
  project.parts[0].ohms = 330;
  await web.open({ project });
  // GitHub does not answer before the clicks are done, however long they take.
  let letGo;
  const clicked = new Promise((done) => (letGo = done));
  web.answer = async () => {
    await clicked;
    return { code: 401, body: { message: "Bad credentials" } };
  };
  await web.type(" ", "Space", 32);
  for (let tries = 0; !web.asked.length; tries++) {
    if (tries > 60) throw new Error("the project was not sent to GitHub");
    await wait(1000);
  }
  // What is there once it stands still: a panel takes some frames to come.
  const still = async () => {
    let shot = await web.shoot(BESIDE);
    for (let tries = 0; tries < 40; tries++) {
      await web.drawn(5);
      const next = await web.shoot(BESIDE);
      if (next === shot) return shot;
      shot = next;
    }
    throw new Error("a paused bench does not stand still");
  };
  const before = await still();
  await web.press("schematic");
  await web.drawn(5);
  const open = await still();
  await web.save("schematic");
  if (open === before) throw new Error("the first click opened nothing");
  await web.press("schematic");
  await web.drawn(5);
  if ((await still()) === open) throw new Error("the second click did not put it away");
  if (web.asked.length !== 1) throw new Error("the save was over before the clicks were");
  letGo();
};
