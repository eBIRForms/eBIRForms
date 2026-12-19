// A row drawer on a return that keeps its rows in a code's order (1601EQ's ATCs): the drawer follows its row when the rows re-sort,
// closes when the fill cannot say which row it wrote, and the page's notes go with the row they belong to.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createDemoTaxpayer, DEMO, warmForms } from "../../bir/testing";
import { scheduleProps } from "./rows";
import { FormSession, type FormTarget } from "./session";

warmForms();

// Tests share one database, so each opens its own quarter: no test reopens another's saved draft.
const quarter = (year: number, period: number): FormTarget => ({ tin: DEMO.tin, formCode: "1601EQ", year, period, mode: "return" });
const atc = (n: number) => `frm1601EQ:txtAtcCd${n}`;
const base = (n: number) => `frm1601EQ:txtTaxBase${n}`;
type Fill = typeof bir.screen_form_fill;
const door = bir as { screen_form_fill: Fill };
const realFill = bir.screen_form_fill;

/** 1601EQ with its schedule open and `rows` entered (ATC, tax base), and the first table's props (rows 1 to 6). */
async function withRows(target: FormTarget, rows: [string, string][]) {
  createDemoTaxpayer();
  const s = new FormSession(target);
  expect(await s.open()).toBe(null);
  await s.idle();
  s.choose({ "frm1601EQ:optWithheld:Y": "true", "frm1601EQ:optCategory:P": "true" });
  await s.idle();
  const option = (code: string) => s.box(atc(1)).options().find((o) => o.label.startsWith(code))!.value;
  for (const [i, [code, amount]] of rows.entries()) {
    s.choose({ [atc(i + 1)]: option(code) });
    await s.idle();
    s.edit(base(i + 1), amount);
    s.blur(base(i + 1));
    await s.idle();
  }
  const it = s.schema!.parts.flatMap((p) => p.items).find((i) => i.keys?.some((row) => row.includes(atc(1))))!;
  const table = scheduleProps(s, s.itemIdForKey(atc(1))!, it, () => false);
  return { s, table, option };
}

/** Each fill answered as `answer` reshapes it, for the length of `run`. */
async function answering(answer: (r: ReturnType<Fill>, edits: Record<string, string>) => void, run: () => Promise<void>) {
  door.screen_form_fill = ((...args: Parameters<Fill>): ReturnType<Fill> => {
    const r = realFill(...args);
    answer(r, args[2] as Record<string, string>);
    return r;
  }) as Fill;
  try {
    await run();
  } finally {
    door.screen_form_fill = realFill;
  }
}

test("1601EQ: a row whose ATC sorts before the rows above is followed by its drawer, and its tax base goes on its ATC", async () => {
  const { s, table, option } = await withRows(quarter(2025, 1), [["WI050", "50000"]]);
  try {
    table.onOpenRow(1);
    s.choose({ [atc(2)]: option("WI010") });
    await s.idle();
    expect(s.valueOf(atc(1))).toBe(option("WI010"));
    expect(table.openRow()).toBe(0);
    s.edit(base(1), "10000");
    s.blur(base(1));
    await s.idle();
    expect(s.shownOf(base(1))).toBe("10,000.00");
    expect(s.shownOf(base(2))).toBe("50,000.00");
  } finally {
    s.dispose();
  }
}, 30_000);

test("1601EQ: a fill that re-sorts the rows without knowing which row it wrote closes the drawer", async () => {
  const { s, table, option } = await withRows(quarter(2025, 2), [["WI050", "50000"]]);
  try {
    table.onOpenRow(1);
    await answering(
      (r) => {
        r.moved_rows = {};
        r.rows_resorted = true;
      },
      async () => {
        s.choose({ [atc(2)]: option("WI010") });
        await s.idle();
      },
    );
    expect(table.openRow()).toBe(null);
    // Nothing was typed onto WI050's row, which now stands at row 2.
    expect(s.shownOf(base(2))).toBe("50,000.00");
  } finally {
    s.dispose();
  }
}, 30_000);

test("1601EQ: the open row's ATC changing under the drawer, with no word from the fill, closes the drawer", async () => {
  const { s, table, option } = await withRows(quarter(2025, 3), [["WI050", "50000"]]);
  try {
    table.onOpenRow(0);
    await answering(
      (r) => {
        delete r.moved_rows;
        delete r.rows_resorted;
      },
      async () => {
        // A fill the drawer did not make writes row 2's ATC; it sorts first, so row 1 now shows WI010.
        s.choose({ [atc(2)]: option("WI010") });
        await s.idle();
      },
    );
    expect(s.valueOf(atc(1))).toBe(option("WI010"));
    expect(table.openRow()).toBe(null);
  } finally {
    s.dispose();
  }
}, 30_000);

test("1601EQ: a refused tax base moves with its row when the rows re-sort", async () => {
  const { s, option } = await withRows(quarter(2025, 4), [["WI050", "50000"]]);
  try {
    // A tax base typed on row 2 before its ATC is refused; the ATC chosen then sorts the row first, and the refusal goes with it.
    s.edit(base(2), "100");
    s.blur(base(2));
    await s.idle();
    const refusal = s.refusalOf(base(2));
    expect(refusal).not.toBe("");
    s.choose({ [atc(2)]: option("WI010") });
    await s.idle();
    expect(s.valueOf(atc(1))).toBe(option("WI010"));
    expect(s.refusalOf(base(1))).toBe(refusal);
    expect(s.refusalOf(base(2))).toBe("");
  } finally {
    s.dispose();
  }
}, 30_000);

test("1601EQ: taking a row's ATC away leaves the drawer where it is", async () => {
  const { s, table } = await withRows(quarter(2024, 1), [
    ["WI010", "10000"],
    ["WI020", "20000"],
    ["WI030", "30000"],
  ]);
  try {
    table.onOpenRow(1);
    s.choose({ [atc(2)]: "" });
    await s.idle();
    expect(table.openRow()).toBe(1);
  } finally {
    s.dispose();
  }
}, 30_000);
