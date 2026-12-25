// The print preview's click-to-focus on the form page (the desktop preview's Form guide), played through
// FormPageAny's previewClick param exactly as a SheetCanvas press resolves and focuses it: a click on one
// field of a multi-field row pulses just that field's control (Item 9's ZIP beside its address, Item 12's
// radio group beside 12A's specify box), a click on a row of one control pulses the whole row, and a click
// naming a control another answer keeps shut falls back to the row. Desktop only — the guide is a desktop thing.
import { expect, open, test } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const ENTRY = "./FormPageAny.tsx";
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };

// Every test its own period: the file shares one database, and a pick or a typed key autosaves.
function openClick(params: Record<string, unknown>) {
  return open(ENTRY, { ...DESKTOP, host: { params: { formCode: "2551Q", year: 2025, openParts: "all", ...params } } });
}

test("desktop: a ZIP click pulses just the ZIP box — not the row, not the address", async () => {
  const app = await openClick({ period: 4, previewClick: { cell: "p1c35", key: "frm2551Qv2018:zipCode" } });
  await app.waitFor("id:fp-fieldhighlight-frm2551Qv2018:zipCode", { timeout: 15000 });
  expect(app.count("id:fp-highlight-1:3")).toBe(0);
  expect(app.count("id:fp-fieldhighlight-frm2551Qv2018:registeredAddress")).toBe(0);
});

test("desktop: an address-line click pulses just the address box", async () => {
  const app = await openClick({ period: 3, previewClick: { cell: "p1c32", key: "derived:address_line1" } });
  await app.waitFor("id:fp-fieldhighlight-frm2551Qv2018:registeredAddress", { timeout: 15000 });
  expect(app.count("id:fp-highlight-1:3")).toBe(0);
  expect(app.count("id:fp-fieldhighlight-frm2551Qv2018:zipCode")).toBe(0);
});

test("desktop: an Item 12 Yes/No click pulses just the radio group", async () => {
  const app = await openClick({ period: 2, previewClick: { cell: "p1c43", key: "frm2551Qv2018:taxTreaty_1" } });
  await app.waitFor("id:fp-fieldhighlight-radio:1:6", { timeout: 15000 });
  expect(app.count("id:fp-highlight-1:6")).toBe(0);
  expect(app.count("id:fp-fieldhighlight-frm2551Qv2018:txtTaxReliefSpecify")).toBe(0);
});

test("desktop: a 12A specify click with the box still shut pulses item 12's Yes/No and says what opens the box", async () => {
  // Item 12 unanswered: the specify box is shut, so the click leads to the answer that opens it (G2): the Yes/No
  // control pulses and the row says what the box needs. The whole row never glows in its place.
  const app = await openClick({ period: 1, previewClick: { cell: "p1c42", key: "derived:line:tax_relief_specify" } });
  await app.waitFor("id:fp-fieldhighlight-radio:1:6", { timeout: 15000 });
  await app.waitFor("id:fp-gate-hint-1:6", { timeout: 15000 });
  expect(app.count("id:fp-highlight-1:6")).toBe(0);
  expect(app.count("id:fp-fieldhighlight-frm2551Qv2018:txtTaxReliefSpecify")).toBe(0);
});

test("desktop: a 12A specify click once Yes draws the box pulses just the specify control", async () => {
  const app = await openClick({
    year: 2024,
    period: 4,
    setup: [{ pick: "frm2551Qv2018:taxTreaty_1" }],
    previewClick: { cell: "p1c42", key: "derived:line:tax_relief_specify" },
  });
  await app.waitFor("id:fp-fieldhighlight-frm2551Qv2018:txtTaxReliefSpecify", { timeout: 15000 });
  expect(app.count("id:fp-highlight-1:6")).toBe(0);
  expect(app.count("id:fp-fieldhighlight-radio:1:6")).toBe(0);
});

test("desktop: a money click on a single-control row still pulses the whole row", async () => {
  const app = await openClick({ year: 2024, period: 3, previewClick: { cell: "p1c55", key: "frm2551Qv2018:txt15" } });
  await app.waitFor("id:fp-highlight-2:1", { timeout: 15000 });
  expect(app.count("id:fp-fieldhighlight-frm2551Qv2018:txt15")).toBe(0);
});

test("desktop: a click into an Additional-details fold opens it and pulses just its box", async () => {
  // 1602Q's schedule amounts sit in a real fold (row 6:0): shut, the box cannot glow or take the keyboard
  // at all, so the click opens the fold (as a profile Edit does) and the pulse lands on the one box.
  // (Resolution maps the writer key, so the cell id only echoes into the print-side group id.)
  const app = await openClick({ formCode: "1602Q", period: 1, previewClick: { cell: "p2c40", key: "frm1602Q:txtSched1Amount15" } });
  await app.waitFor("id:fp-fieldhighlight-frm1602Q:txtSched1Amount15", { timeout: 15000 });
  expect(app.count("id:fp-highlight-6:0")).toBe(0);
  // The overlay mounts inside the fold's body, so its presence is the proof the fold opened;
  // and no sibling box of the fold takes the pulse.
  expect(app.count("id:fp-fieldhighlight-frm1602Q:txtSched1Tax15")).toBe(0);
});

test("desktop: an Item 17 specify click pulses just its box and puts the keyboard in it, not in the amount", async () => {
  const app = await openClick({ year: 2024, period: 2, previewClick: { cell: "p1c187", key: "frm2551Qv2018:txt17Specify" } });
  await app.waitFor("id:fp-fieldhighlight-frm2551Qv2018:txt17Specify", { timeout: 15000 });
  expect(app.count("id:fp-highlight-2:3")).toBe(0);
  expect(app.count("id:fp-fieldhighlight-frm2551Qv2018:txt17")).toBe(0);
  // The click focuses the very control it pulses: a typed key lands in the specify box, the amount stays empty.
  // Focus lands after the reveal's scroll, so the key is pressed again until the box has it (as the pill-step tests do).
  const box = "id:fp-frm2551Qv2018:txt17Specify";
  for (let i = 0; i < 8 && !(app.value(box) ?? "").includes("x"); i++) {
    await app.keyboard.press("x");
    await app.waitUntil(() => (app.value(box) ?? "").includes("x"), { timeout: 1500 }).catch(() => undefined);
  }
  expect(app.value(box) ?? "").toContain("x");
  expect(app.value("id:fp-frm2551Qv2018:txt17") ?? "").not.toContain("x");
});

test("desktop: a range with date ends lights on a click", async () => {
  // Row 2:12 holds Tax Agent Accreditation No. beside the Date of Issue / Date of Expiry range.
  // Clicking either date end pulses the range overlay (`fp-fieldhighlight-txtDateIssue`), not the row or accreditation box.
  const app = await openClick({ formCode: "2551Q", year: 2024, period: 1, previewClick: { cell: "p1c108", key: "txtDateExpiry" } });
  await app.waitFor("id:fp-fieldhighlight-txtDateIssue", { timeout: 15000 });
  expect(app.count("id:fp-highlight-2:12")).toBe(0);
  expect(app.count("id:fp-fieldhighlight-txtTaxAgentNo")).toBe(0);
});
