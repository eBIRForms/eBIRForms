// 1702MX by hand: the rows of Schedules 3, 5, 6 and 10, the special rate's tax and the minimum tax take typing on the page.
import { expect, open, test } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const box = (stem: string) => `id:fp-frm1702MX:${stem}`;
const columns = (stem: string) => ["A", "B", "C"].map((column) => stem + column);
const TYPED = [
  "txtPg2Sc2It15B",
  "txtPg2Sc2It18C",
  ...["30", "31"].flatMap((item) => [`txtPg2Sc3It${item}`, ...columns(`txtPg2Sc3It${item}`)]),
  ...["d", "e", "f", "g", "h", "i"].flatMap((row) => [`txtPg3Sc5It17${row}`, ...columns(`txtPg3Sc5Itm17${row}`)]),
  "txtPg6Sc6I2description", "txtPg6Sc6I2legal", "txtPg6Sc6I2CA", "txtPg3Sc6I2CB", "txtPg6Sc6I2CC",
  "txtPg6Sc6I3description", "txtPg6Sc6I3legal", "txtPg6Sc6I3CA", "txtPg4Sc6I3CB", "txtPg6Sc6I3CC",
  "txtPg3Sc6I4description", "txtPg3Sc6I4legal", "txtPg3Sc6I4CA", "txtPg3Sc6I4CB", "txtPg3Sc6I4CC",
  ...["2", "3", "5", "6", "7", "8"].flatMap((item) => [`txtPg4Sc10Itm${item}`, ...columns(`txtPg4Sc10Itm${item}`)]),
];

test("1702MX: every row BIR's page opens takes typing", async () => {
  const app = await open("./FormPageAny.tsx", {
    width: 1440, height: 900, platform: "macos" as const,
    host: {
      params: {
        formCode: "1702MX", year: 2025, period: 0, mode: "return", openParts: "all",
        edits: { "frm1702MX:txtPg1Pt1I8": "01/02/2015", "frm1702MX:rdoPg1Pt1I13MethodOfDeduc": "Itemized" },
      },
    },
  });
  await app.waitFor("text:BIR Form 1702MX", { timeout: 20_000 });
  const typed = new Set<string>();
  // Asked only until it was seen: every question walks the drawn page, and a slow machine draws this one with all its parts open.
  const look = () => TYPED.forEach((stem) => { if (!typed.has(stem) && typeof app.value(box(stem)) === "string") typed.add(stem); });
  look();
  for (let i = 0; i < 80 && typed.size < TYPED.length; i++) {
    await app.scroll("id:form-scroll", 600).catch(() => {});
    look();
  }
  expect(TYPED.filter((stem) => !typed.has(stem))).toEqual([]);
}, 150_000);
