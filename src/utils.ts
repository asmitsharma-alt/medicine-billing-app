// Ceiling for any single money field, in paise (₹100 crore). Absurd for a pharmacy line
// item, but it keeps totals far below Number.MAX_SAFE_INTEGER even when thousands of
// capped lines are summed, so money arithmetic never silently loses precision.
export const MAX_MONEY_PAISE = 100_000_000_000;
export const MAX_QUANTITY = 10_000_000;

const clamp = (value: number, max: number) => (value < 0 ? 0 : value > max ? max : value);

// `Number("") === 0` and `Number("abc") === NaN`, and NaN propagates through every
// downstream total and reaches the backend as null, so bad input has to collapse to 0
// here. Rupees are rounded rather than truncated because `19.99 * 100` is
// 1998.9999999999998 in binary floating point, which SQLite would store as a
// non-integer paise value.
export const rupeesToPaise = (input: string | number): number => {
  const rupees = typeof input === "number" ? input : Number(String(input).trim());
  if (!Number.isFinite(rupees)) return 0;
  return clamp(Math.round(rupees * 100), MAX_MONEY_PAISE);
};

export const toQuantity = (input: string | number): number => {
  const quantity = typeof input === "number" ? input : Number(String(input).trim());
  if (!Number.isFinite(quantity)) return 0;
  return clamp(Math.trunc(quantity), MAX_QUANTITY);
};

export const toRate = (input: string | number): number => {
  const rate = typeof input === "number" ? input : Number(String(input).trim());
  if (!Number.isFinite(rate)) return 0;
  return clamp(rate, 100);
};

export const money = (paise: number) =>
  new Intl.NumberFormat("en-IN", { style: "currency", currency: "INR", minimumFractionDigits: 2 }).format(
    Number.isFinite(paise) ? paise / 100 : 0,
  );

// `toISOString()` returns the *UTC* calendar date, so for the first hours after local
// midnight it names the previous day east of Greenwich. These values are typed into date
// inputs and compared against date(created_at,'localtime') in the backend, so build them
// from local components instead.
export const isoDate = (date: Date = new Date()) =>
  `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;

// SQLite hands back "YYYY-MM-DD HH:MM:SS" (space-separated, no zone) and expiry dates
// are stored unvalidated, so a malformed value can reach here. Intl.format() throws
// RangeError on an invalid Date, and an uncaught throw during render unmounts the whole
// app, so every entry point must tolerate garbage rather than crash.
// The two shapes need different zone handling:
//   "YYYY-MM-DD"          expiry/invoice dates - a calendar date with no zone, so read
//                         it as local midnight. Bare ISO dates parse as *UTC* midnight,
//                         which renders as the previous day west of Greenwich and
//                         mis-tones a batch expiring today.
//   "YYYY-MM-DD HH:MM:SS" written by SQLite datetime('now'), which is UTC, so mark it
//                         UTC explicitly and let the formatter shift it to local time.
const parseDate = (value: string | null | undefined) => {
  if (!value) return null;
  const raw = String(value).trim();
  let normalised = raw;
  if (/^\d{4}-\d{2}-\d{2}$/.test(raw)) {
    normalised = `${raw}T00:00:00`;
  } else if (/^\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}(:\d{2})?$/.test(raw)) {
    normalised = `${raw.replace(" ", "T")}Z`;
  }
  const date = new Date(normalised);
  return Number.isNaN(date.getTime()) ? null : date;
};

export const shortDate = (value: string) => {
  const date = parseDate(value);
  if (!date) return "—";
  return new Intl.DateTimeFormat("en-IN", { day: "2-digit", month: "short", year: "numeric" }).format(date);
};

export const expiryTone = (date: string | null) => {
  const parsed = parseDate(date);
  if (!parsed) return "neutral";
  // A batch stays sellable through the whole of its expiry day - finalize_sale rejects
  // only when expiry_date is strictly before today - so count calendar days from local
  // midnight. Measuring from the current instant marks a batch expiring today as expired.
  const startOfToday = new Date().setHours(0, 0, 0, 0);
  const days = (parsed.getTime() - startOfToday) / 86_400_000;
  if (days < 0) return "danger";
  if (days <= 90) return "warning";
  return "success";
};
