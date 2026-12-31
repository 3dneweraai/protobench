// The kit in one click: that the address of the cart has each thing once, with
// how many packs of it, that what a store does not sell is told and not
// lost, and that a store with no such address is said to have none, and opens
// one page at a time. No store is ever asked for anything: the addresses are
// read, and what the button opens goes nowhere.

import { readFile, writeFile } from "node:fs/promises";

import { kit } from "../../web/shop/kit.js";
import { read, wanted } from "../../web/shop/stores.js";
import { check } from "../check-links.mjs";

const same = (got, wished, what) => {
  const [one, other] = [JSON.stringify(got), JSON.stringify(wished)];
  if (one !== other) throw new Error(`the kit: ${what} is ${one}, not ${other}`);
};
const beside = async (path) => JSON.parse(await readFile(new URL(path, import.meta.url), "utf8"));

// Made up, with the forms the addresses of real stores have.
const TABLE = {
  stores: {
    hyphens: { name: "Hyphens", region: "br", paid: false, search: "https://hyphens.example/{slug}",
      cart: { url: "https://hyphens.example/cart/add?{items}&sc=1", item: "sku={id}&qty={count}&seller=1" } },
    commas: { name: "Commas", region: "br", paid: false, search: { url: "https://commas.example/find?q={query}", paid: false },
      cart: { url: "https://commas.example/cart/{items}?ref=made-up", item: "{id}:{count}", between: ",", paid: true } },
    "amazon-us": { name: "Amazon", region: "world", search: "https://www.amazon.com/s?k={query}",
      cart: { url: "https://www.amazon.com/gp/aws/cart/add.html?{items}", item: "ASIN.{n}={id}&Quantity.{n}={count}" } },
    searches: { name: "Searches", region: "br", paid: false, search: "https://searches.example/{slug}" },
  },
  products: {
    uno: { hyphens: "11", commas: "4501", "amazon-us": "B0MADEUP01" },
    breadboard: { hyphens: "12", commas: "4502", "amazon-us": "B0MADEUP02" },
    resistor: { hyphens: { id: "20", pack: 10 } },
    "resistor:220 Ω": { commas: { id: "4600", pack: 10 }, "amazon-us": { id: "B0MADEUP03", pack: 100 } },
    "resistor:10 kΩ": { commas: { id: "4601", pack: 10 } },
    led: { hyphens: { id: "30", pack: 5 } },
    "led:red": { hyphens: "31" },
    jumper: { hyphens: { id: "40", pack: 40 } },
    lcd: { hyphens: "not an id", commas: { id: "4700", pack: 0 }, "amazon-us": 7 },
  },
};
const LIST = "uno=1&breadboard=2&resistor:220%20%CE%A9=11&resistor:10%20k%CE%A9=1&led:red=2&led:green=6&jumper:male-male=41&lcd=1";

const addresses = async () => {
  const parts = await beside("../../web/shop/parts.json");
  const table = read(TABLE);
  const list = wanted(parts, LIST);
  const of = (store, lines = list) => kit(table, lines, store, 0);
  const out = ({ pages }) => pages.map(({ item, to }) => [item.id, to?.url ?? null]);

  // Two values in the same assortment take the packs of the one that asks for
  // more; the value that is sold by itself goes by itself.
  const hyphens = of("hyphens");
  same(hyphens.cart, { url: "https://hyphens.example/cart/add?sku=11&qty=1&seller=1&sku=12&qty=2&seller=1&sku=20&qty=2&seller=1"
    + "&sku=31&qty=2&seller=1&sku=30&qty=2&seller=1&sku=40&qty=2&seller=1&sc=1", paid: false }, "a cart of what pays nobody");
  same(out(hyphens), [["lcd", "https://hyphens.example/lcd-16x2-i2c"]], "what one store does not have");
  same(hyphens.inside.map(({ item, packs, pack }) => [item.id, packs, pack]), [["uno", 1, 1], ["breadboard", 2, 1], ["resistor:220 Ω", 2, 10],
    ["resistor:10 kΩ", 1, 10], ["led:red", 2, 1], ["led:green", 2, 5], ["jumper:male-male", 2, 40]], "what is in the cart");

  const commas = of("commas");
  same(commas.cart, { url: "https://commas.example/cart/4501:1,4502:2,4600:2,4601:1?ref=made-up", paid: true }, "a cart that pays");
  same(out(commas).map(([id]) => id), ["led:red", "led:green", "jumper:male-male", "lcd"], "what the other does not have");
  same(out(commas)[0][1], "https://commas.example/find?q=red%20led%205mm", "where what is not in the cart is looked for");

  const amazon = of("amazon-us");
  same(amazon.cart, { url: "https://www.amazon.com/gp/aws/cart/add.html?ASIN.1=B0MADEUP01&Quantity.1=1&ASIN.2=B0MADEUP02&Quantity.2=2"
    + "&ASIN.3=B0MADEUP03&Quantity.3=1", paid: false }, "a cart whose things are numbered");
  const tagged = structuredClone(TABLE);
  for (const mark of ["tag", "AssociateTag"]) {
    tagged.stores["amazon-us"].cart.url = `https://www.amazon.com/gp/aws/cart/add.html?{items}&${mark}=made-up-20`;
    tagged.stores["amazon-us"].cart.paid = false;
    const { cart } = kit(read(tagged), list, "amazon-us", 0);
    same([cart.url.endsWith(`&Quantity.3=1&${mark}=made-up-20`), cart.paid], [true, true], `a cart with the ${mark} of who sends the buyer`);
  }

  // Two values of the very same product are added up.
  const twice = structuredClone(TABLE);
  twice.products["led:red"].commas = "9";
  twice.products["led:green"] = { commas: "9" };
  same(kit(read(twice), wanted(parts, "led:red=2&led:green=6"), "commas", 0).cart.url, "https://commas.example/cart/9:8?ref=made-up", "the same product twice");

  // Values that say they come in one box take one; the rest of what the box
  // has is not claimed. What goes along is counted once for each it goes with.
  const boxed = structuredClone(TABLE);
  boxed.products["led:red"].commas = { id: "9", pack: 10, mixed: true };
  boxed.products["led:green"] = { commas: { id: "9", pack: 5, mixed: true } };
  boxed.products.uno.commas = { id: "4501", also: ["77"] };
  boxed.products.breadboard.commas = { id: "4502", also: ["77", "78"] };
  const boxes = kit(read(boxed), wanted(parts, "uno=1&breadboard=2&led:red=2&led:green=6&led:blue=1"), "commas", 0);
  same([boxes.cart.url, out(boxes).map(([id]) => id)], ["https://commas.example/cart/4501:1,77:3,4502:2,78:2,9:2?ref=made-up", ["led:blue"]],
    "one box for two values, and what goes along");

  // A store with no such address, one that sells nothing of the list, one that is not there.
  for (const [what, found] of [["a store with no cart", of("searches")], ["a store with nothing of it", of("commas", list.slice(4))]]) {
    same([found.cart, found.inside, found.pages.every(({ to }) => to !== null)], [null, [], true], what);
  }
  same(out(of("searches")).length, list.length, "the pages of a store with no cart");
  same(of("nowhere"), null, "a store that is not there");
  same(kit(null, list, "hyphens", 0), null, "a kit with no table");

  // A cart that cannot be made is none, and what is no name of a product
  // never gets into an address.
  for (const cart of [7, "https://hyphens.example/{items}", { url: "http://hyphens.example/{items}", item: "{id}:{count}" },
    { url: "https://hyphens.example/", item: "{id}:{count}" }, { url: "https://hyphens.example/{items}{items}", item: "{id}:{count}" },
    { url: "https://hyphens.example/{items}", item: "{id}" }, { url: "https://hyphens.example/{items}", item: "{id}:{count}", between: 1 },
    { url: "javascript:alert('{items}')", item: "{id}:{count}" }]) {
    const broken = structuredClone(TABLE);
    broken.stores.hyphens.cart = cart;
    same(kit(read(broken), list, "hyphens", 0).cart, null, `the cart of ${JSON.stringify(cart)}`);
  }
  for (const id of ["1&sku=2", "1/../2", "", "{count}", "a b", "1".repeat(41), { id: "1", pack: 1.5 }, { id: "1", pack: "2" }, { id: "1", also: "2" }, { id: "1", also: ["2&3"] }, null, ["1"]]) {
    const broken = structuredClone(TABLE);
    broken.products.uno.hyphens = id;
    same(kit(read(broken), wanted(parts, "uno=1"), "hyphens", 0).cart, null, `the cart of the product ${JSON.stringify(id)}`);
  }
};

// A table is checked before it goes to the site: the sample is right, and each
// mistake is told by where it is.
const checked = async () => {
  const parts = await beside("../../web/shop/parts.json");
  const sample = check(await beside("../../web/shop/links.json"), parts);
  same([sample.wrong, sample.odd], [[], []], "what is wrong in the sample");
  // With it an example goes whole to a store, and nobody is paid.
  const crossing = wanted(parts, "uno=1&breadboard=1&resistor:220%20%CE%A9=5&led:red=2&led:yellow=1&led:green=2&buzzer=1&button=1&light_sensor=1"
    + "&resistor:10%20k%CE%A9=1&jumper:male-male=21");
  const { cart, pages } = kit(read(await beside("../../web/shop/links.json")), crossing, "instituto-digital", 0);
  same([cart, pages], [{ url: "https://institutodigital.com.br/checkout-link/?products=1511:1,862:1,2075:5,2636:1,2638:1,2637:1,1037:1,2177:1,944:1,1817:1,1104:1"
    + "&utm_source=protobench", paid: false }, []], "the cart of the crossing");
  // Abroad, what the store does not sell is told, and looked for in it.
  const abroad = kit(read(await beside("../../web/shop/links.json")), crossing, "arduino-us", 0);
  same([abroad.cart, abroad.pages.map(({ item }) => item.id)], [{ url: "https://store-usa.arduino.cc/cart/40391997587663:1,42839295099087:1,42822091047119:1"
    + ",42819757801679:1,42819211690191:1,42819757179087:1?storefront=true&utm_source=protobench", paid: false },
  ["resistor:220 Ω", "buzzer", "light_sensor", "resistor:10 kΩ"]], "the cart of the crossing abroad");
  for (const guide of ["buy-the-kit.md", "buy-the-kit.pt-BR.md"]) {
    const text = await readFile(new URL(`../../docs/${guide}`, import.meta.url), "utf8");
    const examples = [...text.matchAll(/```json\n(\{\n  "stores"[^`]*)```/g)].map(([, json]) => JSON.parse(json));
    same(examples.length > 0, true, `whether ${guide} has a table`);
    for (const example of examples) same(check(example, parts).wrong, [], `what is wrong in the table of ${guide}`);
  }
  const { wrong, odd, without } = check(TABLE, parts);
  same(wrong.map((line) => line.split(": ")[0]), ["products, lcd, hyphens", "products, lcd, commas", "products, lcd, amazon-us"], "what is wrong in products");
  same([odd, without.hyphens.includes("uno"), without.hyphens.includes("lcd"), without.commas.includes("resistor")], [[], false, true, false],
    "what a store is without");
  const mistakes = {
    stores: { one: { name: "One", region: "br", cart: { url: "https://one.example/", item: "{id}:{count}" } }, two: { name: "Two", region: "moon" },
      three: { name: "Three", region: "br", search: "http://three.example/{slug}" }, four: { name: "Four", region: "br", search: "https://four.example/{slug}" } },
    links: { uno: { one: "javascript:alert(1)", five: "https://five.example/" }, "resistor:220": { one: "https://one.example/" }, lcd: 7 },
    products: { uno: { four: "1" }, arduino: { one: "1" } },
  };
  const found = check(mistakes, parts);
  same(found.wrong.map((line) => line.split(": ")[0]), ["one", "two", "three", "links, uno, one", "links, uno", "links, resistor:220", "links, lcd", "products, arduino"],
    "where the mistakes are");
  same(found.odd, ["one: has no search and no cart, and shows only where it has a link", "three: has no search and no cart, and shows only where it has a link",
    "products, uno, four: is not used, for the store has no cart"], "what is odd");
  for (const table of [null, 7, [], {}, { stores: [] }]) same(check(table, parts).wrong.length, 1, `what is wrong in ${JSON.stringify(table)}`);
};

export const order = 11;

export const test = async ({ call, evaluate, until, page, picture, served }) => {
  await addresses();
  await checked();
  const table = "/shop/links.json";
  let visits = 0;
  const visit = async (list) => {
    await call("Page.navigate", { url: `${page}shop/?kit=${++visits}#${list}` });
    await until(`location.search === "?kit=${visits}" && document.documentElement?.dataset.ready === "yes"`, "the shop did not open");
    // The button is pressed, and nothing opens.
    await evaluate("document.addEventListener('click', (event) => { if (event.target.closest('a')) event.preventDefault(); })");
  };
  const told = async (expression) => JSON.parse(await evaluate(`JSON.stringify(${expression})`));
  const press = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
  const button = () => told(`(() => { const it = document.querySelector("#buy-kit"); return [it.textContent, it.href, it.rel]; })()`);
  const words = (selector) => told(`[...document.querySelectorAll(${JSON.stringify(selector)})].map((one) => one.textContent)`);
  const over = () => evaluate(`document.getElementById("paid").hidden ? null : document.getElementById("paid").textContent`);
  const look = async (name, width, height, scheme) => {
    await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
    const wide = await told("[document.documentElement.scrollWidth, innerWidth]");
    if (wide[0] > wide[1]) throw new Error(`the kit: the page is ${wide[0]} wide in a window of ${wide[1]}`);
    const cut = await told(`[...document.querySelectorAll("#kit a, #kit button, #kit h2, #kit p, #kit li")]
      .filter((one) => one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).display !== "inline").map((one) => one.textContent)`);
    same(cut, [], "what is cut");
    const shot = await call("Page.captureScreenshot", { format: "png" });
    await writeFile(picture.replace(/(\.png)?$/, `-kit-${name}.png`), Buffer.from(shot.data, "base64"));
  };
  await call("Page.navigate", { url: `${page}shop/` });
  await evaluate("localStorage.clear(); localStorage.setItem('protobench.language', 'en'); localStorage.setItem('protobench.shop.region', 'br')");

  // A store with a cart goes first: one button, all of the list told, and what
  // it does not have beside it.
  served.set(table, JSON.stringify(TABLE));
  await visit(LIST);
  same(await button(), ["Fill the cart · Hyphens", "https://hyphens.example/cart/add?sku=11&qty=1&seller=1&sku=12&qty=2&seller=1&sku=20&qty=2&seller=1"
    + "&sku=31&qty=2&seller=1&sku=30&qty=2&seller=1&sku=40&qty=2&seller=1&sc=1", "noopener"], "the button of a store with a cart");
  same(await words("#kit .sum"), ["8 items"], "how much there is in it");
  same(await words("#kit .note"), ["The store opens with 7 of the 8 items in the cart, but for what it ran out of. The others are below."], "what it says it does");
  same(await words("#kit .missing li"), ["1 × LCD display 16 × 2, with I²C adapter"], "what it says is missing");
  same((await words("#kit details li")).slice(2, 5), ["2 × pack of 10: Resistor 220 Ω", "1 × pack of 10: Resistor 10 kΩ", "2 × Red LED, 5 mm"], "what goes in the cart");
  same(await over(), null, "what is said over a cart that pays nobody");
  await look("night", 1280, 860, "dark");
  await look("phone-day", 390, 844, "light");

  // What the person has does not go in the cart, and with everything at home
  // there is no button.
  await press('[data-id="uno"] input');
  same((await button())[1].includes("sku=11&"), false, "whether what is at home is bought");
  same(await words("#kit .sum"), ["7 items"], "how much is left");
  await visit("uno=1");
  same(await evaluate("document.getElementById('kit').hidden"), true, "whether the kit is gone with all of it at home");
  await evaluate("localStorage.removeItem('protobench.shop.have')");

  // A cart that pays is told once, with the line there is for every link.
  await visit(LIST);
  await press('[data-pick="commas"]');
  same(await button(), ["Fill the cart · Commas", "https://commas.example/cart/4501:1,4502:2,4600:2,4601:1?ref=made-up", "sponsored noopener"],
    "the button of a cart that pays");
  same(await over(), "Ads: links that pay a commission", "what is said over it");
  await visit("uno=1");
  same((await button())[0], "Fill the cart · Commas", "the store picked last time");

  // One with no cart says so, and opens a page at a time, in order, and
  // then the first again.
  await visit("uno=1&breadboard=2&lcd=1");
  await press('[data-pick="searches"]');
  same(await words("#kit .note"), ["Searches has no link that fills a cart. The button opens the page of each item, one at a time."], "what it says of a store with no cart");
  const pages = [];
  for (let n = 0; n < 4; n++) {
    pages.push((await button()).slice(0, 2));
    await press("#buy-kit");
    await until(`document.querySelector("#buy-kit").textContent !== ${JSON.stringify(pages[n][0])}`, "the next page did not come");
  }
  same(pages, [["Open 1 of 3: 1 × Arduino Uno R3, with its USB cable", "https://searches.example/arduino-uno-r3-usb-cable"],
    ["Open 2 of 3: 2 × Breadboard, 400 points", "https://searches.example/breadboard-400-points"],
    ["Open 3 of 3: 1 × LCD display 16 × 2, with I²C adapter", "https://searches.example/lcd-16x2-i2c"],
    ["Open 1 of 3: 1 × Arduino Uno R3, with its USB cable", "https://searches.example/arduino-uno-r3-usb-cable"]], "the pages, in order");
  await look("pages-day", 1280, 860, "light");

  // Amazon outside Brazil: its word in the button, its sentence at the foot.
  // The store of one region says nothing of the other.
  const tagged = structuredClone(TABLE);
  tagged.stores["amazon-us"].cart.url += "&AssociateTag=made-up-20";
  served.set(table, JSON.stringify(tagged));
  await visit(LIST);
  await press('[data-region="world"]');
  const [name, , rel] = await button();
  same([name, rel], ["Fill the cart · Amazonad", "sponsored noopener"], "the button of Amazon");
  same((await words("#foot p")).includes("As an Amazon Associate I earn from qualifying purchases."), true, "whether the sentence of Amazon is there");
  await press('[data-region="br"]');
  same((await button())[0].startsWith("Open 1 of"), true, "the store of the other region");
  await press('[data-language="pt"]');
  await press('[data-pick="hyphens"]');
  same([(await button())[0], await words("#kit h2")], ["Encher o carrinho · Hyphens", ["O kit inteiro"]], "the kit in Portuguese");
  await look("phone-night", 390, 844, "dark");

  // With no table there are the plain searches, which have no cart.
  served.set(table, null);
  await evaluate("localStorage.clear(); localStorage.setItem('protobench.language', 'en'); localStorage.setItem('protobench.shop.region', 'br')");
  await visit("uno=1");
  same((await button())[1], "https://www.amazon.com.br/s?k=arduino%20uno%20r3%20usb%20cable", "the button with no table");
  served.delete(table);

  await call("Emulation.clearDeviceMetricsOverride");
  await call("Emulation.setEmulatedMedia", { features: [] });
  await evaluate("localStorage.clear()");
};
