// The circuit board comes up over the bench, and the page where it is ordered
// goes where the table says, with the size of the board. No factory is ever
// asked for anything: the buttons are read, and not clicked.

const same = (got, wanted, what) => {
  const [one, other] = [JSON.stringify(got), JSON.stringify(wanted)];
  if (one !== other) throw new Error(`the board: ${what} is ${one}, not ${other}`);
};

export const order = 97;

const ordered = async ({ call, evaluate, page, served }) => {
  const table = "/shop/links.json";
  let visits = 0;
  const visit = async (size) => {
    await call("Page.navigate", { url: `${page}shop/board.html?visit=${++visits}${size}` });
    for (let tries = 0; !(await evaluate(
      `location.search === "?visit=${visits}" && document.documentElement?.dataset.ready === "yes"`)); tries++) {
      if (tries > 50) throw new Error("the page where a board is ordered did not open");
      await new Promise((later) => setTimeout(later, 200));
    }
    return JSON.parse(await evaluate(`JSON.stringify({
      size: document.getElementById("sum").textContent,
      paid: document.getElementById("paid").hidden ? null : document.getElementById("paid").textContent,
      to: [...document.querySelectorAll("#list a")].map((a) => [a.href, a.rel]) })`));
  };
  await call("Page.navigate", { url: `${page}shop/board.html` });
  await evaluate("localStorage.clear(); localStorage.setItem('protobench.language', 'en')");
  const plain = await visit("#size=68.6x53.3");
  same(plain.size, "68.6 × 53.3 mm, two layers", "the size");
  same(plain.paid, null, "what is said over plain links");
  same(plain.to.length, 3, "how many factories there are");
  for (const [url, rel] of plain.to) {
    same([url.includes("68.6") && url.includes("53.3"), rel], [true, "noopener"], `a plain link, ${url}`);
  }
  // A size that is not one is not told, and goes to no factory.
  const odd = await visit("#size=68.6x5&more=1");
  same([odd.size, odd.to.every(([url]) => url.includes("100"))], ["Two layers", true], "what is said with no size");

  // One that pays is told once, and what is no link is left out.
  served.set(table, JSON.stringify({ factories: {
    one: { name: "One", region: "world", url: "https://one.test/?w={width}&h={height}" },
    two: { name: "Two", region: "br", url: "https://two.test/", paid: false },
    three: { name: "Three", region: "br", url: "javascript:alert(1)" },
    four: { name: "Four", region: "moon", url: "https://four.test/" } } }));
  const paid = await visit("#size=99.1x99.1");
  same(paid.to, [["https://one.test/?w=99.1&h=99.1", "sponsored noopener"], ["https://two.test/", "noopener"]], "the links of a table");
  same(paid.paid, "Ads: links that pay a commission", "what is said over one that pays");
  // Broken, or with none, there is still somewhere to go.
  for (const broken of [null, "{", "[]", '{"factories": 7}', '{"stores": {}}']) {
    served.set(table, broken);
    same((await visit("#size=68.6x53.3")).to.length, 3, `how many factories there are with the table ${broken}`);
  }
  served.delete(table);
  await evaluate("localStorage.clear()");
};

export const test = async (web) => {
  await ordered(web);
  // With the bench paused the picture stands still, but for the board.
  await web.open();
  await web.type(" ", "Space", 32);
  const before = await web.settled();
  await web.press("pcb");
  const board = await web.settled();
  await web.save("pcb", board);
  if (board === before) throw new Error("the button opened no board");
  if (web.asked.length) throw new Error("GitHub was asked for something");
};
