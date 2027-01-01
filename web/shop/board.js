// The page where the board of a project is ordered. Its size comes in the
// address, after the #, and the factories from the table of the stores, or
// from the few that are here when there is none. Nothing is sent from here:
// the person takes the file to the factory. See docs/shopping-list.md.

import { factories, keep, kept, load, element, notices } from "./stores.js";

const spoken = navigator.languages?.[0] ?? navigator.language ?? "";
let portuguese = (kept("protobench.language") ?? spoken).toLowerCase().startsWith("pt");
const say = (english, inPortuguese) => (portuguese ? inPortuguese : english);
const at = (id) => document.getElementById(id);

let table = null;

// The size as `68.6x53.3`, in millimeters. One that makes no sense is none.
const size = () => {
  const [, ...sides] = location.hash.match(/^#size=(\d{1,3}(?:\.\d{1,2})?)x(\d{1,3}(?:\.\d{1,2})?)$/) ?? [];
  return sides.length === 2 && sides.every((side) => Number(side) >= 10) ? sides : null;
};

const steps = () => [
  say("In Protobench, save the board. Of what you get, the file that ends in \u2011gerbers.zip is the one the factory wants, as it is.",
    "No Protobench, salve a placa. Do que você recebe, o arquivo que termina em \u2011gerbers.zip é o que a fábrica quer, do jeito que está."),
  say("Open a factory below and send that file. The size and the two layers are read from it.",
    "Abra uma fábrica abaixo e envie esse arquivo. O tamanho e as duas camadas são lidos dele."),
  say("Leave the rest as it comes: 1.6 mm thick, 1 oz of copper, any color. You solder the parts, so no assembly and no stencil.",
    "Deixe o resto como vier: 1,6 mm de espessura, cobre de 1 oz, qualquer cor. Quem solda é você: sem montagem e sem estêncil."),
  say("Look at the picture the factory draws. If the outline or a hole is missing there, do not pay.",
    "Confira o desenho que a fábrica mostra. Se faltar o contorno ou algum furo, não pague."),
];

const row = ({ name, region, url, paid }) => {
  const isHere = region === "br";
  const note = isHere
    ? say("Made in Brazil: no import taxes.", "Feita no Brasil: sem imposto de importação.")
    : say("Ships to most countries. Delivery, and in many of them taxes, may cost more than the boards.",
      "Vem de fora: o frete e os impostos de importação podem custar mais que as placas.");
  const button = element("a", {
    className: "store", href: url, target: "_blank", rel: paid ? "sponsored noopener" : "noopener",
    textContent: say("Open", "Abrir"),
  });
  button.setAttribute("aria-label", `${say("Open", "Abrir")} ${name}${paid ? say(" (paid link)", " (link pago)") : ""}`);
  return element("li", {},
    element("div", { className: "what" }, element("h2", { textContent: name }), element("p", { className: "note", textContent: note })),
    element("div", { className: "buy" }, button));
};

const show = () => {
  document.documentElement.lang = portuguese ? "pt-BR" : "en";
  document.title = `${say("Order the board", "Pedir a placa")} · Protobench`;
  at("title").textContent = say("Order the board", "Pedir a placa");
  at("languages").setAttribute("aria-label", say("Language", "Idioma"));
  for (const button of at("languages").children) {
    button.setAttribute("aria-pressed", String((button.dataset.language === "pt") === portuguese));
    button.onclick = () => {
      portuguese = button.dataset.language === "pt";
      keep("protobench.language", button.dataset.language);
      show();
    };
  }
  const sides = size();
  const told = sides?.map((side) => (portuguese ? side.replace(".", ",") : side)).join(" × ");
  at("sum").textContent = told ? say(`${told} mm, two layers`, `${told} mm, duas camadas`) : say("Two layers", "Duas camadas");
  at("steps").replaceChildren(...steps().map((text) => element("li", { textContent: text })));
  // Whoever reads Portuguese has the ones of Brazil first.
  const all = factories(table, sides ?? ["100", "100"]);
  const here = all.filter(({ region }) => region === "br");
  const far = all.filter(({ region }) => region !== "br");
  at("list").replaceChildren(...(portuguese ? [...here, ...far] : [...far, ...here]).map(row));
  const { over } = notices(at("list"), portuguese ? 1 : 0);
  at("paid").hidden = over === null;
  at("paid").textContent = over ?? "";
  at("foot").replaceChildren(element("p", { textContent: say(
    "Price, time and delivery are of each factory, and they ask for an account of their own. Protobench sends them nothing.",
    "Preço, prazo e entrega são de cada fábrica, e elas pedem um cadastro próprio. O Protobench não envia nada a elas.") }));
};

show();
table = await load(document.querySelector('meta[name="protobench-links"]').content);
show();
document.documentElement.dataset.ready = "yes";
addEventListener("hashchange", show);
