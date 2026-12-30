// What scripts/web-test.mjs asks of the page where parts are bought: that it
// shows the list of its address, that each button goes where the table says,
// and that it still sells with a table that is missing or broken. No store is
// ever asked for anything: the buttons are read, and not clicked.

import { writeFile } from "node:fs/promises";

const LIST = "uno=1&breadboard=1&resistor:220%20%CE%A9=5&resistor:10%20k%CE%A9=1&led:red=2&lcd=1"
  + "&jumper:male-male=21&jumper:male-female=4";

const same = (got, wanted, what) => {
  const [one, other] = [JSON.stringify(got), JSON.stringify(wanted)];
  if (one !== other) throw new Error(`the shop: ${what} is ${one}, not ${other}`);
};

/// `served` holds what the server answers in place of a file: text, or `null`
/// for a file that is not there.
export const shop = async ({ call, evaluate, page, picture, served }) => {
  const table = "/shop/links.json";
  // A stand of its own for each visit: only the hash changing loads nothing.
  let visits = 0;
  const visit = async (list) => {
    await call("Page.navigate", { url: `${page}shop/?visit=${++visits}#${list}` });
    for (let tries = 0; !(await evaluate(
      `location.search === "?visit=${visits}" && document.documentElement.dataset.ready === "yes"`)); tries++) {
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
      "amazon-br": "https://www.amazon.com.br/s?k=resistor%20220%20ohm%201%2F4w",
      "mercado-livre": "https://lista.mercadolivre.com.br/resistor-220r",
      "shopee-br": "https://shopee.com.br/search?keyword=resistor%20220%20ohm%201%2F4w",
    },
    rel: ["noopener", "noopener", "noopener"],
    said: ["Amazon", "Mercado Livre", "Shopee"],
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
    "amazon-us": "https://www.amazon.com/s?k=resistor+kit+1%2F4w",
    "aliexpress": "https://www.aliexpress.com/wholesale?SearchText=resistor%20220%20ohm%201%2F4w",
  }, "a line somewhere else");
  await visit(LIST);
  same(Object.keys((await stores("uno")).to), ["amazon-us", "aliexpress"], "the region picked last time");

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
  await new Promise((later) => setTimeout(later, 300));
  same((await rows()).length, 1, "a list that came later");

  // Everything is left as it was for whoever comes next.
  await call("Emulation.clearDeviceMetricsOverride");
  await call("Emulation.setEmulatedMedia", { features: [] });
  await evaluate("localStorage.clear()");
};
