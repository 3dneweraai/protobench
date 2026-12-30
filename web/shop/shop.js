// The page where the parts of a project are bought. The list comes in the
// address, after the #, and the store links from a table beside the page, or
// wherever the page says it is. What both are read with is in stores.js, which
// the page of a project uses too. What it all costs, more or less, is worked
// out in prices.js from another such table, and is not told when there is
// none. See docs/shopping-list.md.

import { cost, estimate, looked, range, read as priced, today } from "./prices.js";
import { REGIONS, buttons, called, element, keep, kept, load, notices, read, regionOf, wanted } from "./stores.js";

const spoken = (navigator.languages?.length ? navigator.languages : [navigator.language ?? ""])
  .map((language) => language.toLowerCase());
const picked = kept("protobench.language");
let portuguese = (picked ?? spoken[0]).toLowerCase().startsWith("pt");
const say = (english, inPortuguese) => (portuguese ? inPortuguese : english);
const language = () => (portuguese ? 1 : 0);
const of = (pair) => pair[language()];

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

let region = regionOf(spoken);

let parts = {};
// Nothing until it was asked for: a button does not change under a finger.
let table = null;
let prices = null;
let copied = 0;

// The buttons of the stores of the region, for one thing.
const buy = (item) => element("div", { className: "buy" }, ...buttons(table, item, region, language()));

// Kept on one line.
const packs = ({ packs, pack }) => (packs === 1 ? say(`pack of ${pack}`, `pacote com ${pack}`)
  : say(`${packs} packs of ${pack}`, `${packs} pacotes com ${pack}`)).replaceAll(" ", "\u00a0");

const row = (item, have) => {
  const name = called(item, language());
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
  const box = element("input", { type: "checkbox", checked: have.has(item.id) });
  box.addEventListener("change", () => {
    const now = had();
    if (box.checked) now.add(item.id); else now.delete(item.id);
    keep(HAVE, JSON.stringify([...now]));
    line.classList.toggle("had", box.checked);
    sum();
  });
  what.append(element("label", { className: "have" }, box, say("I already have this", "Já tenho")));
  const line = element("li", { className: have.has(item.id) ? "had" : "" }, picture, what, buy(item));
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
    const names = list.filter(({ id }) => told.unknown.includes(id)).map((item) => called(item, language())).join(", ");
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
    buy({ id: `kit:${id}`, kind: "kit", part: { name, search: name } }));
    at("cost").append(offer);
  }
  return ` · ${of(range(told.total, region))}`;
};

const missing = () => [...document.querySelectorAll("#list > li:not(.had)")].map((line) => line.dataset.id);

const sum = () => {
  const ids = new Set(missing());
  const money = total(wanted(parts, location.hash.slice(1)).filter(({ id }) => ids.has(id)));
  tell();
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
const tell = () => {
  const notes = [];
  if (at("list").children.length > 0) {
    notes.push(say(
      "The stores set the price, the stock and the delivery. Look at the value and the count before you buy.",
      "Preço, estoque e entrega são de cada loja. Confira o valor e a quantidade antes de comprar."));
  }
  const { over, foot } = notices(document.querySelector("main"), language());
  at("paid").hidden = over === null;
  at("paid").textContent = over ?? "";
  if (foot) notes.push(foot);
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

  const list = wanted(parts, location.hash.slice(1));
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
    const lines = list.filter((item) => left.has(item.id)).map((item) => `${item.count} × ${called(item, language())}`);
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
