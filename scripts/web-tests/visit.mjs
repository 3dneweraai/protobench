// A link opens a project for whoever has it, with nobody connected. The API
// has answered this address enough for now, as it does a whole classroom
// behind one: the files come from where GitHub serves them as they are, which
// answers a page only if no leave is asked for.

import { carries, read, wait } from "../web-page.mjs";

export const order = 100;

const RAW = "https://raw.githubusercontent.com/";

export const test = async (web) => {
  const { evaluate } = web;
  const example = (name) => read(`examples/crossing/${name}`);
  const shared = { ...JSON.parse(await example("crossing.json")), name: "Crossing of Grace" };
  const files = { "project.json": JSON.stringify(shared), "crossing.hex": await example("crossing.hex") };
  const ofGrace = ({ url }) => {
    if (!url.startsWith(RAW)) return { code: 403, body: { message: "API rate limit exceeded for 203.0.113.7." } };
    const file = url.slice(RAW.length).match(/^grace\/crossing\/HEAD\/(.+)$/)?.[1];
    return file in files ? { code: 200, body: files[file] } : { code: 404, body: "404: Not Found" };
  };
  const own = JSON.parse(await read("examples/blink/blink.json"));
  own.parts[0].ohms = 330;
  // As the page itself writes it, which it does once the bench is there.
  const PROJECT = "localStorage.getItem('protobench.project')";
  await web.open({ project: own });
  await web.until(`${PROJECT} !== ${JSON.stringify(JSON.stringify(own))}`, "the page did not keep its project");
  const kept = await evaluate(PROJECT);
  web.forget();
  web.answer = ofGrace;
  await web.open({ account: null, kept: { "protobench.project": kept }, search: "?open=grace/crossing" });
  for (let tries = 0; !(await evaluate("document.title")).startsWith("Crossing of Grace"); tries++) {
    if (tries > 40) throw new Error(`the link did not open its project: ${web.asked.map((a) => a.url)}`);
    await wait(500);
  }
  await web.save("link");
  const got = web.asked.slice(0, 3).map((a) => a.url);
  const wanted = [
    "https://api.github.com/repos/grace/crossing/contents/project.json",
    `${RAW}grace/crossing/HEAD/project.json`,
    `${RAW}grace/crossing/HEAD/crossing.hex`,
  ];
  if (JSON.stringify(got) !== JSON.stringify(wanted)) {
    throw new Error(`GitHub was asked ${JSON.stringify(got)}, not ${JSON.stringify(wanted)}`);
  }
  if (web.asked.some((request) => carries(request, "authorization"))) {
    throw new Error("a link was opened with something signed");
  }
  const plain = web.asked.filter((request) => request.url.startsWith(RAW));
  if (plain.some((request) => carries(request, "x-github-api-version"))
    || web.leaves.some((leave) => leave.url.startsWith(RAW))) {
    throw new Error("a file was asked for in a way its host does not answer a page");
  }
  // The address still names the project, to be copied and sent on, and what
  // the page kept from last time is still what it keeps.
  if ((await evaluate("location.search")) !== "?open=grace/crossing") {
    throw new Error("the address no longer names the project it shows");
  }
  if ((await evaluate(PROJECT)) !== kept) {
    throw new Error("a project that was only looked at was kept in place of the person's own");
  }

  // A link that names no repository asks GitHub for nothing.
  web.forget();
  await web.open({ account: null, search: "?open=grace/../crossing" });
  await web.drawn(20);
  await web.save("no-link");
  if (web.asked.length) throw new Error(`GitHub was asked for ${web.asked[0].url} by a link that names nothing`);
};
