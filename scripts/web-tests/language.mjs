// The page speaks the language picked on the bench, not the one of the
// browser.

export const order = 110;

export const test = async (web) => {
  const spoken = "document.documentElement.lang";
  await web.open({ account: null });
  const other = (await web.evaluate(spoken)) === "pt" ? "en" : "pt";
  await web.open({ account: null, kept: { "protobench.language": other } });
  if ((await web.evaluate(spoken)) !== other) {
    throw new Error("the page does not speak the language that was picked");
  }
};
