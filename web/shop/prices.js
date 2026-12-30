// What a list costs, more or less: the table of prices as it is read, and the
// sums. Nothing of the page is in here, for scripts/check-prices.mjs reads a
// table with this very code before it is put on the site. The program does the
// same sums, and scripts/price-cases.json holds both to the same answers. See
// docs/shopping-list.md.

export const MONEY = { br: "R$", world: "US$" };

const has = (of, key) => of !== null && typeof of === "object" && Object.hasOwn(of, key);
const isTable = (of) => of !== null && typeof of === "object" && !Array.isArray(of);

// Months since the year zero, and the day: enough to tell which date is later.
const day = (text) => {
  const [, year, month, date] = (typeof text === "string" && text.match(/^(\d{4})-(\d{2})-(\d{2})$/)) || [];
  const days = new Date(Date.UTC(Number(year), Number(month), 0)).getUTCDate();
  const isReal = Number(year) > 0 && Number(month) >= 1 && Number(month) <= 12 && Number(date) >= 1 && Number(date) <= days;
  return isReal ? { months: Number(year) * 12 + Number(month) - 1, date: Number(date) } : null;
};
const isBefore = (one, other) => one.months < other.months || (one.months === other.months && one.date < other.date);

/// Whether a price looked at then is still told today. One of a month that is
/// still to come has a mistake in its date.
export const isFresh = (seen, months, today) => {
  const [then, now] = [day(seen), day(today)];
  return Boolean(then && now) && !isBefore(then, { ...now, months: now.months - months }) && then.months <= now.months + 1;
};

/// Today, where the person is.
export const today = (now = new Date()) =>
  [String(now.getFullYear()).padStart(4, "0"), ...[now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, "0"))].join("-");

const isCount = (n, most) => Number.isInteger(n) && n >= 1 && n <= most;

// The low and the high of a price, in cents, so that sums are exact.
const span = (told) => {
  if (!Array.isArray(told) || told.length !== 2 || !told.every((n) => typeof n === "number" && n >= 0 && n <= 100000)) return null;
  const [low, high] = told.map((n) => Math.round(n * 100));
  return low <= high && high > 0 ? [low, high] : null;
};

/// The table with only what is right in it, or `null` when none of it can be
/// used. What is wrong is left out, and told to `wrong` by where it is.
export const read = (table, wrong = () => {}) => {
  if (!isTable(table)) return wrong("the table", "is not an object, between { and }"), null;
  const { months, seen } = table;
  if (!isCount(months, 60)) return wrong("months", "has to be a whole number from 1 to 60"), null;
  if (seen !== undefined && !day(seen)) wrong("seen", "is not a date as 2026-12-30");
  const dated = (at, told) => {
    const own = has(told, "seen") ? told.seen : seen;
    if (day(own)) return own;
    if (has(told, "seen")) wrong(at, "has a seen that is not a date as 2026-12-30");
    else if (seen === undefined) wrong(at, "does not say when it was seen, and neither does the table");
    return null;
  };
  // One that was not filled yet is `null`, and is no mistake.
  const priced = (at, told) => {
    const spans = {};
    for (const region of Object.keys(MONEY)) {
      if (!has(told, region) || told[region] === null) continue;
      spans[region] = span(told[region]);
      if (!spans[region]) {
        delete spans[region];
        wrong(`${at}, ${region}`, "has to be the lowest and the highest price, as [8, 15.5]");
      }
    }
    return spans;
  };
  const inside = (name) => {
    if (!has(table, name)) return [];
    if (isTable(table[name])) return Object.entries(table[name]);
    return wrong(name, "is not an object, between { and }"), [];
  };

  const prices = new Map();
  for (const [id, told] of inside("prices")) {
    if (!isTable(told)) { wrong(id, "is not an object, between { and }"); continue; }
    const pack = has(told, "pack") ? told.pack : 1;
    if (!isCount(pack, 10000)) { wrong(id, "has a pack that is not a whole number of things"); continue; }
    const when = dated(id, told);
    if (when) prices.set(id, { pack, seen: when, ...priced(id, told) });
  }
  const kits = [];
  for (const [id, told] of inside("kits")) {
    const at = `kit ${id}`;
    if (!/^[a-z0-9-]{1,40}$/.test(id)) { wrong(at, "has to be called in small letters, digits and hyphens"); continue; }
    if (!isTable(told)) { wrong(at, "is not an object, between { and }"); continue; }
    const { name } = told;
    if (!Array.isArray(name) || name.length !== 2 || !name.every((one) => typeof one === "string" && one.trim())) {
      wrong(at, 'needs a name in English and in Portuguese, as ["Starter kit", "Kit iniciante"]');
      continue;
    }
    const holds = new Map();
    for (const [good, count] of Object.entries(isTable(told.has) ? told.has : {})) {
      if (isCount(count, 100000)) holds.set(good, count);
      else wrong(at, `does not say how many of ${good} it has`);
    }
    if (holds.size === 0) { wrong(at, "does not say what it has"); continue; }
    const when = dated(at, told);
    if (when) kits.push({ id, name: name.map((one) => one.trim().slice(0, 60)), has: holds, seen: when, ...priced(at, told) });
  }
  kits.sort((one, other) => (one.id < other.id ? -1 : 1));
  return { months, prices, kits };
};

const plus = ([low, high], [more, most]) => [low + more, high + most];

/// What so many of one thing cost: `{ packs, pack, price, seen }`, or `null`
/// when no price is known, or it is too old. The price of a value goes before
/// the one of its kind. Whole packs are bought, for no shop opens one.
export const cost = (book, { id, kind, count }, region, date) => {
  for (const key of [id, kind]) {
    const found = book?.prices.get(key);
    if (!found?.[region] || !isFresh(found.seen, book.months, date)) continue;
    const packs = Math.ceil(count / found.pack);
    return { packs, pack: found.pack, price: found[region].map((cents) => cents * packs), seen: found.seen };
  }
  return null;
};

/// What the whole of a list costs: the sum of what has a price, how many lines
/// that is, which have none, and when the prices were looked at. `null` when
/// none has. `kit` is the cheaper way, when a kit has more than half of the
/// lines, in all that each asks for, and with the rest bought by itself it
/// comes out at least a tenth cheaper: prices this loose say nothing of less.
export const estimate = (book, list, region, date) => {
  const costs = list.map((item) => cost(book, item, region, date));
  const known = costs.filter(Boolean);
  if (known.length === 0) return null;
  const total = known.map((one) => one.price).reduce(plus);
  let dates = known.map((one) => one.seen);
  let kit = null;
  for (const one of book.kits) {
    if (!one[region] || !isFresh(one.seen, book.months, date)) continue;
    const isIn = (item) => (one.has.get(item.id) ?? 0) >= item.count;
    const inside = list.filter(isIn).length;
    if (inside < 2 || inside * 2 <= list.length) continue;
    const rest = costs.filter((found, n) => found && !isIn(list[n]));
    const whole = rest.map((found) => found.price).reduce(plus, one[region]);
    const middle = ([low, high]) => low + high;
    if (middle(whole) * 10 > middle(total) * 9 || (kit && middle(whole) >= middle(kit.total))) continue;
    kit = { id: one.id, name: one.name, inside, price: one[region], total: whole, seen: one.seen };
  }
  if (kit) dates = [...dates, kit.seen];
  dates.sort();
  return { total, known: known.length, unknown: list.filter((_, n) => !costs[n]).map(({ id }) => id),
    seen: [dates[0], dates.at(-1)], kit };
};

/// A price as it is said, in English and in Portuguese, in whole money and
/// never narrower than it is.
export const range = ([low, high], region) => {
  const [least, most] = [Math.floor(low / 100), Math.ceil(high / 100)];
  const money = (n, dot) => `${MONEY[region]}\u00a0${String(n).replace(/\B(?=(\d{3})+$)/g, dot)}`;
  if (least === 0) return [`up to ${money(most, ",")}`, `até ${money(most, ".")}`];
  if (least === most) return [`about ${money(most, ",")}`, `cerca de ${money(most, ".")}`];
  return [`about ${money(least, ",")} to ${money(most, ",")}`, `cerca de ${money(least, ".")} a ${money(most, ".")}`];
};

const MONTHS = [
  ["January", "janeiro"], ["February", "fevereiro"], ["March", "março"], ["April", "abril"], ["May", "maio"], ["June", "junho"],
  ["July", "julho"], ["August", "agosto"], ["September", "setembro"], ["October", "outubro"], ["November", "novembro"], ["December", "dezembro"],
];

/// When the prices were looked at, from the oldest to the newest.
export const looked = ([first, last]) => {
  const [then, now] = [day(first).months, day(last).months];
  const name = (months, language) => MONTHS[months % 12][language];
  const year = (months) => Math.floor(months / 12);
  const full = (months) => [`${name(months, 0)} ${year(months)}`, `${name(months, 1)} de ${year(months)}`];
  const [english, portuguese] = full(now);
  if (then === now) return [`Prices looked at in ${english}`, `Preços vistos em ${portuguese}`];
  const [older, antigo] = year(then) === year(now) ? [name(then, 0), name(then, 1)] : full(then);
  return [`Prices looked at between ${older} and ${english}`, `Preços vistos entre ${antigo} e ${portuguese}`];
};
