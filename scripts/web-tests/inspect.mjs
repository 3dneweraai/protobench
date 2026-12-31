// The chip can be looked into: with the bench paused the picture stands still,
// and one instruction more changes what is shown of it.

export const order = 50;

export const test = async (web) => {
  await web.open();
  await web.type("i", "KeyI", 73);
  await web.type(" ", "Space", 32);
  // The hand is over the button before the first picture, as after it.
  const next = [(await web.evaluate("innerWidth")) - 146, 129];
  await web.click(next);
  const still = await web.settled();
  if ((await web.settled()) !== still) throw new Error("a paused bench does not stand still");
  await web.click(next);
  const stepped = await web.settled();
  await web.save("inside", stepped);
  if (stepped === still) throw new Error("an instruction more changed nothing that is shown");
};
