// The page where parts are bought, which needs nothing built: that it shows
// the list of its address, that each button goes where the table says, and
// that it still sells with a table that is missing or broken. No store is ever
// asked for anything: the buttons are read, and not clicked.

import { execFile } from "node:child_process";
import { readFile, writeFile } from "node:fs/promises";

import { cost, estimate, isFresh, looked, range, read } from "../../web/shop/prices.js";
import { blank, check } from "../check-prices.mjs";

const LIST = "uno=1&breadboard=1&resistor:220%20%CE%A9=5&resistor:10%20k%CE%A9=1&led:red=2&lcd=1"
  + "&jumper:male-male=21&jumper:male-female=4";

const same = (got, wanted, what) => {
  const [one, other] = [JSON.stringify(got), JSON.stringify(wanted)];
  if (one !== other) throw new Error(`the shop: ${what} is ${one}, not ${other}`);
};

const beside = async (path) => JSON.parse(await readFile(new URL(path, import.meta.url), "utf8"));
// In the cases a space that keeps money together is written as any other.
const spaced = (words) => words.map((text) => text.replaceAll("\u00a0", " "));

// The sums, with the answers the program is held to as well.
const sums = async () => {
  const { tables, cases, ranges, dates, fresh, useless } = await beside("../price-cases.json");
  for (const { what, table, today, region, list, lines, ...wanted } of cases) {
    const book = read(tables[table]);
    const items = list.map(([id, count]) => ({ id, kind: id.split(":")[0], count }));
    const costs = items.map((item) => cost(book, item, region, today));
    same(costs.map((one) => one && [one.packs, one.pack, ...one.price]), lines, `each line, of: ${what};`);
    const told = estimate(book, items, region, today);
    same(told && { total: told.total, unknown: told.unknown, seen: told.seen },
      wanted.total && { total: wanted.total, unknown: wanted.unknown, seen: wanted.seen }, `the sum, of: ${what};`);
    const kit = told?.kit && { id: told.kit.id, inside: told.kit.inside, price: told.kit.price, total: told.kit.total };
    same(kit ?? null, wanted.kit ?? null, `the kit, of: ${what};`);
    if (wanted.said) same(spaced(range(told.total, region)), wanted.said, `the words, of: ${what};`);
    if (wanted.looked) same(looked(told.seen), wanted.looked, `the dates, of: ${what};`);
  }
  for (const [price, region, said] of ranges) same(spaced(range(price, region)), said, `the words of ${price}`);
  for (const [seen, said] of dates) same(looked(seen), said, `the words of ${seen}`);
  for (const [seen, months, today, isIt] of fresh) same(isFresh(seen, months, today), isIt, `${seen} after ${months} months on ${today}`);
  for (const table of useless) same(read(table), null, `a table that is ${JSON.stringify(table)}`);
};

// The table is checked before it goes to the site: a blank one, the sample and
// the one of the documents are right, and each mistake is told.
const checked = async () => {
  const parts = await beside("../../web/shop/parts.json");
  const date = "2026-12-30";
  same(check(JSON.parse(blank(parts, date)), parts, date).wrong, [], "what is wrong in a blank table");
  const documents = await readFile(new URL("../../docs/shopping-list.md", import.meta.url), "utf8");
  const example = JSON.parse(documents.match(/```json\n(\{\n  "months"[^`]*)```/)[1]);
  const { wrong, counts } = check(example, parts, example.seen);
  same([wrong, counts], [[], { br: 5, world: 4 }], "the table in the documents");
  const mistakes = {
    months: 6, seen: "2026-01-30",
    prices: {
      "resistor:220": { br: [8, 9] }, "led:puce": { br: [1, 2] }, "uno:5": { br: [1, 2] }, "arduino": { br: [1, 2] },
      "capacitor:100 nF": { br: [1, 20] }, "lcd": { br: [20, 10] }, "oled": { br: [1, 2], seen: "2027-12-30" },
    },
    kits: { starter: { name: ["Kit", "Kit"], has: { resistor: 10, "led:red": 5 } } },
  };
  const found = check(mistakes, parts, date);
  same(found.wrong.map((line) => line.split(": ")[0]),
    ["lcd, br", "resistor:220", "led:puce", "uno:5", "arduino", "oled", "kit starter, resistor"], "what is wrong in a table with mistakes");
  same(found.odd.filter((line) => line.startsWith("capacitor:100 nF")), [
    "capacitor:100 nF: was seen on 2026-01-30, more than 6 months ago, and is not shown",
    "capacitor:100 nF, br: from 1 to 20 is a long way",
  ], "what is odd in it");
  // By hand, as it is done before the site goes up.
  const run = (file) => new Promise((done) => {
    execFile(process.execPath, [new URL("../check-prices.mjs", import.meta.url).pathname, new URL(file, import.meta.url).pathname],
      (error, out) => done([error?.code ?? 0, out.trim().split("\n").at(-1)]));
  });
  same(await run("../../web/shop/prices.json"), [0, "Good to go. Prices: 0 in br, 0 in world."], "the sample");
  same(await run("../../web/shop/index.html"), [1, ""], "what is no table");
};

// The price beside each line, the sum at the foot, and the kit.
const costs = async ({ visit, told, press, look, evaluate, served, stores, over, notes }) => {
  const table = "/shop/prices.json";
  const { tables } = await beside("../price-cases.json");
  // Looked at now, whenever that is: the page asks the clock.
  const now = new Date();
  const seen = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-01`;
  const plain = structuredClone(tables.plain);
  plain.seen = seen;
  delete plain.prices.led.seen;
  const list = "uno=1&breadboard=1&resistor:220%20%CE%A9=5&led:red=2&lcd=1&jumper:male-male=41";
  const lines = async () => Object.fromEntries((await told(`[...document.querySelectorAll("#list > li")].map((line) =>
    [line.dataset.id, line.querySelector(".price")?.textContent ?? null])`)).map(([id, text]) => [id, text && spaced([text])[0]]));
  const foot = async () => spaced(await told(`[...document.querySelectorAll("#cost h2, #cost p")].map((one) => one.textContent)`));
  const month = new Intl.DateTimeFormat("en", { month: "long" }).format(now);
  const dated = `Prices looked at in ${month} ${now.getFullYear()}.`;

  // The sample has none, and says nothing of money.
  await evaluate("localStorage.setItem('protobench.shop.region', 'br')");
  await visit(list);
  same([await foot(), await evaluate("document.getElementById('cost').hidden")], [[], true], "the cost with the sample");

  served.set("/shop/links.json", JSON.stringify({ stores: {
    shopee: { name: "Shopee", region: "br", search: "https://shopee.com.br/search?keyword={query}" },
    amazon: { name: "Amazon", region: "br", search: "https://www.amazon.com.br/s?k={query}" } },
    links: { "kit:starter": { shopee: "https://s.shopee.com.br/made-up" } } }));
  served.set(table, JSON.stringify(plain));
  await visit(list);
  same(await lines(), {
    "uno": "about R$ 60 to R$ 110", "breadboard": "about R$ 12 to R$ 25", "resistor:220 Ω": "about R$ 8 to R$ 15 · pack of 100",
    "led:red": "about R$ 4 to R$ 8 · pack of 10", "lcd": null, "jumper:male-male": "about R$ 20 to R$ 40 · 2 packs of 40",
  }, "the price of each line");
  same(await foot(), [
    "What it costs", "about R$ 104 to R$ 198",
    `An estimate, without delivery. Not counted, for lack of a price: LCD display 16 × 2, with I²C adapter. ${dated}`,
    "Cheaper with a kit: Starter kit", "about R$ 90 to R$ 120", "It has 5 of these 6 things.",
  ], "the cost at the foot");
  const top = async () => spaced([await evaluate("document.getElementById('sum').textContent")])[0];
  same(await top(), "6 items to buy · about R$ 104 to R$ 198", "what is said over the list");
  // The kit has its own links, and one that pays is told of as any other.
  same(await told(`[...document.querySelectorAll(".kit a")].map((a) => [a.href, a.rel])`),
    [["https://s.shopee.com.br/made-up", "sponsored noopener"], ["https://www.amazon.com.br/s?k=Starter%20kit", "noopener"]], "where the kit is bought");
  same(await over(), "Ads: links that pay a commission", "what is said over a kit that pays");
  await look("cost-day", 1280, 860, "light");
  await look("cost-phone-night", 390, 844, "dark");

  // What the person has is out of the sum, whole pack and all; and a kit is
  // offered only while it has most of what is left.
  await press('[data-id="uno"] input');
  await press('[data-id="lcd"] input');
  same((await foot()).slice(0, 3), ["What it costs", "about R$ 44 to R$ 88", `An estimate, without delivery. ${dated}`],
    "the cost with some at home");
  same((await foot()).length, 3, "how much is said with the kit of no use");
  same(await over(), null, "what is said once no link pays");
  for (const id of ["breadboard", "resistor:220 Ω", "led:red", "jumper:male-male"]) await press(`[data-id="${id}"] input`);
  same(await foot(), [], "the cost with everything at home");
  same(await top(), "You have everything. Time to build it.", "what is said with everything at home");
  await evaluate("localStorage.removeItem('protobench.shop.have')");

  // All of it in the kit, and in Portuguese.
  await evaluate("localStorage.setItem('protobench.language', 'pt')");
  await visit("uno=1&breadboard=1&jumper:male-male=41");
  same((await foot()).slice(3), ["Mais barato com um kit: Kit iniciante", "cerca de R$ 90 a R$ 120", "Já vem com as 3 coisas da lista."],
    "a kit in Portuguese");
  same((await foot())[1], "cerca de R$ 92 a R$ 175", "the cost in Portuguese");
  await visit(list);
  await look("cost-night", 1280, 860, "dark");
  await look("cost-phone-day", 390, 844, "light");
  await evaluate("localStorage.setItem('protobench.language', 'en')");

  // Other money somewhere else.
  await visit(list);
  await press('[data-region="world"]');
  same((await foot())[1], "about US$ 28 to US$ 62", "the cost somewhere else");
  same((await lines())["led:red"], null, "a price only Brazil has");
  await press('[data-region="br"]');

  // The rest of the list is added to the kit, where it has a price.
  served.set(table, JSON.stringify({ ...plain, prices: { ...plain.prices, lcd: { br: [25, 40] } } }));
  await visit(list);
  same((await foot()).at(-1), "It has 5 of these 6 things. With the rest: about R$ 115 to R$ 160.", "a kit and the rest");
  served.delete("/shop/links.json");

  // Too old, missing or broken, no price shows and the list is all there.
  const old = structuredClone(plain);
  old.seen = "2020-01-01";
  for (const broken of [JSON.stringify(old), null, "", "{", "null", "[]", '{"months": 6}', '{"months": 6, "prices": 7, "kits": [1]}']) {
    served.set(table, broken);
    await visit(list);
    same([Object.values(await lines()), await foot()], [[null, null, null, null, null, null], []], `the cost with the table ${broken}`);
    same((await stores("uno")).said, ["Instituto Digital", "Amazon", "Mercado Livre", "Shopee"], `the stores with the prices ${broken}`);
  }
  same((await notes()).length, 1, "the foot with no price");
  served.delete(table);
};

export const order = 10;

export const test = async ({ call, evaluate, until, page, picture, served }) => {
  await sums();
  await checked();
  const table = "/shop/links.json";
  // A stand of its own for each visit: only the hash changing loads nothing.
  let visits = 0;
  const visit = async (list) => {
    await call("Page.navigate", { url: `${page}shop/?visit=${++visits}#${list}` });
    for (let tries = 0; !(await evaluate(
      `location.search === "?visit=${visits}" && document.documentElement?.dataset.ready === "yes"`)); tries++) {
      if (tries > 50) throw new Error("the shop did not open");
      await new Promise((later) => setTimeout(later, 200));
    }
  };
  const told = async (expression) => JSON.parse(await evaluate(`JSON.stringify(${expression})`));
  const rows = () => told(`[...document.querySelectorAll("#list > li")].map((line) => [
    line.dataset.id, line.querySelector("h2").lastChild.data.trim(), line.querySelector(".count").textContent])`);
  // Of a line: its stores, where each goes, and all that is written there.
  const stores = (id) => told(`(() => {
    const line = [...document.querySelectorAll("#list > li")].find((line) => line.dataset.id === ${JSON.stringify(id)});
    return { to: Object.fromEntries([...line.querySelectorAll("a")].map((a) => [a.dataset.store, a.href])),
      rel: [...line.querySelectorAll("a")].map((a) => a.rel), said: line.querySelector(".buy").innerText.trim().split(/\\s*\\n\\s*/) };
  })()`);
  const press = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
  const look = async (name, width, height, scheme) => {
    await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
    // Nothing goes out of the window, or over what is beside it.
    const wide = await told(`[document.documentElement.scrollWidth, innerWidth]`);
    if (wide[0] > wide[1]) throw new Error(`the shop is ${wide[0]} wide in a window of ${wide[1]}`);
    const cut = await told(`[...document.querySelectorAll("a, button, h1, h2, .count, .have, #paid")]
      .filter((one) => one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).display !== "inline")
      .map((one) => one.textContent)`);
    same(cut, [], "what is cut");
    await evaluate(`Promise.all([...document.images].map((image) => image.decode().catch(() => {})))`);
    const broken = await told(`[...document.images].filter((image) => !image.naturalWidth).map((image) => image.src)`);
    same(broken, [], "a picture that does not show");
    const shot = await call("Page.captureScreenshot", { format: "png", captureBeyondViewport: true,
      clip: { x: 0, y: 0, width, height: await evaluate("document.documentElement.scrollHeight"), scale: 1 } });
    await writeFile(picture.replace(/(\.png)?$/, `-shop-${name}.png`), Buffer.from(shot.data, "base64"));
  };

  await call("Page.navigate", { url: `${page}shop/` });
  await evaluate("localStorage.clear(); localStorage.setItem('protobench.language', 'en')");
  await evaluate("localStorage.setItem('protobench.shop.region', 'br')");

  // The sample table: the link of a value, the one of the kind, and a plain
  // search for the rest. None pays, and none says it does.
  await visit(LIST);
  same(await rows(), [
    ["uno", "Arduino Uno R3, with its USB cable", "1"],
    ["breadboard", "Breadboard, 400 points", "1"],
    ["resistor:220 Ω", "Resistor 220 Ω", "5"],
    ["resistor:10 kΩ", "Resistor 10 kΩ", "1"],
    ["led:red", "Red LED, 5 mm", "2"],
    ["lcd", "LCD display 16 × 2, with I²C adapter", "1"],
    ["jumper:male-male", "Jumper wires, male to male", "21"],
    ["jumper:male-female", "Jumper wires, male to female", "4"],
  ], "the list");
  same(await stores("resistor:220 Ω"), {
    to: {
      "instituto-digital": "https://institutodigital.com.br/?s=resistor%20220%20ohm%201%2F4w&post_type=product",
      "amazon-br": "https://www.amazon.com.br/s?k=resistor%20220%20ohm%201%2F4w",
      "mercado-livre": "https://lista.mercadolivre.com.br/resistor-220r",
      "shopee-br": "https://shopee.com.br/search?keyword=resistor%20220%20ohm%201%2F4w",
    },
    rel: ["noopener", "noopener", "noopener", "noopener"],
    said: ["Instituto Digital", "Amazon", "Mercado Livre", "Shopee"],
  }, "a line of the sample");
  same((await stores("resistor:10 kΩ")).to["mercado-livre"],
    "https://lista.mercadolivre.com.br/resistor-10k-1-4w", "a search");
  const notes = () => told(`[...document.querySelectorAll("#foot p")].map((note) => note.textContent)`);
  const note = ["The stores set the price, the stock and the delivery. Look at the value and the count before you buy."];
  same(await notes(), note, "the foot");
  // Said over the list, once, and only when some link on it pays.
  const over = () => evaluate(`document.getElementById("paid").hidden ? null : document.getElementById("paid").textContent`);
  same(await over(), null, "what is said over plain links");

  // The other region has its own stores, and is the one of the next visit.
  await press('[data-region="world"]');
  same((await stores("resistor:220 Ω")).to, {
    "arduino-us": "https://store-usa.arduino.cc/search?q=resistor%20220%20ohm%201%2F4w",
    "amazon-us": "https://www.amazon.com/s?k=resistor+kit+1%2F4w",
    "aliexpress": "https://www.aliexpress.com/wholesale?SearchText=resistor%20220%20ohm%201%2F4w",
  }, "a line somewhere else");
  await visit(LIST);
  same(Object.keys((await stores("uno")).to), ["arduino-us", "amazon-us", "aliexpress"], "the region picked last time");

  // What the person has is taken off, is kept, and is not copied.
  await evaluate(`Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => { window.copied = text; } } })`);
  await press('[data-id="uno"] input');
  await press('[data-id="resistor:220 Ω"] input');
  same(await evaluate("document.getElementById('sum').textContent"), "6 of 8 items left to buy", "what is left");
  await press("#copy");
  same(await evaluate("window.copied"), ["1 × Breadboard, 400 points", "1 × Resistor 10 kΩ", "2 × Red LED, 5 mm",
    "1 × LCD display 16 × 2, with I²C adapter", "21 × Jumper wires, male to male", "4 × Jumper wires, male to female",
  ].join("\n"), "what was copied");
  await visit("uno=1&breadboard=1");
  same(await told(`[...document.querySelectorAll("input")].map((box) => box.checked)`), [true, false], "what the person has");
  await evaluate("localStorage.removeItem('protobench.shop.have')");

  // A table that pays: it is said once over the list, Amazon has its
  // sentence at the foot, and a line has its stores and not a word more. A
  // link that is not one is not used.
  const paying = JSON.stringify({
    stores: {
      "amazon-br": { name: "Amazon", region: "br", search: "https://www.amazon.com.br/s?k={query}&tag=made-up-20" },
      "shopee-br": { name: "Shopee", region: "br", paid: false, search: "https://shopee.com.br/search?keyword={query}" },
      "nowhere": { name: "Nowhere", region: "moon", search: "https://nowhere.test/{query}" },
      "script": { name: "Script", region: "br", search: "javascript:alert(1)" },
    },
    links: {
      uno: { "amazon-br": "javascript:alert(1)", "shopee-br": { url: "https://s.shopee.com.br/made-up", paid: true } },
      breadboard: { "amazon-br": { url: "https://www.amazon.com.br/dp/MADEUP", paid: false } },
      lcd: 7,
    },
  });
  served.set(table, paying);
  await evaluate("localStorage.setItem('protobench.shop.region', 'br')");
  await visit(LIST);
  const associate = "As an Amazon Associate I earn from qualifying purchases.";
  same(await over(), "Ads: links that pay a commission", "what is said over links that pay");
  same(await notes(), [...note, associate], "the foot with a table that pays");
  same(await stores("uno"), {
    to: {
      "amazon-br": "https://www.amazon.com.br/s?k=arduino%20uno%20r3%20usb%20cable&tag=made-up-20",
      "shopee-br": "https://s.shopee.com.br/made-up",
    },
    rel: ["sponsored noopener", "sponsored noopener"], said: ["Amazon", "Shopee"],
  }, "a line that pays");
  same(await stores("breadboard"), {
    to: {
      "amazon-br": "https://www.amazon.com.br/dp/MADEUP",
      "shopee-br": "https://shopee.com.br/search?keyword=breadboard%20400%20points",
    },
    rel: ["noopener", "noopener"], said: ["Amazon", "Shopee"],
  }, "a line that does not pay");
  same((await stores("lcd")).rel[0], "sponsored noopener", "a line whose links are no links");

  // A link is known by its address, whatever the table says of it.
  const search = { "k": "amazon.com.br/s", "keyword": "shopee.com.br/search", "SearchText": "www.aliexpress.com/wholesale" };
  for (const [url, told, paid] of [
    ["https://www.amazon.com.br/dp/MADEUP?tag=made-up-20", false, true],
    ["https://amzn.to/madeup", false, true],
    ["https://www.amazon.com.br/dp/MADEUP", undefined, false],
    ["https://www.amazon.com.br/dp/MADEUP", true, true],
    ["https://www.amazon.com.br/dp/MADEUP?tag=", undefined, true],
    ["https://www.amazon.com.br/dp/MADEUP?new_mark=1", undefined, true],
    ["https://www.amazon.com.br/dp/MADEUP?new_mark=1", false, false],
    ["https://mercadolivre.com/sec/madeup", false, true],
    ["https://meli.la/madeup", false, true],
    ["https://www.mercadolivre.com.br/p/MADEUP?matt_tool=1", false, true],
    ["https://lista.mercadolivre.com.br/led", undefined, false],
    ["https://s.shopee.com.br/madeup", false, true],
    ["https://shopee.com.br/a?utm_source=an_1&utm_medium=affiliates", false, true],
    ["https://s.click.aliexpress.com/e/_madeup", false, true],
    ["https://amazon.com.br.example/dp/MADEUP", undefined, true],
    ["https://store.example/led", undefined, true],
    ["https://store.example/led", false, false],
    ...Object.entries(search).map(([key, at]) => [`https://${at}?${key}=led`, undefined, false]),
  ]) {
    served.set(table, JSON.stringify({ stores: { one: { name: "One", region: "br" } }, links: { uno: { one: { url, paid: told } } } }));
    await visit("uno=1");
    same((await stores("uno")).rel, [paid ? "sponsored noopener" : "noopener"], `${url}, told ${told}`);
    same(await over() !== null, paid, `what is said over ${url}`);
    same((await notes()).includes(associate), paid && /^https:\/\/(www\.amazon\.com\.br|amzn\.to)\//.test(url), `the foot with ${url}`);
  }

  // Outside Brazil each link of Amazon that pays has a word by it, and no
  // other link has.
  served.set(table, JSON.stringify({ stores: {
    amazon: { name: "Amazon", region: "world", search: "https://www.amazon.com/s?k={query}&tag=made-up-20" },
    other: { name: "AliExpress", region: "world", search: "https://s.click.aliexpress.com/e/_madeup" },
  } }));
  await evaluate("localStorage.setItem('protobench.shop.region', 'world')");
  await visit(LIST);
  same((await stores("uno")).said, ["Amazon", "ad", "AliExpress"], "a line somewhere else that pays");
  await look("world", 1280, 860, "dark");

  await costs({ visit, told, press, look, evaluate, served, stores, over, notes });

  // As it looks, in either language, by night and by day.
  served.set(table, paying);
  await evaluate("localStorage.setItem('protobench.shop.region', 'br')");
  await visit(LIST);
  await press('[data-id="breadboard"] input');
  await look("night", 1280, 860, "dark");
  await look("narrow-day", 760, 900, "light");
  await press('[data-language="pt"]');
  same((await rows())[4][1], "LED vermelho de 5 mm", "a name in Portuguese");
  same(await over(), "Publicidade: links com comissão", "what is said over links that pay, in Portuguese");
  same((await notes())[1], "Como participante do Programa de Associados da Amazon, sou remunerado pelas compras qualificadas efetuadas.",
    "the sentence of Amazon in Portuguese");
  await look("day", 1280, 860, "light");
  await look("phone-night", 390, 844, "dark");
  await look("phone-day", 390, 844, "light");
  same(await evaluate("localStorage.getItem('protobench.language')"), "pt", "the language picked");
  await evaluate("localStorage.setItem('protobench.language', 'en')");
  await evaluate("localStorage.removeItem('protobench.shop.have')");

  // With no table, and with ones that are broken, each line still has where
  // to go: a plain search.
  const plain = {
    "amazon-br": "https://www.amazon.com.br/s?k=breadboard%20400%20points",
    "mercado-livre": "https://lista.mercadolivre.com.br/breadboard-400-points",
    "shopee-br": "https://shopee.com.br/search?keyword=breadboard%20400%20points",
  };
  for (const broken of [null, "", "{", "null", "7", "[]", '{"stores": 7, "links": 7}', '{"stores": {"a": null}, "links": {"uno": null}}']) {
    served.set(table, broken);
    await visit(LIST);
    same((await stores("breadboard")).to, plain, `a line with the table ${broken}`);
    same((await rows()).length, 8, `the list with the table ${broken}`);
  }
  served.delete(table);

  // A list typed by anyone: what is wrong in it is left out, a part newer
  // than the page goes by its word, and what is said twice is added up.
  await visit("led:red=2&led:red=1&led:puce=1&resistor:<img src=x>=1&resistor=1&uno=0&uno=9999&%E0%A4%A=1"
    + "&constructor=1&laser_eye=2&=1&&LED=1");
  same(await rows(), [["led:red", "Red LED, 5 mm", "3"], ["constructor", "constructor", "1"], ["laser_eye", "laser eye", "2"]],
    "a list with mistakes");
  same((await stores("laser_eye")).to["shopee-br"], "https://shopee.com.br/search?keyword=laser%20eye", "a part it does not know");
  await visit("");
  same(await rows(), [], "no list");
  same(await evaluate("document.getElementById('nothing').hidden"), false, "whether it says there is no list");
  await look("empty", 1280, 700, "dark");
  // Another list in the same tab.
  await evaluate("location.hash = 'uno=1'");
  await until("document.querySelectorAll('#list > li').length === 1", "a list that came later does not show");

  // Everything is left as it was for whoever comes next.
  await call("Emulation.clearDeviceMetricsOverride");
  await call("Emulation.setEmulatedMedia", { features: [] });
  await evaluate("localStorage.clear()");
};
