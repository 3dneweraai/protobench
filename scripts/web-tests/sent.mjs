// A link an assistant gives opens the project it built, for whoever has it and
// nobody connected: `?from=<address>`. The server that answers at that address
// is played by the place the page itself comes from, which is this computer:
// nothing is asked of any other.

import { read, wait } from "../web-page.mjs";

export const order = 105;

const PATH = "/shared/5f0c9a/lamp";

export const test = async (web) => {
  const { evaluate } = web;
  const example = (name) => read(`examples/${name}`);
  // What a hosted `protobench mcp` answers at the link `show` gives.
  const bundle = async (folder, called) => JSON.stringify({
    format: 1,
    project: { ...JSON.parse(await example(`${folder}/${folder}.json`)), name: called },
    hex: await example(`${folder}/${folder}.hex`),
    code: "int main(void) { for (;;) {} }",
  });
  const from = `${web.page.replace(/\/$/, "")}${PATH}`;
  // Every address the page asks for a project, how, and what it is answered
  // once the answer is there: 0 until then, and -1 when none comes.
  await web.inEveryPage(`(() => {
    window.fetched = [];
    const real = window.fetch;
    window.fetch = (asked, ...rest) => {
      const answer = real(asked, ...rest);
      if (asked instanceof Request) {
        const one = [asked.url, asked.method, asked.cache, asked.credentials, 0];
        fetched.push(one);
        answer.then((got) => { one[4] = got.status; }, () => { one[4] = -1; });
      }
      return answer;
    };
  })()`);
  const fetched = async () => JSON.parse(await evaluate("JSON.stringify(window.fetched)"));
  // The page was told that the session is no more. It asks one question at a
  // time, so the one that is told so is the last it has asked.
  const ended = `window.fetched.some(([url, , , , code]) => url === ${JSON.stringify(from)} && code === 404)`;
  const title = (name) => `document.title.startsWith(${JSON.stringify(name)})`;
  const slow = { tries: 120, every: 500 };

  const own = JSON.parse(await read("examples/blink/blink.json"));
  own.parts[0].ohms = 330;
  // As the page itself writes it, which it does once the bench is there.
  const PROJECT = "localStorage.getItem('protobench.project')";
  await web.open({ project: own });
  await web.until(`${PROJECT} !== ${JSON.stringify(JSON.stringify(own))}`, "the page did not keep its project");
  const kept = await evaluate(PROJECT);

  web.forget();
  web.served.set(PATH, await bundle("crossing", "Crossing sent"));
  await web.open({ account: null, kept: { "protobench.project": kept }, search: `?from=${from}` });
  await web.until(title("Crossing sent"), "the link did not open its project", slow);
  await web.save("sent");
  // It was asked for with nothing that says who asks, and asking each time
  // whether it changed.
  const first = (await fetched()).filter(([url]) => url === from);
  if (!first.length || first.some((how) => `${how.slice(1, 4)}` !== "GET,no-cache,omit")) {
    throw new Error(`the project was asked for as ${JSON.stringify(first)}`);
  }
  // The link is a key to the session it is of: it does not stay where an
  // address is copied from. And what the page kept is still what it keeps.
  if ((await evaluate("location.search")) !== "") throw new Error("the link stays in the address of the page");
  if ((await evaluate(PROJECT)) !== kept) {
    throw new Error("a project that was only looked at was kept in place of the person's own");
  }

  // What is built next shows by itself.
  web.served.set(PATH, await bundle("melody", "Melody sent"));
  await web.until(title("Melody sent"), "the page did not follow what was built next", slow);
  await web.save("sent-next");

  // The session ends: what was built last stays, and it is asked no more.
  // Which question is the first to find it gone is not this test's to say:
  // one may be on its way while the session is taken away. So it waits for
  // the answer itself, and counts from there.
  web.served.set(PATH, null);
  await web.until(ended, "the page did not ask again after the session ended", slow);
  const asked = async () => (await fetched()).filter(([url]) => url === from).length;
  const before = await asked();
  // Long enough for it to have asked twice more.
  await wait(9000);
  await web.drawn(30);
  if ((await asked()) !== before) throw new Error("a session that ended is still asked for its project");
  if (!(await evaluate(title("Melody sent")))) throw new Error("what was built last went with its session");
  if ((await evaluate(PROJECT)) !== kept) throw new Error("what the page kept went with the session");
  if (web.asked.length) throw new Error(`GitHub was asked for ${web.asked[0].url} by a project that was only looked at`);

  // A link to a session that ended opens what the page would have opened.
  web.forget();
  await web.open({ account: null, kept: { "protobench.project": kept }, search: `?from=${from}` });
  await web.until(ended, "the link was not asked for", slow);
  await web.drawn(60);
  await web.save("sent-ended");
  if (!(await evaluate(title(own.name)))) throw new Error(`a link to nothing opened ${await evaluate("document.title")}`);

  // An address the page must not ask is asked for nothing: another computer
  // with nothing that says it is who it says, and what is no address.
  for (const bad of ["http://example.org/shared/5f0c9a/lamp", "javascript:alert(1)", "https://ada:secret@example.org/lamp"]) {
    web.forget();
    await web.open({ account: null, search: `?from=${bad}` });
    await web.drawn(40);
    // What the page asks of the place it comes from is its own.
    const all = (await fetched()).filter(([url]) => !url.startsWith(web.page));
    if (all.length || web.strays) throw new Error(`a link to ${bad} had the page ask for ${JSON.stringify(all)}`);
  }
  await web.save("sent-refused");
};
