// A phone's largest text setting: from "Start a return" to Queue's "Continue", every button that leads on can be reached on five phones.
import { type App, expect, open, test } from "nsh/test";
import { warmForms } from "../bir/testing";
import { TYPE } from "../theme/tokens";

/** An iPhone's largest text setting: 53 points where the usual one is 17. */
const LARGEST_TEXT = 3.12;

const PHONES = [
  { width: 360, height: 640, platform: "android", safeArea: { top: 48, bottom: 24, left: 0, right: 0 } },
  { width: 360, height: 780, platform: "android", safeArea: { top: 48, bottom: 24, left: 0, right: 0 } },
  { width: 411, height: 914, platform: "android", safeArea: { top: 48, bottom: 24, left: 0, right: 0 } },
  { width: 375, height: 667, platform: "ios", safeArea: { top: 20, bottom: 0, left: 0, right: 0 } },
  { width: 390, height: 844, platform: "ios", safeArea: { top: 47, bottom: 34, left: 0, right: 0 } },
] as const;
type Phone = (typeof PHONES)[number];

/** One form of each kind: its period is a month, a quarter, a year or a date, or the form asks for it itself. */
const FORMS = ["0605", "1601C", "1701", "2551Q", "2552"];
/** What "Start a return" shows for the picked form: one of these. */
const ASKED = ["new-return-period", "new-return-date", "new-return-asks-later"];

/** As many lines as Queue's question has at most: two facts that are not set, and one about another return's sale. */
const LINES = ["EOPT tier", "Line of business", "A second sale"].map((what) => `${what} is not set in the tax profile. This return can go without it.`);

warmForms();

const at = (entry: string, phone: Phone, params: Record<string, unknown>) =>
  open(entry, { ...phone, modules: { nsh: { fontScale: LARGEST_TEXT } }, host: { params: { ...params, textScale: LARGEST_TEXT } } });

/** The whole of `id` stands on the screen, no part of it cut off. */
function whole(app: App, id: string, phone: Phone): boolean {
  const box = app.shows(`id:${id}`) ? app.layout(`id:${id}`) : null;
  return box !== null && !box.clipped && box.x >= 0 && box.y >= 0 && box.x + box.width <= phone.width && box.y + box.height <= phone.height;
}

/** Scrolls until the whole of `id` stands on the screen: each of `scrollers` as far as it hides a part of it, the innermost first. */
async function reach(app: App, scrollers: string[], id: string, phone: Phone): Promise<void> {
  for (const scroller of scrollers) {
    const [box, view] = [app.layout(`id:${id}`), app.layout(`id:${scroller}`)];
    if (!box || !view) break;
    const below = Math.ceil(box.y + box.height - view.y - view.height);
    const by = box.y < view.y ? Math.floor(box.y - view.y) : Math.max(0, below);
    if (by !== 0) await app.scroll(`id:${scroller}`, by);
  }
  if (!whole(app, id, phone)) throw new Error(`${id} cannot be reached: ${JSON.stringify(app.layout(`id:${id}`))}`);
}

for (const phone of PHONES) {
  const name = `${phone.width} x ${phone.height}`;

  test(`largest text, ${name}: Start a return keeps Open form and Cancel on the screen, and what the form asks for in reach`, async () => {
    const app = await at("../ShellDemo.tsx", phone, { forms: FORMS });
    await app.waitFor("id:nb-new");
    await app.press("id:nb-new");
    await app.waitFor("id:new-return >> text:Start a return");
    expect(app.spanStyle("id:new-return >> text:Start a return").fontSize).toBe(Math.round(TYPE.title.size * LARGEST_TEXT));
    for (const form of FORMS) {
      await reach(app, ["new-return-list", "new-return-parts"], `new-return-${form}`, phone);
      await app.press(`id:new-return-${form}`);
      const asked = ASKED.filter((id) => app.count(`id:${id}`) === 1);
      expect(asked).toHaveLength(1);
      for (const id of [...(app.count("id:new-return-asks") === 1 ? ["new-return-asks"] : []), asked[0]]) await reach(app, ["new-return-parts"], id, phone);
      for (const button of ["new-return-open", "new-return-cancel"]) expect(whole(app, button, phone)).toBe(true);
    }
    await app.press("id:new-return-cancel");
    await app.waitFor("id:new-return", { state: "gone" });
  }, 60_000);

  test(`largest text, ${name}: a form's Queue can be reached, and its question keeps Continue and Cancel on the screen`, async () => {
    const app = await at("../screens/form/FormPageAny.tsx", phone, {
      formCode: "2551Q", year: 2025, period: 1, tins: "not_activated", facts: { eopt_tier: "Micro", tax_classification: "SelfEmployed" }, queueWarns: LINES,
    });
    await app.waitFor("text:BIR Form 2551Q");
    await reach(app, ["form-scroll"], "fp-queue", phone);
    await app.press("id:fp-queue");
    await app.waitFor("id:queue-confirm >> text:Queue this return?");
    for (const button of ["queue-continue", "queue-cancel"]) expect(whole(app, button, phone)).toBe(true);
    await app.press("id:queue-continue");
    await app.waitFor("id:queue-confirm", { state: "gone" });
  }, 60_000);
}
