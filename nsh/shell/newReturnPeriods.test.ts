// New return offers a form for the periods its calendar lists: all 44 forms, against the real deadlines of a taxpayer who files every one of
// them. A form the calendar does not list by period is named below, with the reason.
import { expect, test } from "nsh/test";
import { bir } from "../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../bir/testing";
import { periodOptions, type Frequency } from "../lib/periods";

// The first form call of a process builds every form's schema; a test's JS call has 2 s on the headless runner, a file's load 10 s.
warmForms();

const YEAR = 2025;

/** Due by the day of a sale, a gift, a removal or a payment: the calendar lists a return of it once that return is saved. */
const DUE_BY_ITS_DAY = [
  "0605", "1600WP", "1606", "1706", "1707", "1800", "1801", "2000", "2000OT", "2200A", "2200AN", "2200M", "2200P", "2200S", "2200T", "2307", "2552", "2553",
];
/** The monthly VAT declaration, not required since 2023: New return offers every month, the calendar lists none. */
const NOT_REQUIRED = ["2550M"];
/** One return a year. The calendar lists it for the year (0); a return keeps it as the year's first (1), and opens there from both. */
const ONE_A_YEAR = "1707A";

const forms = () => bir.screen_forms_index() as { c: string; freq: Frequency }[];

/** The periods the calendar lists for each form of tax year YEAR, lowest first. */
function calendar(): Map<string, number[]> {
  createDemoTaxpayer();
  if (!bir.list_tax_years(DEMO.tin).includes(YEAR)) bir.add_tax_year(DEMO.tin, YEAR, false);
  bir.set_yearly_forms(DEMO.tin, YEAR, forms().map((f) => f.c));
  const listed = new Map<string, number[]>();
  for (const row of bir.deadlines_between(`${YEAR}-01-01`, `${YEAR + 1}-12-31`)) {
    if (row.taxable_year !== YEAR || row.tin !== DEMO.tin) continue;
    listed.set(row.form_code, [...(listed.get(row.form_code) ?? []), row.period].sort((a, b) => a - b));
  }
  return listed;
}

/** What New return offers on the day `now`, lowest first. */
const offered = (f: { c: string; freq: Frequency }, now: Date) => periodOptions(f.c, f.freq, YEAR, now).map((o) => o.value).reverse();

test("the forms the calendar does not list by period are the ones named here", () => {
  const listed = calendar();
  expect(forms().length).toBe(44);
  expect(forms().map((f) => f.c).filter((code) => !listed.has(code)).sort()).toEqual([...DUE_BY_ITS_DAY, ...NOT_REQUIRED].sort());
  expect(listed.get(ONE_A_YEAR)).toEqual([0]);
  expect(offered({ c: ONE_A_YEAR, freq: "As needed" }, new Date(YEAR + 1, 2, 15))).toEqual([1]);
});

test("a past year: every other form is offered for the periods its calendar lists", () => {
  const listed = calendar();
  const periodic = forms().filter((f) => listed.has(f.c) && f.c !== ONE_A_YEAR);
  expect(periodic.length).toBe(24);
  const now = new Date(YEAR + 1, 2, 15);
  expect(periodic.map((f) => `${f.c}: ${offered(f, now).join(" ")}`)).toEqual(periodic.map((f) => `${f.c}: ${listed.get(f.c)!.join(" ")}`));
});

test("the year itself: the ones that have begun, and New return starts on the last of them", () => {
  const listed = calendar();
  const periodic = forms().filter((f) => listed.has(f.c) && f.c !== ONE_A_YEAR);
  for (let month = 1; month <= 12; month++) {
    const now = new Date(YEAR, month - 1, 24);
    const begun = (f: { c: string; freq: Frequency }) =>
      listed.get(f.c)!.filter((p) => (f.freq === "Monthly" ? p <= month : f.freq === "Quarterly" ? p <= Math.ceil(month / 3) : true));
    expect(periodic.map((f) => `${month} ${f.c}: ${offered(f, now).join(" ")}`)).toEqual(periodic.map((f) => `${month} ${f.c}: ${begun(f).join(" ")}`));
    // The first line of the list is the one that is set (NewReturn.tsx `period`).
    for (const f of periodic) expect(`${f.c} ${periodOptions(f.c, f.freq, YEAR, now)[0]!.value}`).toBe(`${f.c} ${begun(f).at(-1)}`);
  }
});
