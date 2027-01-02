// What came of the programs of the lists, as a number and as a table.

/// The boards each program is tried on.
export const BOARDS = ["uno", "nano", "mega"];
const NAMES = { uno: "Uno", nano: "Nano", mega: "Mega 2560" };

const WORDS = {
  en: { others: (n) => `${n} of those that run do it with another part in the place of one the bench has not, which is told of each.`,
    quiet: (n) => `${n} do nothing that is seen: of those it is only known that they compile, run and raise no problem.`,
    of: (n, m) => `${n} of ${m}`, head: "Program", not: "not for it", here: "yes", gap: "**no**" },
  pt: { others: (n) => `${n} dos que rodam têm outra peça no lugar de uma que a bancada não tem, o que se diz em cada um.`,
    quiet: (n) => `${n} não fazem nada que se veja: deles só se sabe que compilam, rodam e não causam problema.`,
    of: (n, m) => `${n} de ${m}`, head: "Programa", not: "não é para ela", here: "sim", gap: "**não**" },
};

/// How many run on each board, of those that run on a real one of it.
export const count = (rows, language) => BOARDS.flatMap((board) => {
  const on = rows.map((row) => row.on[board]).filter((how) => how && !how.not);
  if (!on.length) return [];
  return `${NAMES[board]}: ${WORDS[language].of(on.filter((how) => how.runs).length, on.length)}`;
}).join(", ");

/// What the guide says: how many of each list, and then the ones there is
/// something to say of.
export const guide = (lists, rows, language) => {
  const of = (list) => rows.filter((row) => row.from.id === list.id);
  const isNamed = ({ on, stands }) => stands || Object.values(on).some((how) => how.gap || how.not);
  const others = rows.filter(({ on, stands }) => stands && Object.values(on).some((how) => how.runs)).length;
  return [`**${count(rows, language)}**`, WORDS[language].others(others), WORDS[language].quiet(rows.filter((row) => row.isQuiet).length), ...lists.flatMap((list) => [
    `## ${list.name[language]}`,
    `[${list.address.replace("https://github.com/", "")}](${list.address}/tree/${list.commit}), ${list.license[language] ?? list.license}. ${count(of(list), language)}.`,
    ...(of(list).some(isNamed) ? [table(of(list).filter(isNamed), language)] : [])])].join("\n\n");
};

/// Each program, and how it goes on each board, with why one does not.
export const table = (rows, language) => {
  const words = WORDS[language];
  const cell = (how) => !how ? "" : how.not ? words.not : how.runs ? words.here : words.gap;
  const why = ({ on }) => [...new Set(Object.values(on).flatMap((how) => [how.gap, how.not]).filter(Boolean)
    .map((text) => text[language] ?? text))].join("; ");
  const line = (cells) => `| ${cells.join(" | ")} |`;
  return [line([words.head, ...BOARDS.map((board) => NAMES[board]), ""]), line(["---", ...BOARDS.map(() => "---"), "---"]),
    ...rows.map((row) => line([`[${row.path.split("/").at(-1)}](${row.from.address}/blob/${row.from.commit}/${row.path})`,
      ...BOARDS.map((board) => cell(row.on[board])), [row.stands?.[language], why(row)].filter(Boolean).join("; ")]))].join("\n");
};
