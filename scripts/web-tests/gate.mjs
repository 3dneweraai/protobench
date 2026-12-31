// With nobody connected the bench is behind glass, and GitHub is not asked for
// anything.

export const order = 20;

export const test = async (web) => {
  await web.open({ account: null });
  await web.save("gate");
  if (web.asked.length) throw new Error(`GitHub was asked for ${web.asked[0].url} with no account`);
};
