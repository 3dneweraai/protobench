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
  // By its words: where its button is depends on the room there is. The caret
  // blinks in the field of the palette, and a slow machine never sees it twice
  // the same: what is typed is waited for by the frames it takes, and the
  // window stands still again once the palette is gone.
  const isWriting = `document.activeElement?.tagName === "INPUT"`;
  const record = async () => {
    await web.type("k", "KeyK", 75, { ctrl: true });
    await web.until(isWriting, "the palette did not open", { tries: 240 });
    for (const letter of "rewind") {
      const key = letter.toUpperCase();
      await web.type(letter, `Key${key}`, key.charCodeAt(0));
    }
    await web.drawn(5);
    await web.type("Enter", "Enter", 13);
    await web.until(`!(${isWriting})`, "the palette found nothing to do", { tries: 240 });
    return web.settled();
  };
  const shown = await record();
  await web.save("timeline", shown);
  if (shown === before) throw new Error("nothing came of recording the run");
  if ((await record()) !== before) throw new Error("the window is not as it was once the recording stops");
};
