// A program built elsewhere, let go over the page, becomes the program of the
// project, the crossing here, and is still it on the next visit: a page that
// came back to the program of the example would have forgotten what it kept.

import { wait } from "../web-page.mjs";

export const order = 70;

const PROGRAM = "JSON.parse(localStorage.getItem('protobench.program') ?? '{}')";

export const test = async (web) => {
  await web.open();
  const hex = new URL("../../examples/blink/blink.hex", import.meta.url).pathname;
  const data = { items: [], files: [hex], dragOperationsMask: 1 };
  for (const type of ["dragEnter", "dragOver", "drop"]) {
    await web.call("Input.dispatchDragEvent", { type, x: 640, y: 400, data });
  }
  const taken = `${PROGRAM}.firmware === 'crossing.hex' && ${PROGRAM}.hex?.startsWith(':')`;
  await web.until(taken, "the program dropped on the page was not taken", { tries: 20, every: 500 });
  const dropped = await web.evaluate(`${PROGRAM}.hex`);
  await web.reload();
  await wait(1500);
  if ((await web.evaluate(`${PROGRAM}.hex`)) !== dropped) {
    throw new Error("the program dropped on the page was not kept between visits");
  }
};
