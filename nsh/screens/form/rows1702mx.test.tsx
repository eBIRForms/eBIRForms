// 1702MX by hand: the rows of Schedules 3, 5, 6 and 10, the special rate's tax and the minimum tax take typing on the page.
import { expect, open, test } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const box = (stem: string) => `id:fp-frm1702MX:${stem}`;
const columns = (stem: string) => ["A", "B", "C"].map((column) => stem + column);
<<<<<<< bdc6c987f8a83fd993b3588dac071893419075e4
<<<<<<< 6b98004b863ed859c6b5a929a18e0a32d6d5d600
=======
>>>>>>> 7479b9046476998e81b8934d02f33a31d80cb3c5
/** The boxes by schedule, and the schedule's place among the page's parts: a test draws one part only. */
const TYPED: [schedule: string, part: number, stems: string[]][] = [
  ["Schedule 2", 6, ["txtPg2Sc2It15B", "txtPg2Sc2It18C"]],
  ["Schedule 3", 7, ["30", "31"].flatMap((item) => [`txtPg2Sc3It${item}`, ...columns(`txtPg2Sc3It${item}`)])],
  ["Schedule 5", 9, ["d", "e", "f", "g", "h", "i"].flatMap((row) => [`txtPg3Sc5It17${row}`, ...columns(`txtPg3Sc5Itm17${row}`)])],
  ["Schedule 6", 10, [
    "txtPg6Sc6I2description", "txtPg6Sc6I2legal", "txtPg6Sc6I2CA", "txtPg3Sc6I2CB", "txtPg6Sc6I2CC",
    "txtPg6Sc6I3description", "txtPg6Sc6I3legal", "txtPg6Sc6I3CA", "txtPg4Sc6I3CB", "txtPg6Sc6I3CC",
    "txtPg3Sc6I4description", "txtPg3Sc6I4legal", "txtPg3Sc6I4CA", "txtPg3Sc6I4CB", "txtPg3Sc6I4CC",
  ]],
  ["Schedule 10", 16, ["2", "3", "5", "6", "7", "8"].flatMap((item) => [`txtPg4Sc10Itm${item}`, ...columns(`txtPg4Sc10Itm${item}`)])],
];

for (const [schedule, part, stems] of TYPED)
  test(`1702MX ${schedule}: every row BIR's page opens takes typing`, async () => {
    const app = await open("./FormPageAny.tsx", {
      width: 1440, height: 900, platform: "macos" as const,
      host: {
        params: {
          formCode: "1702MX", year: 2025, period: 0, mode: "return", openParts: [part],
          edits: { "frm1702MX:txtPg1Pt1I8": "01/02/2015", "frm1702MX:rdoPg1Pt1I13MethodOfDeduc": "Itemized" },
        },
      },
    });
    await app.waitFor("text:BIR Form 1702MX", { timeout: 20_000 });
    const typed = new Set<string>();
    const missing = () => stems.filter((stem) => !typed.has(stem));
    const look = () => missing().forEach((stem) => { if (typeof app.value(box(stem)) === "string") typed.add(stem); });
    look();
    // Down the page, then again from its top: the answers that open the rows may still be on their way the first time.
    for (let i = 0; i < 36 && missing().length > 0; i++) {
      await app.scroll("id:form-scroll", i % 12 === 11 ? -8000 : 600).catch(() => {});
      look();
    }
    expect(missing()).toEqual([]);
  }, 60_000);
<<<<<<< bdc6c987f8a83fd993b3588dac071893419075e4
=======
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
  const look = () => TYPED.forEach((stem) => { if (typeof app.value(box(stem)) === "string") typed.add(stem); });
  look();
  for (let i = 0; i < 80 && typed.size < TYPED.length; i++) {
    await app.scroll("id:form-scroll", 400).catch(() => {});
    look();
  }
  expect(TYPED.filter((stem) => !typed.has(stem))).toEqual([]);
}, 60_000);
>>>>>>> 06acc5dc442c0f9cd01832ffcf4290f4f26ac6c2
=======
>>>>>>> 7479b9046476998e81b8934d02f33a31d80cb3c5
