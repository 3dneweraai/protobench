// The program of a project, with its words in color. It is told apart word by
// word and written as text, so nothing in it is ever a tag.

const TYPES = new Set(("void bool boolean byte char short int long unsigned signed float double size_t word String "
  + "int8_t uint8_t int16_t uint16_t int32_t uint32_t int64_t uint64_t const static volatile struct enum union class "
  + "extern inline typedef register constexpr auto template typename namespace public private protected virtual").split(" "));
const WORDS = new Set(("if else for while do switch case default break continue return goto sizeof new delete this using "
  + "true false HIGH LOW INPUT OUTPUT INPUT_PULLUP LED_BUILTIN NULL nullptr operator").split(" "));

// What cannot be seen, and would show a line in another order than it runs:
// it is written by its number.
const UNSEEN = /[\u061c\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g;

// In this order: a comment, a string, a line of the preprocessor, a number, a
// word and whether it is called. Each reads forward only, whatever it is given.
const PIECES = new RegExp([
  /(\/\/[^\n]*|\/\*[^]*?(?:\*\/|$))/, /("(?:[^"\\\n]|\\.)*"?|'(?:[^'\\\n]|\\.)*'?)/,
  /(#[ \t]*[a-z_]+)/, /(\b\d[\w.]*)/, /([A-Za-z_]\w*)(?=([ \t]*\()?)/,
].map((one) => one.source).join("|"), "g");

const kindOf = ([, comment, string, order, number, word, called]) => {
  if (comment) return "comment";
  if (string) return "string";
  if (order) return "order";
  if (number) return "number";
  if (TYPES.has(word)) return "type";
  if (WORDS.has(word)) return "word";
  return called ? "call" : "";
};

/// The first `most` lines of a program, each in an element of its own, and
/// whether there were more.
export const colored = (source, most) => {
  const seen = source.replace(/\r\n?/g, "\n").replace(UNSEEN, (letter) =>
    `⟨U+${letter.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")}⟩`);
  const all = seen.replace(/\n+$/, "").split("\n");
  const text = all.slice(0, most).join("\n");
  const made = document.createDocumentFragment();
  let line = null;
  const begin = () => {
    line = document.createElement("span");
    line.className = "line";
    made.append(line);
  };
  const put = (piece, kind) => {
    for (const [n, part] of piece.split("\n").entries()) {
      if (n > 0) { line.append("\n"); begin(); }
      if (!part) continue;
      if (!kind) { line.append(part); continue; }
      const word = document.createElement("span");
      word.className = kind;
      word.textContent = part;
      line.append(word);
    }
  };
  begin();
  let last = 0;
  for (const found of text.matchAll(PIECES)) {
    put(text.slice(last, found.index), "");
    put(found[0], kindOf(found));
    last = found.index + found[0].length;
  }
  put(text.slice(last), "");
  return { made, more: all.length > most };
};

/// What the comment at the top of a program says it does: its first
/// paragraph, or nothing when it has none or only says whose it is.
export const opening = (source) => {
  const top = source.slice(0, 8_000).trimStart();
  const block = top.match(/^\/\*+([^]*?)\*\//)?.[1];
  const lines = block === undefined ? (top.match(/^(?:\/\/[^\n]*(?:\n|$))+/)?.[0] ?? "").split("\n") : block.split("\n");
  const said = [];
  for (const line of lines) {
    const words = line.replace(/^\s*(?:\/\/+|\*+)?\s?/, "").trimEnd();
    if (words) said.push(words.trim());
    else if (said.length) break;
  }
  const text = said.join(" ");
  return text.length < 12 || /copyright|spdx|licen[sc]e|\(c\)/i.test(text) ? "" : text.slice(0, 600);
};
