// The public page of a project: `…/p/?owner/name`. All of it comes from the
// person's own repository on GitHub, and all of it is somebody else's: it is
// written as text and never as HTML. See docs/project-page.md.

import { card, had, haveBox } from "../shop/card.js";
import { estimate, range, read as priced, today } from "../shop/prices.js";
import { REGIONS, buttons, element, keep, kept, load, notices, read, regionOf, wanted } from "../shop/stores.js";
import { colored, opening } from "./code.js";
import { about, ask, file, isPlain, named, picture, repository, text } from "./github.js";
import { prose } from "./prose.js";
import { TROUBLES } from "./troubles.js";

const PROJECT = 512 * 1024;
const SOURCE = 256 * 1024;
const LINES = 1500;
/// How long the little of the bench that reads a file has to do it.
const PATIENCE = 12_000;
/// How what a repository says it is ends, when Protobench wrote it.
const MADE_WITH = ": a circuit made with Protobench";

const spoken = (navigator.languages?.length ? navigator.languages : [navigator.language ?? ""])
  .map((language) => language.toLowerCase());
let portuguese = (kept("protobench.language") ?? spoken[0]).toLowerCase().startsWith("pt");
const say = (english, inPortuguese) => (portuguese ? inPortuguese : english);
const language = () => (portuguese ? 1 : 0);
const of = (pair) => pair[language()];

const at = (id) => document.getElementById(id);
const inside = (id, tag) => at(id).querySelector(tag);

// What is known so far. Each thing shows when it comes, and all of it is
// written again when the language changes.
const known = {
  at: null, state: "loading", why: "", since: null, project: null, sheet: null, drawing: undefined,
  repository: null, readme: null, translated: undefined, source: null, table: null, prices: null, parts: null,
};
let region = regionOf(spoken);

const out = (link, address) => Object.assign(link, { href: address, target: "_blank", rel: "noopener noreferrer" });

const copies = (button, name, given) => {
  button.textContent = name;
  button.classList.remove("done");
  button.onclick = async () => {
    try {
      await navigator.clipboard.writeText(given());
      button.textContent = say("Copied", "Copiado");
      button.classList.add("done");
    } catch {
      button.textContent = say("Could not copy", "Não deu pra copiar");
    }
    setTimeout(() => { button.textContent = name; button.classList.remove("done"); }, 2000);
  };
};

const segments = (group, pressed, choose) => {
  for (const button of group.children) {
    const its = button.dataset.language ?? button.dataset.region;
    button.setAttribute("aria-pressed", String(its === pressed));
    button.onclick = () => choose(its);
  }
};

/// One line of somebody's text: long ones are cut, and what would turn the
/// text around it is left out.
const line = (words, most = 120) => {
  const plain = String(words).replace(/[\p{Cc}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu, " ").trim();
  const letters = [...plain.slice(0, most * 4)];
  return letters.length > most ? `${letters.slice(0, most - 1).join("")}…` : letters.join("");
};

/// The bench goes where its picture was: the same one another page would have
/// in a frame, which nobody downloads before they ask for it.
const run = () => {
  const bench = element("iframe", { allow: "fullscreen", title: at("name").textContent });
  bench.src = `../embed/?${known.at}&play${innerWidth > 820 ? "&inputs" : ""}&language=${portuguese ? "pt" : "en"}`;
  at("stage").append(bench);
  at("stage").classList.add("runs");
  at("stage").parentElement.classList.add("runs");
  bench.focus();
};

/// What puts the bench in another page. The name in it is of whoever made the
/// project, and it is going to be HTML there.
const frame = (address, name, ways) => {
  const safe = name.replace(/[&<>"']/g, (letter) => `&#${letter.codePointAt(0)};`);
  const from = new URL(`../embed/?${address}${ways}`, location.href).href.replaceAll("&", "&amp;");
  return `<iframe src="${from}" title="${safe}" loading="lazy" allow="fullscreen" `
    + 'style="width: 100%; aspect-ratio: 16 / 10; min-height: 340px; border: 0; border-radius: 12px"></iframe>';
};

const ways = { inputs: true, serial: false, plot: false, code: false, theme: "" };
const showEmbed = () => {
  const { at: address, project } = known;
  at("embed-title").textContent = say("Put it in your page", "Coloque na sua página");
  at("embed-close").textContent = say("Close", "Fechar");
  at("embed-close").onclick = () => at("embed").close();
  at("embed-what").textContent = say("Paste this where your site takes HTML. It is a picture until somebody presses play.",
    "Cole isto onde o seu site aceita HTML. É só uma imagem até alguém apertar o play.");
  const tick = (id, name) => {
    const box = element("input", { type: "checkbox", checked: ways[id], onchange: () => { ways[id] = box.checked; write(); } });
    box.dataset.way = id;
    return element("label", {}, box, name);
  };
  const themes = [["", say("Colors of the page", "Cores da página")], ["light", say("Always light", "Sempre claro")],
    ["dark", say("Always dark", "Sempre escuro")]];
  const theme = element("select", { onchange: () => { ways.theme = theme.value; write(); } },
    ...themes.map(([value, name]) => element("option", { value, textContent: name, selected: value === ways.theme })));
  theme.setAttribute("aria-label", say("Colors", "Cores"));
  at("embed-ways").replaceChildren(tick("inputs", say("Controls", "Controles")), tick("serial", "Serial"), tick("plot", say("Plot", "Gráfico")),
    tick("code", say("Code", "Código")), theme);
  const write = () => {
    const asked = ["inputs", "serial", "plot", "code"].filter((id) => ways[id]).map((id) => `&${id}`).join("") + (ways.theme && `&theme=${ways.theme}`);
    const code = frame(address, line(project.name) || address, asked);
    at("embed-code").value = code;
    copies(at("embed-copy"), say("Copy the code", "Copiar o código"), () => code);
    const look = element("iframe", { title: say("How it looks", "Como fica"), allow: "fullscreen" });
    look.src = `../embed/?${address}${asked}&language=${portuguese ? "pt" : "en"}`;
    if (at("embed-look").firstElementChild?.src !== look.src) at("embed-look").replaceChildren(look);
  };
  at("embed-code").setAttribute("aria-label", say("The code to paste", "O código pra colar"));
  at("embed-code").onfocus = () => at("embed-code").select();
  write();
};

/// The link of a project, to give to somebody.
const shared = (address) => {
  const through = document.querySelector('meta[name="protobench-share"]')?.content ?? "";
  return /^https:\/\/[^\s?#]+$/.test(through) ? `${through.replace(/\/$/, "")}/${address}` : `${location.origin}${location.pathname}?${address}`;
};

const showTop = () => {
  const { at: address, project, repository: its } = known;
  const name = line(project.name) || address;
  document.title = `${name} · Protobench`;
  at("name").textContent = name;
  const whose = element("a", { textContent: address });
  out(whose, repository(address));
  const author = project.author && line(project.author, 80);
  at("author").replaceChildren(...(author ? [say("By ", "Por "), element("bdi", { textContent: author }), " · "] : []), whose);

  const description = line(its?.description ?? "", 400);
  const own = description.endsWith(MADE_WITH) ? "" : description;
  const lead = own || (known.readme?.shown.length ? "" : line(opening(known.source?.text ?? ""), 600));
  at("lead").textContent = lead;
  at("lead").hidden = !lead;
  document.querySelector('meta[name="description"]').content = lead || say(
    "A circuit made with Protobench: see it run, what it takes and how it is wired.",
    "Um circuito feito com o Protobench: veja funcionar, o que ele leva e como se monta.");

  const open = `../?open=${address}`;
  at("run").textContent = say("Run it", "Rodar");
  at("run").onclick = run;
  at("picture").alt = say(`The bench of ${name}`, `A bancada de ${name}`);
  at("open").href = open;
  at("open").textContent = say("Open in Protobench", "Abrir no Protobench");
  at("remix").href = `${open}&remix`;
  at("remix").textContent = "Remix";
  at("remix").title = say("A copy in your GitHub, to change", "Uma cópia no seu GitHub, pra mudar");
  copies(at("copy"), say("Copy the link", "Copiar o link"), () => shared(address));
  at("share").textContent = say("Embed", "Incorporar");
  at("share").onclick = () => { showEmbed(); at("embed").showModal(); };
  if (at("embed").open) showEmbed();

  const facts = [];
  const license = line(project.license, 40);
  const terms = element("a", { textContent: license });
  out(terms, `https://spdx.org/licenses/${encodeURIComponent(license)}.html`);
  facts.push([say("License", "Licença"), terms]);
  if (known.sheet) facts.push([say("Parts", "Componentes"), String(known.sheet.parts)]);
  if (its?.pushed) {
    const day = its.pushed.toLocaleDateString(portuguese ? "pt-BR" : "en", { dateStyle: "long" });
    facts.push([say("Changed", "Mudou em"), day]);
  }
  if (its?.stars) facts.push([say("Stars", "Estrelas"), its.stars.toLocaleString(portuguese ? "pt-BR" : "en")]);
  at("facts").replaceChildren(...facts.flatMap(([what, value]) => [
    element("dt", { textContent: what }), element("dd", {}, value)]));
};

/// The README in the language of the page, when its author wrote one: it is
/// asked for only by who reads it, and only when the first one links to it.
const translate = async () => {
  const name = known.readme?.others[portuguese ? "pt" : "en"];
  if (!name || known.translated !== undefined) return;
  known.translated = null;
  const its = await ask(file(known.at, name), 64 * 1024);
  known.translated = its.state === "there" ? prose(text(its), known.at) : false;
  show();
};

const showWords = () => {
  const isOther = known.readme?.others[portuguese ? "pt" : "en"] !== undefined;
  // Until the other comes there is none, rather than one in the wrong language.
  const readme = isOther && known.translated !== false ? known.translated : known.readme;
  at("words").hidden = !readme?.shown.length;
  if (!readme?.shown.length) return;
  const rest = readme.more ? say("Read the rest on GitHub", "Ler o resto no GitHub")
    : say("See it on GitHub, with its pictures", "Ver no GitHub, com as imagens");
  const more = element("p", {}, out(element("a", { textContent: rest }), repository(known.at)));
  at("words").replaceChildren(...readme.shown, ...(readme.more || readme.hasPictures ? [more] : []));
};

const showSchematic = () => {
  const { drawing } = known;
  at("schematic").hidden = !drawing;
  if (!drawing) return;
  inside("schematic", "h2").textContent = say("Schematic", "Esquemático");
  const paper = inside("schematic", ".paper");
  const note = inside("schematic", ".note");
  paper.hidden = drawing === "late";
  note.hidden = drawing !== "late";
  note.textContent = say("This circuit is too large to be drawn here. The bench draws it.",
    "Este circuito é grande demais pra ser desenhado aqui. A bancada desenha.");
  if (drawing === "late") return;
  paper.href = drawing;
  paper.setAttribute("aria-label", say("The schematic, larger", "O esquemático, maior"));
  const picture = paper.firstElementChild;
  if (picture.src !== drawing) picture.src = drawing;
  picture.alt = say("The circuit as an electrical diagram. The same is in words under How to wire it.",
    "O circuito em esquema elétrico. O mesmo está em palavras em Como montar.");
};

const showList = () => {
  const { sheet, parts, table } = known;
  at("buy").hidden = !sheet || !parts;
  if (!sheet || !parts) return;
  inside("buy", "h2").textContent = say("What to buy", "O que comprar");
  at("regions").setAttribute("aria-label", say("Stores", "Lojas"));
  at("regions").replaceChildren(...Object.entries(REGIONS).map(([id, name]) => {
    const button = element("button", { type: "button", textContent: of(name) });
    button.dataset.region = id;
    return button;
  }));
  segments(at("regions"), region, (picked) => {
    region = picked;
    keep("protobench.shop.region", picked);
    showList();
    at("regions").querySelector('[aria-pressed="true"]').focus();
  });
  const have = had();
  const items = new Map(wanted(parts, sheet.list).map((item) => [item.id, item]));
  at("list").replaceChildren(...sheet.buy.slice(0, 200).map((buy) => {
    const item = items.get(buy.id);
    const picture = element("div", { className: "picture" });
    if (item?.part.picture) {
      picture.append(element("img", { src: `../shop/pictures/${item.part.picture}`, alt: "", loading: "lazy" }));
    }
    const what = element("div", { className: "what" }, element("h3", {},
      element("span", { className: "count", textContent: String(buy.count) }), ` ${of(buy.name)}`));
    const purpose = line(of(buy.purpose), 300);
    if (purpose) what.append(element("p", { textContent: purpose, dir: "auto" }));
    const row = element("li", { className: have.has(buy.id) ? "had" : "" }, picture, what, element("div", { className: "buy" },
      ...(item ? buttons(table, item, region, language()) : [])));
    if (item) what.append(haveBox(buy.id, language(), (isHere) => { row.classList.toggle("had", isHere); showKit(); }));
    row.dataset.id = buy.id;
    return row;
  }));
  showKit();
};

/// The kit in one click, of what the person does not have yet, and under the
/// list what has to be said of the stores.
const showKit = () => {
  const { sheet, parts, table, prices } = known;
  const have = had();
  const left = wanted(parts, sheet.list).filter(({ id }) => !have.has(id));
  const cost = estimate(prices, left, region, today());
  const money = cost ? of(range(cost.total, region)) : "";
  card(at("kit"), { table, list: left, region, language: language(), money, heading: "h3", drawn: showStores });
  at("to-kit").hidden = at("kit").hidden;
  at("to-kit").textContent = say("Buy the kit", "Comprar o kit");
};

const showStores = () => {
  const { sheet } = known;
  const { over, foot } = notices(at("buy"), language());
  at("paid").hidden = over === null;
  at("paid").textContent = over ?? "";
  const list = element("a", { href: `../shop/#${sheet.list}`, textContent: say("Only the list, in a page of its own", "Só a lista, em uma página própria") });
  at("foot").replaceChildren(
    element("p", { textContent: say(
      "The stores set the price, the stock and the delivery. Look at the value and the count before you buy.",
      "Preço, estoque e entrega são de cada loja. Confira o valor e a quantidade antes de comprar.") }),
    element("p", {}, list),
    ...(foot ? [element("p", { textContent: foot })] : []));
};

const showWiring = () => {
  const { sheet } = known;
  at("wiring").hidden = !sheet || sheet.legs.length + sheet.wires.length === 0;
  if (!sheet) return;
  inside("wiring", "h2").textContent = say("How to wire it", "Como montar");
  at("steps").hidden = !known.steps;
  at("steps").textContent = say("Step by step, with pictures", "Passo a passo, com figuras");
  if (known.steps) at("steps").href = of(known.steps);
  const cell = (words) => element("td", { textContent: line(words, 200), dir: "auto" });
  const head = (...names) => element("thead", {}, element("tr", {},
    ...names.map((name) => element("th", { scope: "col", textContent: name }))));
  const legs = element("tbody");
  let last = null;
  for (const leg of sheet.legs.slice(0, 1000)) {
    if (leg.part !== last) {
      const title = element("bdi", { textContent: line(leg.title) });
      const what = element("span", { textContent: ` ${of(leg.what)}` });
      legs.append(element("tr", {}, element("th", { colSpan: 3, scope: "rowgroup" }, title, what)));
      last = leg.part;
    }
    legs.append(element("tr", {}, cell(of(leg.leg)), cell(of(leg.at)), cell(of(leg.joined))));
  }
  at("legs").parentElement.hidden = sheet.legs.length === 0;
  at("legs").replaceChildren(head(say("Leg", "Perna"), say("Goes in", "Vai em"), say("Joined to", "Ligada a")), legs);
  const wires = sheet.wires.slice(0, 1000).map((wire) => {
    const color = element("td");
    if (wire.color) {
      const swatch = element("span", { className: "swatch" });
      swatch.style.background = wire.color[1];
      color.append(swatch, of(wire.color[0]));
    }
    return element("tr", {}, cell(of(wire.from)), cell(of(wire.to)), color);
  });
  at("wires").parentElement.hidden = wires.length === 0;
  at("wires").replaceChildren(head(say("Wire from", "Fio de"), say("To", "Até"), say("Color", "Cor")), element("tbody", {}, ...wires));
};

const showCode = () => {
  const { source } = known;
  at("code").hidden = !source;
  if (!source) return;
  inside("code", "h2").textContent = say("Code", "Código");
  copies(at("copy-code"), say("Copy the code", "Copiar o código"), () => source.text);
  const { made, more } = colored(source.text, LINES);
  at("source").replaceChildren(made);
  at("source").setAttribute("aria-label", source.name);
  const note = inside("code", ".note");
  const all = element("a", { textContent: source.name });
  out(all, `${repository(known.at)}/blob/HEAD/${source.name}`);
  note.hidden = false;
  note.replaceChildren(more || source.cut ? say("The rest is on GitHub: ", "O resto está no GitHub: ") : say("On GitHub: ", "No GitHub: "), all);
};

const show = () => {
  document.documentElement.lang = portuguese ? "pt-BR" : "en";
  at("languages").setAttribute("aria-label", say("Language", "Idioma"));
  at("gallery").textContent = say("Gallery", "Galeria");
  segments(at("languages"), portuguese ? "pt" : "en", (picked) => {
    portuguese = picked === "pt";
    translate();
    keep("protobench.language", picked);
    show();
  });
  const { state } = known;
  at("loading").hidden = state !== "loading";
  at("loading").textContent = say("Opening the project…", "Abrindo o projeto…");
  at("project").hidden = state !== "there";
  at("nothing").hidden = state === "loading" || state === "there";
  at("stale").hidden = !(state === "there" && known.since);
  if (state === "there") {
    const when = known.since && new Date(known.since).toLocaleString(portuguese ? "pt-BR" : "en", { dateStyle: "medium", timeStyle: "short" });
    at("stale").textContent = say(`GitHub did not answer. This is the project as you saw it on ${when}.`,
      `O GitHub não respondeu. Este é o projeto como você viu em ${when}.`);
    for (const part of [showTop, showWords, showSchematic, showList, showWiring, showCode]) part();
  } else if (state !== "loading") {
    const told = TROUBLES[state];
    document.title = `${told[language()]} · Protobench`;
    inside("nothing", "h1").textContent = told[language()];
    inside("nothing", "p").textContent = told[2 + language()];
    inside("nothing", ".why").textContent = line(known.why, 200);
    inside("nothing", ".why").hidden = !known.why;
    at("again").hidden = state !== "busy" && state !== "away";
    at("again").textContent = say("Try again", "Tentar de novo");
    at("again").onclick = () => location.reload();
    at("else").textContent = say("Open the bench", "Abrir a bancada");
    at("else").href = "../";
  }
  document.documentElement.dataset.state = state;
};

/// What can be told of a project before what reads it is here: enough for the
/// name to show at once. Whether it is a project is not decided by this.
const glance = (told) => {
  try {
    const project = JSON.parse(told);
    const isLikely = typeof project.name === "string" && typeof project.license === "string"
      && typeof project.firmware === "string" && Array.isArray(project.parts) && Array.isArray(project.wires);
    return isLikely ? { ...project, author: typeof project.author === "string" ? project.author : null } : null;
  } catch {
    return null;
  }
};

/// Has the file read, away from the page, and hears what is in it.
const study = (told, hear) => new Promise((done) => {
  const reader = new Worker(new URL("reader.js", import.meta.url), { type: "module" });
  const end = () => { clearTimeout(late); reader.terminate(); done(); };
  // The first wait is for the network, which has its own pace.
  let late = setTimeout(end, 60_000);
  reader.onmessage = ({ data }) => {
    clearTimeout(late);
    late = setTimeout(end, PATIENCE);
    hear(data);
    if ("steps" in data) end();
  };
  reader.onerror = (event) => { event.preventDefault(); end(); };
  reader.postMessage(told);
});

const trouble = (state, why = "") => { Object.assign(known, { state, why }); show(); };

const open = async () => {
  known.at = named(location.search);
  if (!known.at) return trouble("unnamed");
  let answer = await ask(file(known.at, "project.json"), PROJECT);
  if (answer.state === "missing") {
    // Given another name, or not a project, or not there: GitHub knows.
    const its = await about(known.at);
    if (its.state !== "there") return trouble(its.state);
    if (its.at.toLowerCase() === known.at.toLowerCase()) return trouble("invalid");
    known.at = its.at;
    history.replaceState(null, "", `?${its.at}`);
    answer = await ask(file(known.at, "project.json"), PROJECT);
  }
  if (answer.state !== "there") return trouble(answer.state);
  if (answer.cut) return trouble("invalid");
  const told = text(answer);
  known.since = answer.since;
  known.project = glance(told);
  if (known.project) { known.state = "there"; show(); }

  const { at: address } = known;
  const stores = async () => {
    const beside = (name) => load(document.querySelector(`meta[name="protobench-${name}"]`).content);
    const [parts, table, prices] = await Promise.all([load("../shop/parts.json"), beside("links"), beside("prices")]);
    Object.assign(known, { parts: parts ?? {}, table: read(table), prices: priced(prices) });
    show();
  };
  const source = async (name) => {
    if (!isPlain(name)) return;
    const its = await ask(file(address, name), SOURCE);
    if (its.state !== "there") return;
    known.source = { name, text: text(its), cut: its.cut };
    show();
  };
  const all = [
    study(told, (heard) => {
      if (heard.sheet) {
        const sheet = JSON.parse(heard.sheet);
        if (sheet.wrong) { trouble(sheet.wrong, sheet.why); return; }
        Object.assign(known, { sheet, project: sheet, state: "there" });
        show();
      } else if (heard.schematic !== undefined && known.sheet) {
        known.drawing = heard.schematic && URL.createObjectURL(new Blob([heard.schematic], { type: "image/svg+xml" }));
        show();
      } else if (heard.steps && known.sheet) {
        // One in each language, opened under the policy of this page.
        known.steps = heard.steps.map((page) => URL.createObjectURL(new Blob([page], { type: "text/html;charset=utf-8" })));
        show();
      }
    }).then(() => {
      // Nothing was heard of the file: it cannot be told whether it is one.
      if (!known.sheet && known.state === "loading") trouble("invalid");
      if (known.sheet && known.drawing === undefined) { known.drawing = "late"; show(); }
    }),
    stores(),
    source(known.project?.source),
    picture(address).then((its) => {
      if (!its) return;
      at("picture").src = its;
      at("picture").hidden = false;
    }),
    about(address).then((its) => { if (its.state === "there") { known.repository = its; show(); } }),
    ask(file(address, "README.md"), 64 * 1024).then((its) => {
      if (its.state !== "there") return null;
      known.readme = prose(text(its), address);
      show();
      return translate();
    }),
  ];
  await Promise.all(all);
};

// The preview is not left running behind a window that was closed.
at("embed").addEventListener("close", () => at("embed-look").replaceChildren());
show();
await open();
document.documentElement.dataset.ready = "yes";
