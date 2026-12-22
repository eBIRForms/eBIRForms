// The TIN row of every form shows every digit of its boxes, the branch code's five first of all: each form opens as a
// Form library sample for the demo taxpayer, and each box's room (the width the row gives it, less its padding and
// border) holds the digits the tax profile fills in, on the desktop row and on a 320 pt phone.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createDemoTaxpayer, DEMO } from "../../bir/testing";
import { readBoxPad, tinCellRoom } from "./controls/model";
import { isTinItem, tinWeights, tinWidths } from "./schema";
import { FormSession } from "./session";

const FORMS = bir.screen_forms_index();

/** Every branch code box the 44 forms draw, by its form: the filer's own first, then a spouse, buyer, seller or payor. */
const BRANCH: Record<string, string[]> = {
  "0605": ["txtBranchCode"],
  "0619E": ["txtBranchCode"],
  "0619F": ["txtBranchCode"],
  "1600PT": ["txtPg1TIN4"],
  "1600VT": ["txtPg1TIN4"],
  "1600WP": ["txtBranchCode"],
  "1601C": ["txtBranchCode"],
  "1601EQ": ["txtBranchCode"],
  "1601FQ": ["txtBranchCode"],
  "1602Q": ["txtBranchCode"],
  "1603Q": ["txtBranchCode"],
  "1604C": ["branchCode"],
  "1604E": ["txtBranchCode"],
  "1604F": ["branchCode"],
  "1606": ["txtBranchCode", "txtBranchCodeS"],
  "1700": ["txtPg1I4BranchCode", "txtPg1I18SBranchCode"],
  "1701": ["txtPg1I4BranchCode", "txtPg2I1BranchCode"],
  "1701A": ["txtBranchCode", "txtSpouseBranchCode"],
  "1701MS": ["txtPg1BranchCode", "txtPg2BranchCodeSpouse"],
  "1701Q": ["txtBranchCode", "txtSpouseBranchCode"],
  "1702EX": ["txtPg1Pt1I6TINC4"],
  "1702MX": ["txtPg1Pt1I6TINC4"],
  "1702Q": ["txtBranchCode"],
  "1702RT": ["txtPg1Pt1I6TIN4"],
  "1706": ["txtBranchCode", "txtBranchCodeB"],
  "1707": ["txtPg1TIN4"],
  "1707A": ["txtI5BranchMask"],
  "1800": ["txtBranchCode"],
  "1801": ["branchCode_1", "txtBranchCodeE"],
  "2000": ["txtBranchCode"],
  "2000OT": ["txtBranchCode"],
  "2200A": ["branchCode"],
  "2200AN": ["txtBranchCode"],
  "2200C": ["txtPg1TIN4"],
  "2200M": ["txtPg1TIN4"],
  "2200P": ["txtPg1TIN4"],
  "2200S": ["txtBranchCode"],
  "2200T": ["branchCode"],
  "2307": ["txtPayeeBranchCode", "txtPayorBranchCode"],
  "2550M": ["txtBranchCode"],
  "2550Q": ["branchCode"],
  "2551Q": ["txtBranchCode"],
  "2552": ["txtPg1TIN4"],
  "2553": ["txtBranchCode"],
};

/** The branch code boxes the tax profile does not fill on a new sample: another party's TIN. */
const OTHER_PARTY = /Spouse$|^txtSpouse|^txtPg1I18S|^txtPg2I1|^txtBranchCode[SBE]$|^txtPayee/;

/** One 13 pt tabular digit of Inter (tinShapes.test.ts), and the width of the grid on a 320 pt phone. */
const DIGIT = 26 / 3;
const PHONE_GRID = 226;

test("every form of the library is named", () => {
  expect(FORMS.map((form) => form.c).sort()).toEqual(Object.keys(BRANCH).sort());
});

FORMS.forEach((form) => {
  test(`${form.c}: the branch code shows all five digits`, async () => {
    createDemoTaxpayer();
    const s = new FormSession({ tin: DEMO.tin, formCode: form.c, year: 0, period: 0, mode: "sample" });
    try {
      expect(await s.open()).toBe(null);
      await s.idle();
      const named: string[] = [];
      const cut: string[] = [];
      for (const it of (s.schema?.parts ?? []).flatMap((part) => part.items)) {
        if (!isTinItem(it)) continue;
        const fs = it.f || [];
        const wide = tinWidths(fs).map((width) => width - 2 - 2 * readBoxPad(false));
        const phone = tinCellRoom(PHONE_GRID, tinWeights(fs), readBoxPad(true));
        fs.forEach((f, i) => {
          const name = f.k.split(":").pop() ?? f.k;
          const branch = fs.length === 4 && i === 3;
          const value = s.box(f.k).value();
          if (branch) {
            named.push(name);
            if (!OTHER_PARTY.test(name)) expect(`${name} ${value}`).toBe(`${name} ${DEMO.tin.slice(9)}`);
          }
          const digits = Math.max(value.length, branch ? 5 : fs.length === 1 ? 14 : 3);
          if (wide[i] < digits * DIGIT) cut.push(`${name} at 600 pt and wider: ${wide[i]} pt for ${digits} digits`);
          if (phone[i] < digits * DIGIT) cut.push(`${name} on a 320 pt phone: ${phone[i]} pt for ${digits} digits`);
        });
      }
      expect(named).toEqual(BRANCH[form.c]);
      expect(cut).toEqual([]);
    } finally {
      s.dispose();
    }
  }, 60_000);
});
