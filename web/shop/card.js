// The kit in one click, as it is drawn: which store, the one button that opens
// it, what goes in the cart and what does not. It is of the page where parts
// are bought and of the page of a project. What the button opens is worked out
// in kit.js. See docs/shopping-list.md.

import { kit } from "./kit.js";
import { called, element, isAmazon, keep, kept } from "./stores.js";

const HAVE = "protobench.shop.have";
/// What the person said they already have, by what each line of a list goes by.
export const had = () => {
  try {
    const list = JSON.parse(kept(HAVE) ?? "[]");
    return new Set(Array.isArray(list) ? list.filter((id) => typeof id === "string") : []);
  } catch {
    return new Set();
  }
};
/// The box of a line, that says it is not to be bought.
export const haveBox = (id, language, changed) => {
  const box = element("input", { type: "checkbox", checked: had().has(id) });
  box.addEventListener("change", () => {
    const now = had();
    if (box.checked) now.add(id); else now.delete(id);
    keep(HAVE, JSON.stringify([...now]));
    changed(box.checked);
  });
  return element("label", { className: "have" }, box, language === 1 ? "Já tenho" : "I already have this");
};

// The store of each region is kept by itself: picking one in Brazil says
// nothing of anywhere else.
const STORE = (region) => `protobench.shop.store.${region}`;

// The store picked last; with none, the first that has a cart for some of the
// list, and with none of those the first there is.
const picked = (table, list, region, language) => {
  const stores = Object.entries(table.stores).filter(([, store]) => store.region === region).map(([id]) => id);
  const last = kept(STORE(region));
  if (stores.includes(last)) return { stores, store: last };
  return { stores, store: stores.find((id) => kit(table, list, id, language).cart) ?? stores[0] };
};

// Which page is next, in a store with no cart. Another list or another store
// begins again.
const steps = { of: "", next: 0 };

const paying = (link, { url, paid }, region, say) => {
  Object.assign(link, { href: url, target: "_blank", rel: paid ? "sponsored noopener" : "noopener" });
  // The word Amazon asks for near each of its links, outside Brazil.
  if (paid && region === "world" && isAmazon(url)) link.append(element("small", { textContent: say("ad", "publi") }));
  return link;
};

/// Draws the kit of a list inside `box`, or hides it when there is nothing to
/// buy. `money` is what it all costs, in words, when that is known, and
/// `heading` the tag of its title. `drawn` is called each time, for what has to
/// be said of the links.
export const card = (box, { table, list, region, language, money = "", heading = "h2", drawn = () => {} }) => {
  const say = (english, inPortuguese) => (language === 1 ? inPortuguese : english);
  const again = () => card(box, { table, list, region, language, money, heading, drawn });
  const { stores, store } = table && list.length > 0 ? picked(table, list, region, language) : { stores: [], store: undefined };
  box.hidden = store === undefined;
  if (box.hidden) { box.replaceChildren(); drawn(); return; }
  const its = table.stores[store].name;
  const { cart, inside, pages } = kit(table, list, store, language);

  const pick = element("div", { className: "segments" }, ...stores.map((id) => {
    const button = element("button", { type: "button", textContent: table.stores[id].name });
    button.dataset.pick = id;
    button.setAttribute("aria-pressed", String(id === store));
    button.addEventListener("click", () => {
      keep(STORE(region), id);
      again();
      box.querySelector('[aria-pressed="true"]').focus();
    });
    return button;
  }));
  pick.setAttribute("role", "group");
  pick.setAttribute("aria-label", say("Where to buy the kit", "Onde comprar o kit"));

  const main = element("a", { className: "button main", id: "buy-kit" });
  const notes = [];
  const more = [];
  const all = list.length;
  if (cart) {
    main.textContent = say(`Fill the cart · ${its}`, `Encher o carrinho · ${its}`);
    paying(main, cart, region, say);
    notes.push(inside.length === all
      ? say("The store opens with all of it in the cart, but for what it ran out of. You look it over, and pay there.",
        "A loja abre com tudo no carrinho, menos o que estiver em falta. Você confere e paga lá.")
      : say(`The store opens with ${inside.length} of the ${all} items in the cart, but for what it ran out of. The others are below.`,
        `A loja abre com ${inside.length} dos ${all} itens no carrinho, menos o que estiver em falta. Os outros estão logo abaixo.`));
    if (pages.length > 0) {
      const missing = pages.map(({ item, to }) => {
        const name = `${item.count} × ${called(item, language)}`;
        return element("li", {}, to ? paying(element("a", { textContent: name }), to, region, say) : name);
      });
      more.push(element("div", { className: "missing" },
        element("p", { textContent: say("Not in this cart, look for them:", "Fora deste carrinho, procure por:") }), element("ul", {}, ...missing)));
    }
    const lines = inside.map(({ item, packs, pack }) => {
      const name = called(item, language);
      return element("li", { textContent: pack === 1 ? `${packs} × ${name}`
        : say(`${packs} × pack of ${pack}: ${name}`, `${packs} × pacote com ${pack}: ${name}`) });
    });
    more.push(element("details", {}, element("summary", { textContent: say("What goes in the cart", "O que vai no carrinho") }),
      element("ul", {}, ...lines)));
  } else {
    const there = pages.filter(({ to }) => to);
    const of = JSON.stringify([store, there.map(({ to }) => to.url)]);
    if (steps.of !== of) Object.assign(steps, { of, next: 0 });
    const n = steps.next % Math.max(there.length, 1);
    const next = there[n];
    if (next) {
      const name = `${next.item.count} × ${called(next.item, language)}`;
      main.textContent = say(`Open ${n + 1} of ${there.length}: ${name}`, `Abrir ${n + 1} de ${there.length}: ${name}`);
      paying(main, next.to, region, say);
      // After the browser took the address of this one; after the last, the first.
      main.addEventListener("click", () => setTimeout(() => { steps.next = n + 1; again(); box.querySelector("#buy-kit").focus(); }));
    }
    main.hidden = !next;
    notes.push(say(`${its} has no link that fills a cart. The button opens the page of each item, one at a time.`,
      `${its} não tem link que enche o carrinho. O botão abre a página de cada item, um por vez.`));
  }

  const count = `${all} ${all === 1 ? "item" : say("items", "itens")}`;
  box.replaceChildren(
    element("div", { className: "what" }, element(heading, { textContent: say("The whole kit", "O kit inteiro") }),
      element("p", { className: "sum", textContent: money ? `${count} · ${money}` : count })),
    ...(stores.length > 1 ? [pick] : []), main,
    element("p", { className: "note", textContent: notes.join(" ") }), ...more);
  drawn();
};
