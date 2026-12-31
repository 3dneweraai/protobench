// What somebody wrote in the README of a project, as elements made here. The
// README is Markdown, and anyone's: it is read for a few plain things, a
// heading, a paragraph, a list, a table, a piece of code, and a link that goes
// to a site. Everything else in it stays the text it is, its HTML is left out
// and no picture is asked for. What Protobench wrote in it by itself is left
// out too, for the page tells that in its own way.

const MOST = 20_000;
const BLOCKS = 60;
/// The most letters of a paragraph, or of an item of a list, that show.
const LONG = 3_000;

const element = (tag, ...inside) => {
  const made = document.createElement(tag);
  made.append(...inside);
  return made;
};

/// An address that a link may go to.
const site = (address) => {
  if (!URL.canParse(address)) return null;
  const url = new URL(address);
  return url.protocol === "https:" || url.protocol === "http:" ? url.href : null;
};

const plain = (text) => text.replace(/\\([\\`*_[\]<>&~:.()#|!+-])/g, "$1");

const INLINE = new RegExp([
  /`([^`\n]{1,500})`/, /!\[[^\]\n]{0,300}\]\([^)\n]{0,1000}\)/, /\[([^\]\n]{1,300})\]\(((?:[^()\s]|\([^()\s]{0,300}\)){1,1000})[^)\n]{0,300}\)/,
  /<?(https?:\/\/[^\s<>()]{1,1000})>?/, /\*\*([^*\n]{1,1000})\*\*/, /\*([^*\s][^*\n]{0,1000})\*/,
].map((one) => one.source).join("|"), "g");

const inline = (whole) => {
  const text = whole.length > LONG ? `${whole.slice(0, LONG)}…` : whole;
  const made = [];
  let last = 0;
  for (const found of text.matchAll(INLINE)) {
    if (text[found.index - 1] === "\\") continue;
    made.push(plain(text.slice(last, found.index)));
    last = found.index + found[0].length;
    const [, code, label, address, bare, bold, slanted] = found;
    const to = address ?? bare;
    if (code) made.push(element("code", code));
    else if (bold) made.push(element("strong", plain(bold)));
    else if (slanted) made.push(element("em", plain(slanted)));
    else if (to) {
      const words = plain(label ?? bare);
      const url = site(to);
      if (!url) { made.push(words); continue; }
      const link = element("a", words);
      Object.assign(link, { href: url, target: "_blank", rel: "nofollow ugc noopener noreferrer", title: url });
      made.push(link);
    }
  }
  made.push(plain(text.slice(last)));
  return made.filter((one) => one !== "");
};

/// The README in pieces: what each is, and its text.
const pieces = (text) => {
  const made = [];
  let paragraph = [];
  const end = () => {
    if (paragraph.length) made.push({ is: "p", text: paragraph.join(" ") });
    paragraph = [];
  };
  const lines = text.split(/\r\n?|\n/);
  for (let n = 0; n < lines.length; n++) {
    const line = lines[n];
    const fence = line.match(/^\s{0,3}(```|~~~)/)?.[1];
    const heading = line.match(/^(#{1,6})\s+(.*?)\s*#*$/);
    const item = line.match(/^\s{0,8}(?:[-*+]|\d{1,3}[.)])\s+(.*)$/);
    if (fence) {
      end();
      const code = [];
      while (++n < lines.length && !lines[n].trimStart().startsWith(fence)) code.push(lines[n]);
      made.push({ is: "pre", text: code.join("\n") });
    } else if (/^\s*<(?!https?:)[a-z!/?]/i.test(line)) {
      // HTML goes on until a line with nothing in it.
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

const drawn = (piece) => {
  if (piece.is === "h") return element("h3", ...inline(piece.text));
  if (piece.is === "pre") return element("pre", piece.text);
  if (piece.is === "ul") return element("ul", ...piece.items.map((item) => element("li", ...inline(item))));
  if (piece.is === "table") {
    const [head, , ...rows] = piece.rows;
    const row = (tag) => (text) => element("tr", ...cells(text).map((cell) => element(tag, ...inline(cell))));
    return element("div", element("table", element("thead", row("th")(head)), element("tbody", ...rows.map(row("td")))));
  }
  const inside = inline(piece.text);
  // A paragraph of pictures alone is nothing here.
  return inside.some((one) => typeof one !== "string" || one.trim()) ? element("p", ...inside) : null;
};

/// What the owner of a project wrote in its README, and whether there is more
/// of it than is shown.
export const prose = (readme) => {
  const all = pieces(readme.slice(0, MOST)).map((piece) => piece.is === "ul"
    ? { ...piece, items: piece.items.filter((item) => !ITEMS.test(item)) } : piece).filter(isTheirs);
  const shown = all.slice(0, BLOCKS).map(drawn).filter(Boolean);
  // A heading with nothing under it is of something that was left out.
  while (shown.at(-1)?.tagName === "H3") shown.pop();
  return { shown, more: readme.length > MOST || all.length > BLOCKS };
};
