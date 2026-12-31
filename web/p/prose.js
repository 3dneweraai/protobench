// What somebody wrote in the README of a project, as elements made here. The
// README is Markdown, and anyone's: it is read for a few plain things, a
// heading, a paragraph, a list, a table, a piece of code, what folds, and a
// link that goes to a site or to another file of the repository. Everything
// else in it stays the text it is, its HTML is left out and no picture is asked
// for. What Protobench wrote in it by itself is left out too, for the page tells
// that in its own way.

import { isPlain, repository } from "./github.js";

const MOST = 20_000;
const BLOCKS = 60;
/// The most letters of a paragraph, or of an item of a list, that show.
const LONG = 3_000;

const element = (tag, ...inside) => {
  const made = document.createElement(tag);
  made.append(...inside);
  return made;
};

/// An address that a link may go to. One that names no site is of a file of
/// the repository, `at`, and never of another. A place in the README itself is
/// none: its headings have no names here.
const site = (address, at) => {
  if (!URL.canParse(address)) {
    if (/^[#?]|^\/\/|\\/.test(address)) return null;
    const files = `${repository(at)}/blob/HEAD/`;
    const file = address.replace(/^\/+/, "");
    if (!URL.canParse(file, files) || URL.canParse(file)) return null;
    const { href } = new URL(file, files);
    return href.startsWith(files) ? href : null;
  }
  const url = new URL(address);
  return url.protocol === "https:" || url.protocol === "http:" ? url.href : null;
};

const plain = (text) => text.replace(/\\([\\`*_[\]<>&~:.()#|!+-])/g, "$1");

// A picture that is a link, as a badge is, goes before a link, and an address
// before a tag of HTML.
const INLINE = new RegExp([
  /`([^`\n]{1,500})`/, /\[!\[[^\]\n]{0,300}\]\([^)\n]{0,1000}\)\]\([^)\n]{0,1000}\)/, /!\[[^\]\n]{0,300}\]\([^)\n]{0,1000}\)/,
  /\[([^\]\n]{1,300})\]\(((?:[^()\s]|\([^()\s]{0,300}\)){1,1000})[^)\n]{0,300}\)/,
  /<?(https?:\/\/[^\s<>()]{1,1000})>?/, /<\/?[a-z][^<>\n]{0,1000}>/,
  /\*\*((?:[^*\n]|\*(?!\*)){1,1000})\*\*/, /\*([^*\s][^*\n]{0,1000})\*/,
].map((one) => one.source).join("|"), "gi");

/// The words of a line, with what is in them. `deep` is how many of them this
/// is inside of, and `isLink`, whether one of those is a link.
const inline = (whole, at, deep = 0, isLink = false) => {
  const text = whole.length > LONG ? `${whole.slice(0, LONG)}…` : whole;
  const made = [];
  let last = 0;
  for (const found of text.matchAll(INLINE)) {
    if (text[found.index - 1] === "\\") continue;
    made.push(plain(text.slice(last, found.index)));
    last = found.index + found[0].length;
    const [, code, label, address, bare, bold, slanted] = found;
    const to = address ?? bare;
    const inner = (words, inLink = isLink) => (deep < 3 ? inline(words, at, deep + 1, inLink) : [plain(words)]);
    if (code) made.push(element("code", code));
    else if (bold) made.push(element("strong", ...inner(bold)));
    else if (slanted) made.push(element("em", ...inner(slanted)));
    else if (to) {
      const words = label ? inner(label, true) : [plain(bare)];
      const url = isLink ? null : site(to, at);
      if (!url) { made.push(...words); continue; }
      if (!words.length) continue;
      const link = element("a", ...words);
      Object.assign(link, { href: url, target: "_blank", rel: "nofollow ugc noopener noreferrer", title: url });
      made.push(link);
    }
  }
  made.push(plain(text.slice(last)));
  return made.filter((one) => one !== "");
};

/// The lines without what is a comment of HTML, which shows nowhere. In code it
/// is code.
const uncommented = (lines) => {
  let fence = null;
  let isHidden = false;
  return lines.map((line) => {
    const mark = isHidden ? null : line.match(FENCE)?.[1];
    if (fence) { if (mark === fence) fence = null; return line; }
    if (mark) { fence = mark; return line; }
    let left = "";
    for (let from = 0; ;) {
      if (isHidden) {
        const end = line.indexOf("-->", from);
        if (end < 0) return left;
        isHidden = false;
        from = end + 3;
      }
      const start = line.indexOf("<!--", from);
      if (start < 0 || line.slice(0, start).split("`").length % 2 === 0) return left + line.slice(from);
      left += line.slice(from, start);
      isHidden = true;
      from = start + 4;
    }
  });
};
const FENCE = /^\s{0,3}(```|~~~)/;
/// A tag that only says how words look: what it is in is words.
const LOOKS = /^\s*<\/?(a|b|strong|i|em|code|kbd|mark|span)[\s>]/i;
const FOLDS = /^\s*<details[\s>]/i;

/// The README in pieces: what each is, and its text. What folds has pieces of
/// its own, and nothing in those folds again.
const pieces = (lines, isInside = false) => {
  const made = [];
  let paragraph = [];
  const end = () => {
    if (paragraph.length) made.push({ is: "p", text: paragraph.join(" ") });
    paragraph = [];
  };
  for (let n = 0; n < lines.length; n++) {
    const line = lines[n];
    const fence = line.match(FENCE)?.[1];
    const heading = line.match(/^(#{1,6})\s+(.*?)\s*#*$/);
    const item = line.match(/^\s{0,8}(?:[-*+]|\d{1,3}[.)])\s+(.*)$/);
    if (fence) {
      end();
      const code = [];
      while (++n < lines.length && !lines[n].trimStart().startsWith(fence)) code.push(lines[n]);
      made.push({ is: "pre", text: code.join("\n") });
    } else if (FOLDS.test(line) && !isInside) {
      end();
      const folded = [line];
      while (!/<\/details>/i.test(lines[n]) && n + 1 < lines.length) folded.push(lines[++n]);
      const [, title, rest] = folded.join("\n").match(/<summary[^>]{0,200}>([^]*?)<\/summary>([^]*)/i) ?? [];
      if (title) made.push({ is: "details", text: title.replace(/\s+/g, " ").trim(), inside: pieces(rest.split("\n"), true) });
    } else if (/^\s*<(script|style|pre|textarea)[\s>]/i.test(line)) {
      // What is in these is not words, however many lines it has.
      end();
      const until = new RegExp(`</${line.match(/<([a-z]+)/i)[1]}>`, "i");
      while (!until.test(lines[n]) && n + 1 < lines.length) n++;
    } else if (/^\s*<(?!https?:)[a-z!/?]/i.test(line) && !LOOKS.test(line)) {
      // Any other HTML goes on until a line with nothing in it.
      end();
      while (n + 1 < lines.length && lines[n + 1].trim()) n++;
    } else if (heading) {
      end();
      made.push({ is: "h", text: heading[2] });
    } else if (/^\s{0,3}\|/.test(line)) {
      end();
      const rows = [line];
      while (n + 1 < lines.length && /^\s{0,3}\|/.test(lines[n + 1])) rows.push(lines[++n]);
      made.push({ is: "table", rows, text: line.trim() });
    } else if (item) {
      end();
      if (made.at(-1)?.is !== "ul") made.push({ is: "ul", items: [], text: "" });
      made.at(-1).items.push(item[1]);
    } else if (!line.trim() || /^\s{0,3}([-*_=])(\s*\1){2,}\s*$/.test(line)) {
      end();
      if (line.trim()) continue;
    } else {
      paragraph.push(line.replace(/^\s*>?\s*/, "").trimEnd());
    }
  }
  end();
  return made;
};

// What `readme` and `lists` of crates/publish/src/files.rs write.
const HEADS = ["| File | What it is |", "| How many | What | For |", "| Part | Leg | Goes in | Joined to |",
  "| Wire from | To | Color |"];
const HEADINGS = ["What to buy", "How to wire it"];
const ITEMS = /^\*\*(To see it run|To open it|License|Made by):\*\*/;
const OPENINGS = /^(A circuit made with \[Protobench\]\(|\[Where to buy\]\()/;

const isTheirs = (piece, n) => {
  if (piece.is === "h") return n > 0 && !HEADINGS.includes(piece.text);
  if (piece.is === "table") return !HEADS.includes(piece.text);
  if (piece.is === "ul") return piece.items.length > 0;
  return piece.is === "pre" || !OPENINGS.test(piece.text);
};

const cells = (row) => row.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).slice(0, 12).map((cell) => cell.trim());

const hasWords = (made) => made.textContent.trim() !== "";

/// What is of pictures alone is nothing here.
const drawn = (at) => (piece) => {
  if (piece.is === "h") return element("h3", ...inline(piece.text, at));
  if (piece.is === "pre") return element("pre", piece.text);
  if (piece.is === "details") {
    const inside = piece.inside.map(drawn(at)).filter(Boolean);
    return inside.length ? element("details", element("summary", ...inline(piece.text, at)), ...inside) : null;
  }
  if (piece.is === "table") {
    const [head, , ...rows] = piece.rows;
    const row = (tag) => (text) => element("tr", ...cells(text).map((cell) => element(tag, ...inline(cell, at))));
    const [top, body] = [element("thead", row("th")(head)), element("tbody", ...rows.map(row("td")))];
    return hasWords(body) ? element("div", element("table", ...(hasWords(top) ? [top] : []), body)) : null;
  }
  const made = piece.is === "ul" ? element("ul", ...piece.items.map((item) => element("li", ...inline(item, at))).filter(hasWords))
    : element("p", ...inline(piece.text, at));
  return hasWords(made) ? made : null;
};

/// The same README in the two languages of the page, when the line that
/// switches between them is the author's own: `**English** ·
/// [Português](README.pt-BR.md)`. With what is in no other language, the page
/// itself is what switches, and the line is left out.
const README = /^(?:\.\/)?(README(?:[._-](en|pt)(?:[_-][a-z]{2})?)?\.md)$/i;
const switches = (piece) => {
  if (piece?.is !== "p" || piece.text.length > 200) return null;
  const links = [...piece.text.matchAll(/\[([^\]]{1,40})\]\(([^()\s]{1,100})\)/g)];
  const files = links.map(([, label, address]) => {
    const [, name, language] = address.match(README) ?? [];
    const its = language?.toLowerCase() ?? (/^\W*english\W*$/i.test(label) ? "en" : /^\W*portugu[eê]s\b/i.test(label) ? "pt" : null);
    return its && isPlain(name) ? [its, name] : null;
  });
  return files.length > 0 && files.every(Boolean) ? Object.fromEntries(files) : null;
};

/// A picture of the repository, and not the one Protobench drew, which the page
/// has, nor a badge.
const PICTURE = /(?:!\[[^\]\n]{0,300}\]\(|<img\s[^<>]{0,1000}?src=")(?!https?:|(?:\.\/)?preview\.png)/i;

/// What the owner of a project, `at`, wrote in its README; whether there is
/// more of it than is shown; and the files that say it in other languages.
export const prose = (readme, at) => {
  const lines = uncommented(readme.slice(0, MOST).split(/\r\n?|\n/));
  let all = pieces(lines).map((piece) => piece.is === "ul"
    ? { ...piece, items: piece.items.filter((item) => !ITEMS.test(item)) } : piece).filter(isTheirs);
  const others = switches(all[0]) ?? {};
  if (Object.keys(others).length) all = all.slice(1);
  const shown = all.slice(0, BLOCKS).map(drawn(at)).filter(Boolean);
  // A heading with nothing under it is of something that was left out.
  while (shown.at(-1)?.tagName === "H3") shown.pop();
  const more = readme.length > MOST || all.length > BLOCKS;
  return { shown, more, others, hasPictures: PICTURE.test(lines.join("\n")) };
};
