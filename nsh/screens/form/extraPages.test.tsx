// The line under the attachment count box: how many lettered pages the added rows and long texts print on, by the names they print. It
// never changes a number: the count box stays as the filer left it.
import { expect, open, test } from "nsh/test";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { extraPagesText } from "./extraPages";
import { FormSession } from "./session";

warmForms();

const COUNT = "frm1700:txtPg1I37NumberOfAttachments";
const employer = (row: string) => `frm1700:txtPg2I${row}PartVIEmployerName1`;

test("the sentence names one page, two pages and three, and says nothing for none", () => {
  const text = (...labels: string[]) => extraPagesText({ key: COUNT, labels });
  expect(text("Page 2-A")).toBe("Your printed return has 1 extra page (Page 2-A) because of added rows or long texts. Count it here if you attach it.");
  expect(text("Page 2-A", "Page 2-B")).toBe("Your printed return has 2 extra pages (Page 2-A and Page 2-B) because of added rows or long texts. Count them here if you attach them.");
  expect(text("Page 1-A", "Page 2-A", "Page 2-B")).toContain("3 extra pages (Page 1-A, Page 2-A and Page 2-B)");
  expect(text()).toBe("");
  expect(extraPagesText(null)).toBe("");
});

test("1700 item 37: the line comes with the first lettered page and goes with its rows; the count and Check stay the filer's", async () => {
  createDemoTaxpayer();
  const s = new FormSession({ tin: DEMO.tin, formCode: "1700", year: 2025, period: 0, mode: "return" });
  try {
    expect(await s.open()).toBe(null);
    await s.idle();
    let id = "";
    s.schema!.parts.forEach((part, p) => part.items.forEach((item, i) => {
      if ((item.f ?? []).some((f) => f.k === COUNT)) id = `${p}:${i}`;
    }));
    expect(id).not.toBe("");
    const line = () => s.row(id)().extraPages;
    const type = async (key: string, text: string) => {
      s.edit(key, text);
      s.flush();
      await s.idle();
    };
    for (const row of ["1", "2", "3", "4"]) await type(employer(row), `Employer ${row}`);
    expect(line()).toBe(null);
    // Each added row asks for its own TIN; every other message stays as it was.
    const messages = () => JSON.stringify(s.errors().filter((e) => !e.field.startsWith("employers[")));
    const before = messages();
    const last = async () => {
      for (let n = 2; n <= 60; n++) {
        await type(employer(`4_${n}`), `Added ${n}`);
        if (line()) return n;
      }
      return 0;
    };
    const n = await last();
    expect(n).toBeGreaterThan(1);
    expect(line()?.key).toBe(COUNT);
    expect(line()?.sentence).toMatch(/^Your printed return has 1 extra page \(Page \d+-A\) because of added rows or long texts\. Count it here if you attach it\.$/);
    expect(s.valueOf(COUNT)).toBe("");
    expect(messages()).toBe(before);
    await type(COUNT, "3");
    expect(s.valueOf(COUNT)).toBe("3");
    expect(line()).not.toBe(null);
    const added = s.schema!.parts.flatMap((p) => p.items).flatMap((it) => it.keys ?? []).find((row) => row.includes(employer(`4_${n}`)))!;
    s.deleteRow(added.filter((k): k is string => !!k));
    await s.idle();
    expect(line()).toBe(null);
    expect(s.valueOf(COUNT)).toBe("3");
  } finally {
    s.dispose();
  }
}, 120_000);

test("the page draws the line under item 37, as a note and not as a message", async () => {
  const edits = Object.fromEntries(["1", "2", "3", "4"].map((row) => [employer(row), `Employer ${row}`]));
  const more = Array.from({ length: 20 }, (_, i) => ({ edits: { [employer(`4_${i + 2}`)]: `Added ${i + 2}` } }));
  const app = await open("./FormPageAny.tsx", {
    width: 1440, height: 900, platform: "macos" as const,
    host: { params: { formCode: "1700", year: 2025, period: 0, openParts: "all", setup: [{ edits }, ...more] } },
  });
  await app.waitFor("text:BIR Form 1700");
  const line = `id:fp-extra-pages-${COUNT}`;
  for (let i = 0; i < 20 && !app.shows(line); i++) await app.scroll("id:form-scroll", 300).catch(() => {});
  await app.waitFor(line, { timeout: 20_000 });
  expect(app.texts().filter((t) => t.startsWith("Your printed return has ")).length).toBe(1);
  expect(app.shows(`id:fp-boxmsg-${COUNT}`)).toBe(false);
  expect(app.value(`id:fp-${COUNT}`)).toBe("");
}, 60_000);
