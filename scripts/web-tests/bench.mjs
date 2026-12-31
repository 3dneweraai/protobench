// With an account the bench is there to be used: it draws, and it runs.

import { wait } from "../web-page.mjs";

export const order = 30;

export const test = async (web) => {
  await web.open();
  // Two pictures half a blink apart: something has to have changed.
  const pictures = new Set();
  let shot;
  for (let n = 0; n < 6; n++) {
    await wait(700);
    shot = await web.shoot();
    pictures.add(shot);
  }
  await web.save("", shot);
  if (pictures.size < 2) throw new Error("the picture never changes");
  // An example as it comes is nobody's to publish.
  if (web.asked.length) throw new Error(`GitHub was asked for ${web.asked[0].url} with nothing built`);
};
