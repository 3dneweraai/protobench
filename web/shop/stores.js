// What the pages know of the stores: which there are, where each has a part,
// whether a link pays a commission, and what has to be said when one does. It
// is of the page where parts are bought, `web/shop/`, and of the page of a
// project, `web/p/`. Neither the list nor the table of links is to be trusted
// to be right: a list may be typed by anyone, and a table with a mistake in it
// leaves the plain searches. See docs/shopping-list.md.
//
// Where a language is asked for, 0 is English and 1 is Portuguese.

export const has = (of, key) => of !== null && typeof of === "object" && Object.hasOwn(of, key);

// What the browser keeps. Closed to a page, it is as if nothing was kept.
export const kept = (key) => { try { return localStorage.getItem(key); } catch { return null; } };
export const keep = (key, value) => { try { localStorage.setItem(key, value); } catch {} };

export const REGIONS = { br: ["Brazil", "Brasil"], world: ["International", "Internacional"] };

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
  { host: /(^|\.)amazon\.com(\.br)?$/, short: /^amzn\.to$/, plain: ["k"], cart: /^(ASIN|Quantity)\.\d+$/, pays: ["tag", "AssociateTag"], amazon: true },
  { host: /(^|\.)mercadolivre\.com(\.br)?$/, short: /^meli\.la$/, plain: [], pays: ["matt_tool", "matt_word"], path: /^\/(sec|social)\// },
  { host: /(^|\.)shopee\.com\.br$/, short: /^(s\.shopee\.com\.br|shope\.ee)$/, plain: ["keyword"], pays: ["affiliate_id", "mmp_pid"] },
  { host: /(^|\.)aliexpress\.com$/, short: /^s\.click\.aliexpress\.com$/, plain: ["SearchText"], pays: ["aff_fcid", "aff_short_key", "aff_trace_key"] },
];

// Whether buying through an address pays a commission. One with the mark of an
// affiliate does, whatever the table says, and one that is surely plain does
// not, unless the table says so. Of the rest the table is believed, and with
// nothing said it counts as paid: a notice too many is no harm.
export const pays = (url, told) => {
  const { hostname, pathname, searchParams } = new URL(url);
  const look = LOOKS.find(({ host, short }) => host.test(hostname) || short.test(hostname));
  if (look) {
    const isMarked = look.short.test(hostname) || look.path?.test(pathname) || look.pays.some((key) => searchParams.get(key))
      || searchParams.get("utm_medium") === "affiliates";
    if (isMarked) return true;
    const isPlain = [...searchParams.keys()].every((key) => look.plain.includes(key) || look.cart?.test(key));
    if (isPlain) return told === true;
  }
  return told !== false;
};
export const isAmazon = (url) => {
  const { hostname } = new URL(url);
  return LOOKS.some(({ host, short, amazon }) => amazon && (host.test(hostname) || short.test(hostname)));
};

// A link of the table: an address, or an address and whether it pays.
export const link = (told, paid) => {
  const url = typeof told === "string" ? told : has(told, "url") ? told.url : null;
  if (typeof url !== "string" || !url.startsWith("https://") || !URL.canParse(url)) return null;
  return { url, paid: has(told, "paid") ? told.paid : paid };
};

// How a store is given a whole cart in one address: the address, with `{items}`
// where the things go, how each is written there, and what goes between them.
// `null` when what the table says cannot make one.
const cart = (told, paid) => {
  const found = link(told, paid);
  if (!found || found.url.split("{items}").length !== 2) return null;
  const { item, between = "&" } = told;
  if (typeof item !== "string" || !item.includes("{id}") || !item.includes("{count}")) return null;
  return typeof between === "string" ? { ...found, item, between } : null;
};

// The table with only what is right in it.
export const read = (table) => {
  const stores = {};
  for (const [id, told] of Object.entries((has(table, "stores") && table.stores) || {})) {
    if (typeof told?.name !== "string" || !told.name.trim() || !has(REGIONS, told.region)) continue;
    const { paid } = told;
    stores[id] = { name: told.name.trim().slice(0, 40), region: told.region, paid, search: link(told.search, paid), cart: cart(told.cart, paid) };
  }
  for (const region of Object.keys(REGIONS)) {
    if (Object.values(stores).some((store) => store.region === region)) continue;
    for (const [id, store] of Object.entries(PLAIN)) if (store.region === region) stores[id] = store;
  }
  const inside = (name) => (has(table, name) && table[name]) || {};
  return { stores, links: inside("links"), products: inside("products") };
};

export const load = async (from) => {
  try {
    const answer = await fetch(from, { cache: "no-cache", signal: AbortSignal.timeout(6000) });
    return answer.ok ? await answer.json() : null;
  } catch {
    return null;
  }
};

// A value as `220 Ω` or `100 nF`: anything else in its place is no value.
const VALUE = /^\d{1,4}(\.\d{1,3})? ?[pnµmkM]?[ΩF]$/;

// The list as an address has it: `uno=1&resistor:220%20%CE%A9=5`.
export const wanted = (parts, text) => {
  const list = new Map();
  for (const piece of text.split("&").slice(0, 200)) {
    let said;
    try { said = decodeURIComponent(piece); } catch { continue; }
    const [, kind, value, count] = said.match(/^([a-z0-9_]{1,40})(?::([^=]{1,40}))?=(\d{1,3})$/) ?? [];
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

export const called = ({ part, value }, language) => part.name[language].replace("{value}", value);

// What to look for in a store: `220 ohm` and `10k`, as stores write them.
const query = ({ part, value }, language) => {
  const plain = (value ?? "").replace(/ ?([kM])Ω$/, "$1").replace(/ ?Ω$/, " ohm").replace("µ", "u").replace(/ ?([pnu]F)$/, "$1");
  return part.search[language].replace("{value}", plain);
};
const slug = (text) => text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
  .replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

// Where a store has it: the link of that very value, the one of the kind, or
// a search.
export const where = (table, item, id, language) => {
  const store = table.stores[id];
  for (const key of [item.id, item.kind]) {
    const links = has(table.links, key) ? table.links[key] : null;
    const found = has(links, id) && link(links[id], store.paid);
    if (found) return { url: found.url, paid: pays(found.url, found.paid) };
  }
  if (!store.search) return null;
  const text = query(item, language);
  const url = store.search.url.replace("{query}", encodeURIComponent(text)).replace("{slug}", slug(text));
  return { url, paid: pays(url, store.search.paid) };
};

export const element = (name, set = {}, ...inside) => {
  const made = Object.assign(document.createElement(name), set);
  made.append(...inside);
  return made;
};

// A button for each store of a region that has the item. One that pays says
// so to whoever cannot see the page, and to a search engine.
export const buttons = (table, item, region, language) => {
  const say = (english, inPortuguese) => (language === 1 ? inPortuguese : english);
  const made = [];
  for (const [id, store] of Object.entries(table?.stores ?? {})) {
    if (store.region !== region) continue;
    const found = where(table, item, id, language);
    if (!found) continue;
    const button = element("a", {
      className: "store", href: found.url, target: "_blank", textContent: store.name,
      rel: found.paid ? "sponsored noopener" : "noopener",
    });
    button.setAttribute("aria-label",
      `${store.name}: ${called(item, language)}${found.paid ? say(" (paid link)", " (link pago)") : ""}`);
    // Outside Brazil Amazon asks for a word near each of its links.
    if (found.paid && store.region === "world" && isAmazon(found.url)) {
      button.append(element("small", { textContent: say("ad", "publi") }));
    }
    button.dataset.store = id;
    made.push(button);
  }
  return made;
};

// What has to be said of the buttons inside an element, once for all of them:
// a line over them, and a sentence at the foot. `null` when there is nothing.
export const notices = (inside, language) => {
  const say = (english, inPortuguese) => (language === 1 ? inPortuguese : english);
  const sponsored = [...inside.querySelectorAll('a[rel~="sponsored"]')];
  return {
    over: sponsored.length > 0 ? say("Ads: links that pay a commission", "Publicidade: links com comissão") : null,
    // Word by word what the contract of Amazon asks for, in either language.
    foot: sponsored.some((button) => isAmazon(button.href))
      ? say("As an Amazon Associate I earn from qualifying purchases.",
        "Como participante do Programa de Associados da Amazon, sou remunerado pelas compras qualificadas efetuadas.")
      : null,
  };
};

// The region the person picked last, or the one their languages tell of.
export const regionOf = (spoken) => {
  const region = kept("protobench.shop.region");
  if (has(REGIONS, region)) return region;
  return spoken.some((language) => language === "pt" || language === "pt-br") ? "br" : "world";
};

// The few factories of boards for when the table has none. A board of up to
// 100 mm at each side is of the cheapest service of all of them.
const MADE_BY = {
  jlcpcb: { name: "JLCPCB", region: "world", url: "https://cart.jlcpcb.com/quote?orderType=1&stencilLayer=2&stencilWidth={width}&stencilLength={height}&stencilCounts=5", paid: false },
  pcbway: { name: "PCBWay", region: "world", url: "https://www.pcbway.com/orderonline.aspx?x={width}&y={height}&num=5&Layersquote=2", paid: false },
  "pcb-market": { name: "PCB Market", region: "br", url: "https://pcbmarket.com.br/quote?width={width}&height={height}&layers=2&quantity=5", paid: false },
};

// The factories of the table, `factories` in it, with the size of a board in
// the address of those that take one: `{width}` and `{height}`.
export const factories = (table, [width, height]) => {
  const right = (of) => Object.values(of ?? {}).flatMap((told) => {
    const found = link(told, true);
    if (!found || typeof told.name !== "string" || !told.name.trim() || !has(REGIONS, told.region)) return [];
    const url = found.url.replace("{width}", width).replace("{height}", height);
    // Nothing is known of how the links of a factory look, so one counts as
    // paid unless the table says that it is not.
    return [{ name: told.name.trim().slice(0, 40), region: told.region, url, paid: told.paid !== false }];
  });
  const told = right(has(table, "factories") ? table.factories : null);
  return told.length > 0 ? told : right(MADE_BY);
};
