// The run is recorded in a page too: the line comes under the bench, and goes
// away with the button that brought it.

import { wait } from "../web-page.mjs";

export const order = 32;

export const test = async (web) => {
  await web.open();
  const before = await web.settled();
  await web.press("timeline");
  await wait(1500);
  const shown = await web.shoot();
  if (shown === before) throw new Error("nothing came of recording the run");
  await web.save("timeline", shown);
  await web.press("timeline");
  await web.drawn(5);
  if (web.asked.length) throw new Error(`GitHub was asked for ${web.asked[0].url}`);
};
