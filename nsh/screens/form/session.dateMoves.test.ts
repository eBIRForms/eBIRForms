// The date in item 1 names the return: typed or put right there, the return moves to that day, and the page, Recent and Back open
// it there. Through the real door (scratch database, the demo taxpayer Juana Santos).
import { expect, test } from "nsh/test";
import { createDemoTaxpayer, DEMO, warmForms } from "../../bir/testing";
import { FormSession, type FormTarget, type SessionHooks } from "./session";

// The first form call of a process builds every form's schema; a test's JS call has 2 s on the headless runner, a file's load 10 s.
warmForms();
createDemoTaxpayer();

/** Item 1's date on each form it names a return of: one box to the filer. */
const ITEM_1: Record<string, string> = {
  "2552": "frm2552:txtPg1I1Month#date",
  "2000OT": "frm2000OT:txtTransactionDate",
  "2200AN": "frm2200ANv2018:txtMonth#date",
  "2200C": "frm2200C:txtPg1I1Month#date",
  "2200S": "frm2200S:txtMonth1#date",
};

/** A page: its session, and what it told the frame. */
async function page(target: FormTarget) {
  const moved: { to: FormTarget; from?: FormTarget }[] = [];
  const saved: FormTarget[] = [];
  const hooks: SessionHooks = { toast: () => "t", onSaved: (t) => saved.push(t), onRetarget: (to, from) => moved.push({ to, from }) };
  const s = new FormSession(target, hooks);
  expect(await s.open()).toBe(null);
  await s.idle();
  return { s, moved, saved };
}

const idOf = (s: FormSession) => (s as unknown as { st: { draft: { id?: number } | null } }).st.draft?.id;

for (const [code, item1] of Object.entries(ITEM_1)) {
  test(`${code}: dated in item 1, saved and read again, the return is the one Recent opens`, async () => {
    const start: FormTarget = { tin: DEMO.tin, formCode: code, year: 2025, period: 3, mode: "return" };
    const { s, moved, saved } = await page(start);
    const type = async (date: string) => {
      s.edit(item1, date);
      await s.flushNow();
      await s.idle();
    };
    await type("03/15/2025");
    expect(moved.length).toBe(1);
    expect(moved[0].from).toMatchObject({ year: 2025, period: 3 });
    expect(moved[0].to).toMatchObject({ formCode: code, year: 2025, period: 3, key: 315, mode: "return" });
    expect(saved.at(-1)).toEqual(moved[0].to);
    const id = idOf(s);
    expect(id).toBeTruthy();

    // As after Queue: the page reads the return again, at the day it has now.
    expect(await s.reload()).toBe(null);
    await s.idle();
    expect(idOf(s)).toBe(id);

    // Another month: the same return, moved.
    await type("05/02/2025");
    expect(moved.length).toBe(2);
    expect(moved[1].from).toEqual(moved[0].to);
    expect(moved[1].to).toMatchObject({ year: 2025, period: 5, key: 502 });
    expect(await s.reload()).toBe(null);
    await s.idle();
    expect(idOf(s)).toBe(id);
    s.dispose();

    // From Recent: the target the page reported.
    const again = await page(saved.at(-1)!);
    expect(idOf(again.s)).toBe(id);
    // A save that leaves the date alone moves nothing.
    again.s.saveNow();
    await again.s.idle();
    expect(again.moved.length).toBe(0);
    again.s.dispose();
  });
}
