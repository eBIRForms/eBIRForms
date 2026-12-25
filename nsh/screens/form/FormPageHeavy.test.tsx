// The heaviest form (1702RT) on the page: opens with the first part, Expand all mounts every part, typing re-renders
// its own box. Run with --trace to see the mount batches per step (numbers in the B1 report).
import { expect, open, test } from "nsh/test";

test("desktop: 1702RT opens, Expand all mounts every part, typing an amount computes", async () => {
  const app = await open("./FormPageHeavy.tsx", { width: 1440, height: 900, platform: "macos" });
  await app.waitFor("text:BIR Form 1702RT");
  await app.waitFor("id:fp-parts-toggle");
  await app.press("id:fp-parts-toggle");
  await app.waitFor("id:fp-part-11");
  await app.waitFor("text:12 parts");
  // The rows are a list in the page (F5): only the rows near the viewport are drawn; the box is drawn once scrolled to.
  for (let i = 0; i < 30 && !app.shows("id:fp-frm1702RT:txtPg2Pt4I27Sales"); i++) await app.scroll("id:form-scroll", 800).catch(() => {});
  expect(app.count("id:fp-frm1702RT:txtPg2Pt4I27Sales")).toBe(1);
  await app.clear("id:fp-frm1702RT:txtPg2Pt4I27Sales");
  await app.type("id:fp-frm1702RT:txtPg2Pt4I27Sales", "1000");
  // #682: the box writes once when it is left, so the computation and the save wait for the leave.
  await app.submit("id:fp-frm1702RT:txtPg2Pt4I27Sales");
  await app.wait(400);
  await app.waitFor("text:✓ Saved", { timeout: 5000 });
  // Exactly the typed sales amount is what the return computes with: the part's
  // gross income (item 31, sales less the empty returns and discounts) shows it.
  // Item 31 is read in its own box: other whole-peso boxes (the compromise) can show the same amount.
  const item31 = "id:fp-frm1702RT:txtPg2Pt4I31GrossIncome";
  for (let i = 0; i < 10 && !app.shows(item31); i++) await app.scroll("id:form-scroll", 200).catch(() => {});
  expect(app.shows(`${item31} >> text:1,000`)).toBe(true);
});
