// The project is built for real step by step in the page too, by the keys, and
// how far it is built is there on the next visit.

import { read } from "../web-page.mjs";

export const order = 97;

const AT = "Number((localStorage.getItem('protobench.assembly') ?? '').split(' ')[1] ?? 0)";

export const test = async (web) => {
  const project = JSON.parse(await read("examples/volume/volume.json"));
  await web.open({ project });
  const steps = async (count, key, code, number) => {
    for (let n = 0; n < count; n++) {
      await web.type(key, code, number);
      await web.drawn(3);
    }
  };
  const before = await web.settled();
  await web.type("m", "KeyM", 77);
  await web.drawn(5);
  const first = await web.settled();
  await web.save("", first);
  if (first === before) throw new Error("the key opened nothing");

  await steps(9, "ArrowRight", "ArrowRight", 39);
  await steps(1, "ArrowLeft", "ArrowLeft", 37);
  await web.until(`${AT} === 8`, "the steps are not counted", { tell: AT });
  const eighth = await web.settled();
  await web.save("on", eighth);
  if (eighth === first) throw new Error("the bench is the same after eight steps");

  // The same visit again goes on from there, on a phone as well.
  await web.call("Emulation.setDeviceMetricsOverride",
    { width: 390, height: 760, deviceScaleFactor: 2, mobile: true });
  await web.reload();
  await web.type("m", "KeyM", 77);
  await web.drawn(5);
  await steps(1, "ArrowRight", "ArrowRight", 39);
  await web.until(`${AT} === 9`, "it did not go on from where it was left", { tell: AT });
  await web.save("phone", await web.settled());

  // To the end, where it runs: something changes with nobody touching it.
  await steps(60, "ArrowRight", "ArrowRight", 39);
  await web.save("done", await web.settled());
  if (web.asked.length) throw new Error("GitHub was asked for something");
};
