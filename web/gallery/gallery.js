// The public gallery: what people who said yes made, and what is ours. The list
// is `gallery.json`, which `scripts/gallery.mjs` writes when the site is built.
// All of it but ours was written by strangers, so it is looked at again here: it
// is text and never HTML, every address is made here out of the name of a
// repository, and nothing of a project runs before somebody opens it. See
// docs/gallery.md.

import { element, has, keep, kept, load } from "../shop/stores.js";
import { named, picture, repository } from "../p/github.js";

const REPORT = "https://github.com/3dneweraai/protobench/issues/new";
/// How many cards come at a time, and how many parts one names.
const PAGE = 24;
const PARTS = 4;
/// What the table of the parts has one name for each color of.
const NAMES = { led: ["LED", "LED"] };

const spoken = navigator.languages?.length ? navigator.languages : [navigator.language ?? ""];
let portuguese = (kept("protobench.language") ?? spoken[0]).toLowerCase().startsWith("pt");
const say = (english, inPortuguese) => (portuguese ? inPortuguese : english);
/// A text of ours, in two languages, or one of somebody's, in theirs.
const of = (text) => (Array.isArray(text) ? text[portuguese ? 1 : 0] : text);
const at = (id) => document.getElementById(id);

let all = null;
let table = {};
let shown = PAGE;
const asked = new URLSearchParams(location.search);
const wanted = { part: asked.get("part") ?? "", board: asked.get("board") ?? "", by: asked.get("by") === "stars" ? "stars" : "new" };

/// One line of a text, with nothing in it that turns the text around it.
const line = (words, most) => {
  const letters = [...String(words).slice(0, most * 4).replace(/[\p{Cc}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu, " ").trim()];
  return letters.length > most ? `${letters.slice(0, most - 1).join("")}…` : letters.join("");
};

/// What a part is called in few words: the table says it for a shop, with what
/// it is sold with after a comma.
const called = (kind) => {
  const name = has(NAMES, kind) ? NAMES[kind] : table[kind].name;
  return of(name).replace("{value}", "").split(",")[0].trim();
};

/// A project of the list as it is shown, or `null` for what is not one.
const project = (told) => {
  if (told === null || typeof told !== "object") return null;
  const isOurs = told.ours === true;
  const example = isOurs && /^[a-z0-9-]{1,60}$/.test(told.example) ? told.example : null;
  const address = typeof told.at === "string" ? named(`?${told.at}`) : null;
  if (!example && !address) return null;
  const isPair = (text) => Array.isArray(text) && text.length === 2;
  const text = (words, most) => (example && isPair(words) ? words.map((one) => line(one, most)) : line(typeof words === "string" ? words : "", most));
  const isKnown = (kind) => typeof kind === "string" && has(table, kind) && (has(NAMES, kind) || isPair(table[kind].name));
  const since = Date.parse(told.since);
  return {
    isOurs, example, at: address,
    name: text(told.name, 80) || address.split("/")[1],
    about: text(told.about, 240),
    board: isKnown(told.board) ? told.board : null,
    parts: Array.isArray(told.parts) ? [...new Set(told.parts.filter(isKnown))] : [],
    list: typeof told.list === "string" ? told.list.slice(0, 2000) : "",
    stars: Number.isSafeInteger(told.stars) && told.stars > 0 ? told.stars : 0,
    since: Number.isNaN(since) ? 0 : since,
  };
};

// A picture is asked for when its card is about to be seen, and once.
const pictures = new Map();
const watch = new IntersectionObserver((seen) => {
  for (const { target, isIntersecting } of seen) {
    if (!isIntersecting) continue;
    watch.unobserve(target);
    const its = target.dataset.at;
    if (!pictures.has(its)) pictures.set(its, picture(its, false));
    pictures.get(its).then((from) => { if (from) target.append(element("img", { src: from, alt: "" })); });
  }
}, { rootMargin: "300px" });

const out = (link, address) => Object.assign(link, { href: address, target: "_blank", rel: "noopener noreferrer" });

/// An issue on our repository, with the address of the project and nothing that
/// its author wrote.
const report = (address) => {
  const body = say(
    `The project: ${repository(address)}\n\nWhat is wrong with it:\n\n\n(Anyone can read this. For something that breaks the rules of GitHub, use "Report repository" in the page above too.)`,
    `O projeto: ${repository(address)}\n\nO que há de errado com ele:\n\n\n(Qualquer pessoa pode ler isto. Se algo quebra as regras do GitHub, use também "Report repository" na página acima.)`);
  return `${REPORT}?${new URLSearchParams({ title: `Gallery: ${address}`, body })}`;
};

const card = (its) => {
  const page = its.example ? `../?example=${its.example}` : `../p/?${its.at}`;
  const name = of(its.name);
  const picture = element("a", { className: "picture", href: page, tabIndex: -1 });
  picture.setAttribute("aria-hidden", "true");
  if (its.example) {
    picture.append(element("img", { src: `examples/${its.example}.webp`, alt: "", loading: "lazy" }));
  } else {
    picture.dataset.at = its.at;
    watch.observe(picture);
  }
  if (its.isOurs) picture.append(element("span", { className: "ours", textContent: say("By Protobench", "Do Protobench") }));

  const what = element("div", { className: "what" },
    element("h2", {}, element("a", { href: page, textContent: name, dir: "auto" })));
  const whose = its.example ? element("span", { textContent: say("An example of ours", "Um exemplo nosso") })
    : out(element("a", { textContent: `@${its.at.split("/")[0]}` }), `https://github.com/${its.at.split("/")[0]}`);
  const line = element("p", { className: "whose" }, whose);
  if (its.isOurs && !its.example) whose.textContent += say(", that is us", ", somos nós");
  if (its.stars) {
    const stars = element("span", { className: "stars", textContent: `★ ${its.stars.toLocaleString(portuguese ? "pt-BR" : "en")}` });
    stars.title = say("Stars on GitHub", "Estrelas no GitHub");
    line.append(stars);
  }
  what.append(line);
  if (of(its.about)) what.append(element("p", { className: "about", textContent: of(its.about), dir: "auto" }));
  if (its.board) what.append(element("p", { className: "board", textContent: called(its.board) }));
  if (its.parts.length) {
    // The one that was asked for is always among those that show.
    const first = [...its.parts].sort((one, other) => (other === wanted.part) - (one === wanted.part));
    const chips = first.slice(0, PARTS).map((kind) => {
      const chip = element("button", { type: "button", textContent: called(kind), onclick: () => choose({ part: kind === wanted.part ? "" : kind }) });
      chip.setAttribute("aria-pressed", String(kind === wanted.part));
      return chip;
    });
    const more = first.slice(PARTS);
    if (more.length) chips.push(element("span", { textContent: `+${more.length}`, title: more.map(called).join(", ") }));
    what.append(element("ul", { className: "parts" }, ...chips.map((chip) => element("li", {}, chip))));
  }

  const open = element("a", { className: "button main", href: page, textContent: say("Open", "Abrir") });
  open.setAttribute("aria-label", say(`Open ${name}`, `Abrir ${name}`));
  const ways = element("div", { className: "ways" }, open);
  if (its.at) {
    const mine = element("a", { className: "button", href: `../?open=${its.at}&remix`, textContent: say("Make it mine", "Fazer a minha") });
    mine.title = say("A copy in your GitHub, to change", "Uma cópia no seu GitHub, pra mudar");
    ways.append(mine);
  } else {
    // An example is of whoever builds on it, with nothing to copy.
    open.title = say("Change it, and it becomes yours", "Mude algo, e ele vira seu");
  }
  // The place of what buys all it takes at once, and the list for it.
  const kit = element("div", { className: "kit", hidden: true });
  kit.dataset.list = its.list;
  what.append(ways, kit);
  if (!its.isOurs) {
    const link = out(element("a", { className: "report", textContent: say("Report", "Denunciar") }), report(its.at));
    link.setAttribute("aria-label", say(`Report ${its.at}`, `Denunciar ${its.at}`));
    what.append(link);
  }
  const made = element("li", { className: "card" }, picture, what);
  made.dataset.project = its.at ?? its.example;
  return made;
};

const choose = (changes) => {
  Object.assign(wanted, changes);
  shown = PAGE;
  const query = new URLSearchParams();
  if (wanted.part) query.set("part", wanted.part);
  if (wanted.board) query.set("board", wanted.board);
  if (wanted.by === "stars") query.set("by", "stars");
  history.replaceState(null, "", query.size ? `?${query}` : location.pathname);
  show();
};

/// What is chosen among, with how many projects have each.
const options = (select, whole, kinds, value, pick) => {
  const many = new Map();
  for (const kind of kinds) many.set(kind, (many.get(kind) ?? 0) + 1);
  const names = [...many].map(([kind, count]) => [kind, `${called(kind)} (${count})`])
    .sort(([, one], [, other]) => one.localeCompare(other, portuguese ? "pt-BR" : "en"));
  select.replaceChildren(...[["", whole], ...names].map(([kind, name]) => element("option", { value: kind, textContent: name })));
  select.value = value;
  select.onchange = () => pick(select.value);
};

const segments = (group, pressed, pick) => {
  for (const button of group.children) {
    button.setAttribute("aria-pressed", String(button.dataset.value === pressed));
    button.onclick = () => pick(button.dataset.value);
  }
};

const show = () => {
  document.documentElement.lang = portuguese ? "pt-BR" : "en";
  document.title = say("Gallery · Protobench", "Galeria · Protobench");
  at("languages").setAttribute("aria-label", say("Language", "Idioma"));
  segments(at("languages"), portuguese ? "pt" : "en", (picked) => {
    portuguese = picked === "pt";
    keep("protobench.language", picked);
    show();
  });
  at("title").textContent = say("Made with Protobench", "Feito com o Protobench");
  at("lead").textContent = say(
    "Open a project and see it run right in the page, with what it takes and how it is wired. Then make a copy of your own.",
    "Abra um projeto e veja funcionar aqui na página, com o que ele leva e como se monta. Depois faça uma cópia sua.");
  at("foot").replaceChildren(
    element("p", { textContent: say(
      "To have yours here: open it in Protobench, press the GitHub button and turn on “Show it in the public gallery”. It takes about two hours to show, and to leave when you turn it off.",
      "Pra ter o seu aqui: abra no Protobench, aperte o botão do GitHub e ligue “Mostrar na galeria pública”. Leva cerca de duas horas pra aparecer, e pra sair quando você desliga.") }),
    element("p", { textContent: say(
      "Each project belongs to whoever made it, and is kept in a repository of theirs on GitHub. We do not check them one by one: if something is wrong, press Report.",
      "Cada projeto é de quem fez, e fica guardado num repositório da pessoa no GitHub. A gente não confere um por um: se algo está errado, aperte Denunciar.") }));

  const isThere = all !== null && all.length > 0;
  at("tools").hidden = !isThere;
  if (isThere) {
    at("part-name").textContent = say("Part", "Componente");
    at("board-name").textContent = say("Board", "Placa");
    options(at("part"), say("Any", "Qualquer um"), all.flatMap(({ parts }) => parts), wanted.part, (part) => choose({ part }));
    options(at("board"), say("Any", "Qualquer uma"), all.map(({ board }) => board).filter(Boolean), wanted.board, (board) => choose({ board }));
    at("order").setAttribute("aria-label", say("Order", "Ordem"));
    at("order").children[0].textContent = say("Newest", "Mais novos");
    at("order").children[1].textContent = say("Most stars", "Mais estrelas");
    segments(at("order"), wanted.by, (by) => choose({ by }));
  }
  const found = (all ?? []).filter(({ parts, board }) =>
    (!wanted.part || parts.includes(wanted.part)) && (!wanted.board || board === wanted.board));
  // The list comes with the newest first, and ours after the others.
  const ordered = [...found].sort((one, other) => (wanted.by === "stars" && other.stars - one.stars) || other.since - one.since);
  at("count").textContent = ordered.length === 1 ? say("1 project", "1 projeto") : `${ordered.length} ${say("projects", "projetos")}`;
  watch.disconnect();
  at("cards").replaceChildren(...ordered.slice(0, shown).map(card));
  at("rest").hidden = ordered.length <= shown;
  at("more").textContent = say("Show more", "Mostrar mais");
  at("more").onclick = () => {
    const last = shown;
    shown += PAGE;
    show();
    at("cards").children[last]?.querySelector("h2 a").focus();
  };

  const [words, button] = at("nothing").children;
  at("nothing").hidden = all !== null && ordered.length > 0;
  if (isThere) {
    words.textContent = say("Nothing here has both.", "Nada aqui tem os dois.");
    button.textContent = say("Show everything", "Mostrar tudo");
    button.onclick = () => choose({ part: "", board: "" });
  } else {
    words.textContent = all === null && !isLate ? say("Opening the gallery…", "Abrindo a galeria…")
      : say("The gallery did not come. Look at your connection and try again.", "A galeria não veio. Confira a sua conexão e tente de novo.");
    button.textContent = say("Try again", "Tentar de novo");
    button.onclick = () => location.reload();
  }
  button.hidden = all === null && !isLate;
};

let isLate = false;
show();
const [told, parts] = await Promise.all([load("gallery.json"), load("../shop/parts.json")]);
table = parts ?? {};
if (Array.isArray(told?.projects) && parts) {
  all = told.projects.map(project).filter(Boolean);
  // An address may ask for what nothing has, or for anything at all.
  if (!all.some(({ parts: its }) => its.includes(wanted.part))) wanted.part = "";
  if (!all.some(({ board }) => board === wanted.board)) wanted.board = "";
} else {
  isLate = true;
}
show();
document.documentElement.dataset.ready = "yes";
