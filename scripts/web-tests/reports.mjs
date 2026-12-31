// The bench breaks, on purpose: the page says so and shows the report, and
// nothing goes before the person says so.

import { carries } from "../web-page.mjs";

export const order = 120;

/// A place to send it to, made up for this.
const POST = { url: "https://reports.example/api/7/envelope/?k=1", alone: "the report", whole: "all" };

export const test = async (web) => {
  const { call, evaluate } = web;
  const seen = (what) => evaluate(`document.querySelector("#stopped ${what}")?.textContent`);
  const click = async (what) => {
    await evaluate(`document.querySelector("#stopped ${what}").click()`);
    await web.drawn(5);
  };
  const photograph = async (name) => {
    for (const [scheme, width, height] of [["dark", 1280, 800], ["light", 390, 760]]) {
      const features = [{ name: "prefers-color-scheme", value: scheme }];
      await call("Emulation.setEmulatedMedia", { features });
      await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
      await web.drawn(5);
      await web.save(`${name}-${scheme}`);
    }
    await call("Emulation.clearDeviceMetricsOverride");
  };

  // It has the calls it was in and nothing that says where the page is or
  // whose. A build with nowhere to send it does not offer to.
  await web.open();
  await evaluate(`{
    const real = window.protobenchStopped;
    window.protobenchStopped = (given) => { window.given = given; real(given); };
  }`);
  await evaluate(`import("${web.page}pkg/protobench.js").then((bench) => {
    try { bench.break_for_a_test(); } catch {}
  })`);
  const given = JSON.parse((await evaluate("window.given")) ?? "null");
  if (!given) throw new Error("the page did not hear that the bench broke");
  const letter = await seen("pre");
  for (const there of ["broken on purpose, for a test", "break_for_a_test", '"environment": "web"']) {
    if (!letter?.includes(there)) throw new Error(`${there} is not in the report: ${letter}`);
  }
  for (const secret of ["127.0.0.1", "wasm://", web.account.token]) {
    if (letter.includes(secret)) throw new Error(`${secret} is in the report: ${letter}`);
  }
  // In a build of the site there is a real place to send it, and nobody has
  // said yes.
  await web.drawn(20);
  if (web.strays || web.asked.length) {
    throw new Error("the page asked for something when it broke, before the person said so");
  }
  if (!!given.post !== !!process.env.SENDS_REPORTS) {
    throw new Error("whether this build sends reports is not what was asked of it");
  }
  if (!given.post && (await seen(".main"))) throw new Error("a build with nowhere to send it offers to send it");
  await photograph("stopped");

  // The same from a build that sends. Nothing goes until Send, and what goes
  // is what was shown.
  const breaks = async (more) => {
    web.forget();
    await web.open();
    web.answer = () => ({ code: 200, body: {} });
    const again = JSON.stringify(JSON.stringify({ ...given, post: POST, ...more }));
    await evaluate(`window.protobenchStopped(${again})`);
    await web.drawn(5);
  };
  const reports = () => web.asked.filter((one) => one.url.startsWith("https://reports.example/"));
  await breaks({});
  await click("summary");
  await click("input");
  if ((await seen("pre")) !== given.whole) throw new Error("what goes with the project is not shown");
  await photograph("asks");
  await click("input");
  if (reports().length) throw new Error("a report went before the person said so");
  await click(".main");
  await web.comes(() => reports().length, "the report was not sent");
  await web.until(`document.querySelector("#stopped [role=status]")?.textContent === ${JSON.stringify(given.words.sent)}`,
    "the page does not say it was sent");
  const [one, ...more] = reports();
  if (more.length || one?.method !== "POST" || one.url !== POST.url || one.postData !== POST.alone) {
    throw new Error(`what was sent is not what was shown: ${JSON.stringify(reports())}`);
  }
  if (["referer", "cookie", "authorization"].some((name) => carries(one, name))) {
    throw new Error("a report says where it comes from");
  }
  if (web.leaves.some((leave) => leave.url === POST.url)) throw new Error("a report asked leave first");
  // Told before to send them without asking, it does, and not the project.
  await breaks({ always: true });
  await web.comes(() => reports().length, "a report that was to go by itself did not");
  await web.drawn(10);
  if (reports().length !== 1 || reports()[0].postData !== POST.alone) {
    throw new Error(`a report that was to go by itself did not: ${JSON.stringify(reports())}`);
  }
  // Breaking is an error the page logs, and what was asked for.
  web.errors.length = 0;
};
