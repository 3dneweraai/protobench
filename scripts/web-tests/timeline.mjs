// The run is recorded in a page too: the line comes under the bench, and goes
// away with the action that brought it.

export const order = 32;

export const test = async (web) => {
  await web.open();
  // The palette asks for the projects of the person, who has none here.
  web.answer = () => ({ code: 200, body: { total_count: 0, items: [] } });
  // Paused, nothing but the line changes the picture.
  await web.type(" ", "Space", 32);
  const before = await web.settled();
  // By its words: where its button is depends on the room there is.
  const record = async () => {
    await web.type("k", "KeyK", 75, { ctrl: true });
    await web.settled();
    for (const letter of "rewind") {
      const key = letter.toUpperCase();
      await web.type(letter, `Key${key}`, key.charCodeAt(0));
    }
    await web.settled();
    await web.type("Enter", "Enter", 13);
    return web.settled();
  };
  const shown = await record();
  await web.save("timeline", shown);
  if (shown === before) throw new Error("nothing came of recording the run");
  if ((await record()) === shown) throw new Error("the line stays when the recording stops");
};
