// The page where the parts of a project are bought. The list comes in the
// address, after the #, and the store links from a table beside the page, or
// wherever the page says it is. Neither is to be trusted to be right: a list
// may be typed by anyone, and a table with a mistake in it leaves the plain
// searches. What it all costs, more or less, is worked out in prices.js from
// another such table, and is not told when there is none. See
// docs/shopping-list.md.

import { cost, estimate, looked, range, read as priced, today } from "./prices.js";

const has = (of, key) => of !== null && typeof of === "object" && Object.hasOwn(of, key);

// What the browser keeps. Closed to a page, it is as if nothing was kept.
const kept = (key) => { try { return localStorage.getItem(key); } catch { return null; } };
const keep = (key, value) => { try { localStorage.setItem(key, value); } catch {} };

const spoken = (navigator.languages?.length ? navigator.languages : [navigator.language ?? ""])
  .map((language) => language.toLowerCase());
const picked = kept("protobench.language");
let portuguese = (picked ?? spoken[0]).toLowerCase().startsWith("pt");
const say = (english, inPortuguese) => (portuguese ? inPortuguese : english);
const of = (pair) => pair[portuguese ? 1 : 0];

const REGIONS = { br: ["Brazil", "Brasil"], world: ["International", "Internacional"] };

// The plain searches, for when the table is not there or cannot be read.
const PLAIN = {
  "amazon-br": { name: "Amazon", region: "br", search: { url: "https://www.amazon.com.br/s?k={query}", paid: false } },
  "mercado-livre": { name: "Mercado Livre", region: "br", search: { url: "https://lista.mercadolivre.com.br/{slug}", paid: false } },
  "shopee-br": { name: "Shopee", region: "br", search: { url: "https://shopee.com.br/search?keyword={query}", paid: false } },
  "amazon-us": { name: "Amazon", region: "world", search: { url: "https://www.amazon.com/s?k={query}", paid: false } },
  "aliexpress": { name: "AliExpress", region: "world", search: { url: "https://www.aliexpress.com/wholesale?SearchText={query}", paid: false } },
};

// How the links of each store look. `plain` is what may follow the ? of one
// that pays nobody; `pays` is the mark of whoever sends the buyer, there or in
// a short address of the affiliates.
const LOOKS = [
  { host: /(^|\.)amazon\.com(\.br)?$/, short: /^amzn\.to$/, plain: ["k"], pays: ["tag"], amazon: true },
  { host: /(^|\.)mercadolivre\.com(\.br)?$/, short: /^meli\.la$/, plain: [], pays: ["matt_tool", "matt_word"], path: /^\/(sec|social)\// },
  { host: /(^|\.)shopee\.com\.br$/, short: /^(s\.shopee\.com\.br|shope\.ee)$/, plain: ["keyword"], pays: ["affiliate_id", "mmp_pid"] },
  { host: /(^|\.)aliexpress\.com$/, short: /^s\.click\.aliexpress\.com$/, plain: ["SearchText"], pays: ["aff_fcid", "aff_short_key", "aff_trace_key"] },
];

// Whether buying through an address pays a commission. One with the mark of an
// affiliate does, whatever the table says, and one that is surely plain does
// not, unless the table says so. Of the rest the table is believed, and with
// nothing said it counts as paid: a notice too many is no harm.
const pays = (url, told) => {
  const { hostname, pathname, searchParams } = new URL(url);
  const look = LOOKS.find(({ host, short }) => host.test(hostname) || short.test(hostname));
  if (look) {
    const isMarked = look.short.test(hostname) || look.path?.test(pathname) || look.pays.some((key) => searchParams.get(key))
      || searchParams.get("utm_medium") === "affiliates";
    if (isMarked) return true;
    const isPlain = [...searchParams.keys()].every((key) => look.plain.includes(key));
    if (isPlain) return told === true;
  }
  return told !== false;
};
const isAmazon = (url) => {
  const { hostname } = new URL(url);
  return LOOKS.some(({ host, short, amazon }) => amazon && (host.test(hostname) || short.test(hostname)));
};

// A link of the table: an address, or an address and whether it pays.
const link = (told, paid) => {
  const url = typeof told === "string" ? told : has(told, "url") ? told.url : null;
  if (typeof url !== "string" || !url.startsWith("https://") || !URL.canParse(url)) return null;
  return { url, paid: has(told, "paid") ? told.paid : paid };
};

// The table with only what is right in it.
const read = (table) => {
  const stores = {};
  for (const [id, told] of Object.entries((has(table, "stores") && table.stores) || {})) {
    if (typeof told?.name !== "string" || !told.name.trim() || !has(REGIONS, told.region)) continue;
    const { paid } = told;
    stores[id] = { name: told.name.trim().slice(0, 40), region: told.region, paid, search: link(told.search, paid) };
  }
  for (const region of Object.keys(REGIONS)) {
    if (Object.values(stores).some((store) => store.region === region)) continue;
    for (const [id, store] of Object.entries(PLAIN)) if (store.region === region) stores[id] = store;
  }
  return { stores, links: (has(table, "links") && table.links) || {} };
};

const load = async (from) => {
  try {
    const answer = await fetch(from, { cache: "no-cache", signal: AbortSignal.timeout(6000) });
    return answer.ok ? await answer.json() : null;
  } catch {
    return null;
  }
};

// A value as `220 Ω` or `100 nF`: anything else in its place is no value.
const VALUE = /^\d{1,4}(\.\d{1,3})? ?[pnµmkM]?[ΩF]$/;

// The list in the address: `uno=1&resistor:220%20%CE%A9=5`.
const wanted = (parts) => {
  const list = new Map();
  for (const piece of location.hash.slice(1).split("&").slice(0, 200)) {
    let text;
    try { text = decodeURIComponent(piece); } catch { continue; }
    const [, kind, value, count] = text.match(/^([a-z0-9_]{1,40})(?::([^=]{1,40}))?=(\d{1,3})$/) ?? [];
    if (!kind || Number(count) < 1) continue;
    const known = has(parts, kind) ? parts[kind] : null;
    let part = known;
    let id = kind;
    if (known?.values) {
      if (!has(known.values, value ?? "")) continue;
      part = known.values[value];
      id = `${kind}:${value}`;
    } else if (known?.name[0].includes("{value}")) {
      if (!VALUE.test(value ?? "")) continue;
      id = `${kind}:${value}`;
    } else if (!known) {
      // A part newer than this page still goes by its word.
      const word = kind.replaceAll("_", " ").trim();
      if (!word) continue;
      part = { name: [word, word], search: [word, word] };
    }
    const before = list.get(id);
    list.set(id, { id, kind, value, part, count: Number(count) + (before?.count ?? 0) });
  }
  return [...list.values()];
};

const called = ({ part, value }) => of(part.name).replace("{value}", value);

// What to look for in a store: `220 ohm` and `10k`, as stores write them.
const query = ({ part, value }) => {
  const plain = (value ?? "").replace(/ ?([kM])Ω$/, "$1").replace(/ ?Ω$/, " ohm").replace("µ", "u").replace(/ ?([pnu]F)$/, "$1");
  return of(part.search).replace("{value}", plain);
};
const slug = (text) => text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
  .replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

// Where a store has it: the link of that very value, the one of the kind, or
// a search.
const where = (table, item, id) => {
  const store = table.stores[id];
  for (const key of [item.id, item.kind]) {
    const links = has(table.links, key) ? table.links[key] : null;
    const found = has(links, id) && link(links[id], store.paid);
    if (found) return { url: found.url, paid: pays(found.url, found.paid) };
  }
  if (!store.search) return null;
  const text = query(item);
  const url = store.search.url.replace("{query}", encodeURIComponent(text)).replace("{slug}", slug(text));
  return { url, paid: pays(url, store.search.paid) };
};

const element = (name, set = {}, ...inside) => {
  const made = Object.assign(document.createElement(name), set);
  made.append(...inside);
  return made;
};
const at = (id) => document.getElementById(id);

const HAVE = "protobench.shop.have";
const had = () => {
  try {
    const list = JSON.parse(kept(HAVE) ?? "[]");
    return new Set(Array.isArray(list) ? list.filter((id) => typeof id === "string") : []);
  } catch {
    return new Set();
  }
};

let region = kept("protobench.shop.region");
if (!has(REGIONS, region)) {
  region = spoken.some((language) => language === "pt" || language === "pt-br") ? "br" : "world";
}

let parts = {};
// Nothing until it was asked for: a button does not change under a finger.
let table = null;
let prices = null;
let copied = 0;

// The buttons of the stores of the region, for one thing.
const buttons = (item, name) => {
  const buy = element("div", { className: "buy" });
  for (const [id, store] of Object.entries(table?.stores ?? {})) {
    if (store.region !== region) continue;
    const found = where(table, item, id);
    if (!found) continue;
    const button = element("a", {
      className: "store", href: found.url, target: "_blank", textContent: store.name,
      rel: found.paid ? "sponsored noopener" : "noopener",
    });
    button.setAttribute("aria-label", `${store.name}: ${name}${found.paid ? say(" (paid link)", " (link pago)") : ""}`);
    // Outside Brazil Amazon asks for a word near each of its links.
    if (found.paid && store.region === "world" && isAmazon(found.url)) {
      button.append(element("small", { textContent: say("ad", "publi") }));
    }
    button.dataset.store = id;
    buy.append(button);
  }
  return buy;
};

// Kept on one line.
const packs = ({ packs, pack }) => (packs === 1 ? say(`pack of ${pack}`, `pacote com ${pack}`)
  : say(`${packs} packs of ${pack}`, `${packs} pacotes com ${pack}`)).replaceAll(" ", "\u00a0");

const row = (item, have) => {
  const name = called(item);
  const picture = element("div", { className: "picture" });
  if (item.part.picture) {
    picture.append(element("img", { src: `pictures/${item.part.picture}`, alt: "", width: 56, height: 56 }));
  }
  const what = element("div", { className: "what" }, element("h2", {},
    element("span", { className: "count", textContent: String(item.count) }), ` ${name}`));
  const costs = cost(prices, item, region, today());
  if (costs) {
    const inPacks = costs.pack > 1 ? ` · ${packs(costs)}` : "";
    what.append(element("p", { className: "price", textContent: `${of(range(costs.price, region))}${inPacks}` }));
  } else if (item.part.note) {
    what.append(element("p", { className: "note", textContent: of(item.part.note) }));
  }
  const buy = buttons(item, name);
  const box = element("input", { type: "checkbox", checked: have.has(item.id) });
  box.addEventListener("change", () => {
    const now = had();
    if (box.checked) now.add(item.id); else now.delete(item.id);
    keep(HAVE, JSON.stringify([...now]));
    line.classList.toggle("had", box.checked);
    sum();
  });
  what.append(element("label", { className: "have" }, box, say("I already have this", "Já tenho")));
  const line = element("li", { className: have.has(item.id) ? "had" : "" }, picture, what, buy);
  line.dataset.id = item.id;
  return line;
};

// What is still to be bought costs, at the foot of the list, and the kit that
// makes it cheaper. Gives the sum, to go after how much there is to buy.
const total = (list) => {
  const told = estimate(prices, list, region, today());
  at("cost").hidden = !told;
  if (!told) {
    at("cost").replaceChildren();
    return "";
  }
  const small = [say("An estimate, without delivery.", "Estimativa, sem o frete.")];
  if (told.unknown.length > 0) {
    const names = list.filter(({ id }) => told.unknown.includes(id)).map(called).join(", ");
    small.push(say(`Not counted, for lack of a price: ${names}.`, `Fora da conta, por falta de preço: ${names}.`));
  }
  small.push(`${of(looked(told.seen))}.`);
  const words = element("div", { className: "what" },
    element("h2", { textContent: say("What it costs", "Quanto custa") }),
    element("p", { className: "sum", textContent: of(range(told.total, region)) }),
    element("p", { className: "note", textContent: small.join(" ") }));
  at("cost").replaceChildren(words);
  if (told.kit) {
    const { id, name, inside, price, total: whole } = told.kit;
    const kit = of(name);
    const all = inside === list.length;
    const has = [all
      ? say(`It has all ${inside} of these things.`, `Já vem com as ${inside} coisas da lista.`)
      : say(`It has ${inside} of these ${list.length} things.`, `Já vem com ${inside} das ${list.length} coisas da lista.`)];
    // The rest may be only what has no price.
    if (whole[1] > price[1]) has.push(say(`With the rest: ${of(range(whole, region))}.`, `Com o resto: ${of(range(whole, region))}.`));
    const offer = element("div", { className: "kit" }, element("div", { className: "what" },
      element("h2", { textContent: say(`Cheaper with a kit: ${kit}`, `Mais barato com um kit: ${kit}`) }),
      element("p", { className: "price", textContent: of(range(price, region)) }),
      element("p", { className: "note", textContent: has.join(" ") })),
    buttons({ id: `kit:${id}`, kind: "kit", part: { name, search: name } }, kit));
    at("cost").append(offer);
  }
  return ` · ${of(range(told.total, region))}`;
};

const missing = () => [...document.querySelectorAll("#list > li:not(.had)")].map((line) => line.dataset.id);

const sum = () => {
  const ids = new Set(missing());
  const money = total(wanted(parts).filter(({ id }) => ids.has(id)));
  notices();
  const all = at("list").children.length;
  const left = missing().length;
  at("sum").textContent = left === 0
    ? say("You have everything. Time to build it.", "Você já tem tudo. Hora de montar.")
    : say(
      left === all ? `${all} ${all === 1 ? "item" : "items"} to buy` : `${left} of ${all} items left to buy`,
      left === all ? `${all} ${all === 1 ? "item" : "itens"} pra comprar` : `Faltam ${left} de ${all} itens`) + money;
  at("copy").disabled = left === 0;
};

// What the stores ask to be said of links that pay, and what is said anyway.
const notices = () => {
  const notes = [];
  if (at("list").children.length > 0) {
    notes.push(say(
      "The stores set the price, the stock and the delivery. Look at the value and the count before you buy.",
      "Preço, estoque e entrega são de cada loja. Confira o valor e a quantidade antes de comprar."));
  }
  const sponsored = [...document.querySelectorAll('main a[rel~="sponsored"]')];
  at("paid").hidden = sponsored.length === 0;
  at("paid").textContent = say("Ads: links that pay a commission", "Publicidade: links com comissão");
  // Word by word what the contract of Amazon asks for, in either language.
  if (sponsored.some((button) => isAmazon(button.href))) {
    notes.push(say(
      "As an Amazon Associate I earn from qualifying purchases.",
      "Como participante do Programa de Associados da Amazon, sou remunerado pelas compras qualificadas efetuadas."));
  }
  at("foot").replaceChildren(...notes.map((text) => element("p", { textContent: text })));
};

const segment = (button, on, choose) => {
  button.setAttribute("aria-pressed", String(on));
  button.onclick = choose;
};

const show = () => {
  document.documentElement.lang = portuguese ? "pt-BR" : "en";
  document.title = `${say("Where to buy", "Onde comprar")} · Protobench`;
  at("title").textContent = say("What to buy", "O que comprar");
  at("languages").setAttribute("aria-label", say("Language", "Idioma"));
  for (const button of at("languages").children) {
    segment(button, (button.dataset.language === "pt") === portuguese, () => {
      portuguese = button.dataset.language === "pt";
      keep("protobench.language", button.dataset.language);
      show();
    });
  }
  const regions = Object.entries(REGIONS).map(([id, name]) => {
    const button = element("button", { type: "button", textContent: of(name) });
    button.dataset.region = id;
    segment(button, id === region, () => {
      region = id;
      keep("protobench.shop.region", id);
      show();
      at("regions").querySelector(`[data-region="${id}"]`).focus();
    });
    return button;
  });
  at("regions").setAttribute("aria-label", say("Stores", "Lojas"));
  at("regions").replaceChildren(...regions);

  const list = wanted(parts);
  const have = had();
  at("list").replaceChildren(...list.map((item) => row(item, have)));
  at("tools").hidden = list.length === 0;
  at("nothing").hidden = list.length > 0;
  at("nothing").firstElementChild.textContent = say(
    "There is no list in this address. Open a project and click Where to buy in its shopping list.",
    "Este endereço não traz uma lista. Abra um projeto e clique em Onde comprar na lista de compras dele.");
  at("nothing").lastElementChild.textContent = say("Open the bench", "Abrir a bancada");
  at("copy").textContent = say("Copy the list", "Copiar a lista");
  at("copy").classList.remove("done");
  at("copy").onclick = async () => {
    const left = new Set(missing());
    const lines = list.filter((item) => left.has(item.id)).map((item) => `${item.count} × ${called(item)}`);
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
    } catch {
      at("copy").textContent = say("Could not copy", "Não deu pra copiar");
      return;
    }
    at("copy").textContent = say("Copied", "Copiado");
    at("copy").classList.add("done");
    clearTimeout(copied);
    copied = setTimeout(() => {
      at("copy").textContent = say("Copy the list", "Copiar a lista");
      at("copy").classList.remove("done");
    }, 2000);
  };
  sum();
  if (list.length === 0) at("sum").textContent = "";
};

parts = (await load("parts.json")) ?? {};
show();
const beside = (name) => load(document.querySelector(`meta[name="protobench-${name}"]`).content);
const [links, money] = await Promise.all([beside("links"), beside("prices")]);
table = read(links);
prices = priced(money);
show();
document.documentElement.dataset.ready = "yes";
addEventListener("hashchange", show);
