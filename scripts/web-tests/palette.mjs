// Ctrl+K is the palette's, and not the browser's. Opened, it asks GitHub for
// the projects of the person, who has none here.

export const order = 60;

const OWN = "https://api.github.com/search/repositories?q=topic%3Aprotobench%20user%3Aada&";

export const test = async (web) => {
  await web.open();
  web.answer = () => ({ code: 200, body: { total_count: 0, items: [] } });
  // Paused, nothing but the palette changes the picture.
  await web.type(" ", "Space", 32);
  const before = await web.settled();
  if ((await web.settled()) !== before) throw new Error("a paused bench does not stand still");
  await web.evaluate(`addEventListener("keydown", (event) => { window.taken = event.defaultPrevented; }, true)`);
  await web.type("k", "KeyK", 75, { ctrl: true });
  if (!(await web.evaluate("window.taken"))) throw new Error("the browser keeps Ctrl+K for itself");
  const palette = await web.settled();
  await web.save("palette", palette);
  if (palette === before) throw new Error("Ctrl+K opened nothing");
  await web.type("Escape", "Escape", 27);
  if (web.asked.length !== 1 || !web.asked[0].url.startsWith(OWN)) {
    throw new Error(`the palette asked GitHub for ${JSON.stringify(web.asked.map((a) => a.url))}`);
  }
};
