// Ctrl+K is the palette's, and not the browser's. Opened, it asks GitHub for
// the projects of the person, who has none here.

export const order = 60;

const OWN = "https://api.github.com/search/repositories?q=topic%3Aprotobench%20user%3Aada&";
const BENCH = "https://api.github.com/repos/ada/";

export const test = async (web) => {
  await web.open();
  web.answer = () => ({ code: 200, body: { total_count: 0, items: [] } });
  // Paused, nothing but the palette changes the picture.
  await web.type(" ", "Space", 32);
  // The caret blinks in the field at the top, so only what is under it is
  // looked at.
  const [width, height] = JSON.parse(await web.evaluate("JSON.stringify([innerWidth, innerHeight])"));
  const list = { x: 0, y: height / 2, width, height: height / 2 };
  const before = await web.settled(list);
  await web.evaluate(`addEventListener("keydown", (event) => { window.taken = event.defaultPrevented; }, true)`);
  await web.type("k", "KeyK", 75, { ctrl: true });
  if (!(await web.evaluate("window.taken"))) throw new Error("the browser keeps Ctrl+K for itself");
  const palette = await web.settled(list);
  await web.save("palette");
  if (palette === before) throw new Error("Ctrl+K opened nothing");
  await web.type("Escape", "Escape", 27);
  // The name of the project asks whether that one is there, when it does.
  const asked = web.asked.map(({ url }) => url).filter((url) => !url.startsWith(BENCH));
  if (asked.length !== 1 || !asked[0].startsWith(OWN)) {
    throw new Error(`the palette asked GitHub for ${JSON.stringify(asked)}`);
  }
};
