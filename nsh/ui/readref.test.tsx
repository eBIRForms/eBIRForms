// The pre-close read of a focused money box (fields.tsx readRef). A box never edited in this focus holds the amount the
// return already has: reporting it would read a never-edited return as a saved draft at server end, so the read returns
// early exactly as a normal leave reports nothing (#1057 box 3). An edited box reports the leave's value: the settle
// rounding applies.
import { expect, open, test } from "nsh/test";
import { readout, SIZES } from "./harness";

for (const size of SIZES) {
  test(`${size.name}: a focused but never-edited amount reports nothing on a pre-close read`, async () => {
    const app = await open("./readref.fixture.tsx", size.options);
    expect(readout(app, "Reports:")).toBe("Reports: 0");
    // Focus the box without editing it (a press lands the keys; nothing is typed).
    await app.press("id:rr-amount");
    await app.press("id:rr-read");
    // The read must not invent a report: the amount and the report count stay exactly as they were.
    expect(readout(app, "Reports:")).toBe("Reports: 0");
    expect(readout(app, "Amount:")).toBe("Amount: 1234.56");
  });

  test(`${size.name}: an edited amount reports the leave's rounded value on a pre-close read`, async () => {
    const app = await open("./readref.fixture.tsx", size.options);
    await app.clear("id:rr-amount");
    await app.type("id:rr-amount", "1.255");
    const before = readout(app, "Reports:");
    await app.press("id:rr-read");
    // The settle rounding of a normal leave applies: 1.26, not the raw 1.255.
    expect(readout(app, "Amount:")).toBe("Amount: 1.26");
    expect(readout(app, "Reports:")).not.toBe(before);
  });
}
