// An answer that shuts boxes, on every form: what the filer typed there goes with the boxes, whether the return holds it already, it is not
// taken over yet, or it was refused, and so does the text a number box that still has the keys says once more as it leaves the page. The
// filer who changes their mind has nothing left to do about a box that is gone.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { FormSession } from "./session";

warmForms();

const TEXT: Record<string, string> = { money: "120", num: "120", int: "12", pct: "5", text: "A", date: "01/15/2025" };

/** One answer of a row the page draws, and how the filer gives it. */
interface Answer {
  id: string;
  row: string;
  give: () => void;
}

/** Boxes that keep their text when an answer shuts them, and whose check asks for it to be emptied. */
const asked = new Set<string>();

/** The boxes answers opened and shut again, over every form: a test that finds none proves nothing. */
const tried = { boxes: 0, forms: new Set<string>() };

const FORMS = bir.screen_forms_index();

for (const form of FORMS) {
  test(`${form.c}: an answer that shuts a box takes along what was typed in it`, async () => {
    createDemoTaxpayer();
    const s = new FormSession({ tin: DEMO.tin, formCode: form.c, year: 2025, period: form.freq === "Annual" ? 0 : 1, mode: "return" });
    try {
      expect(await s.open()).toBe(null);
      const settle = async () => {
        await s.idle();
        for (let i = 0; i < 3 && s.overlay()?.kind === "removal"; i++) {
          s.confirmRemoval();
          await s.idle();
        }
      };
      await settle();
      const items = s.schema!.parts.flatMap((part, pi) => part.items.map((it, ii) => ({ id: `${pi}:${ii}`, it })));
      const typed = items.flatMap(({ it }) => (it.f ?? []).filter((f) => f.t in TEXT && !f.c).map((f) => ({ k: f.k, text: TEXT[f.t] })));
      const shut = () => new Set(typed.filter(({ k }) => s.box(k).off()).map(({ k }) => k));
      const answersOf = (row: string): Answer[] => {
        const fields = items.find(({ id }) => id === row)?.it.f ?? [];
        return fields.flatMap((f) => {
          const id = (value: string) => `${f.k}=${value}`;
          if (f.t === "radio") return [{ id: id("true"), row, give: () => s.valueOf(f.k) !== "true" && s.pickRadio(f.k) }];
          if (f.t === "chk") return ["true", "false"].map((value) => ({ id: id(value), row, give: () => s.choose({ [f.k]: value }) }));
          if (f.t === "sel") return s.box(f.k).options().slice(0, 8).map((o) => ({ id: id(o.value), row, give: () => s.choose({ [f.k]: o.value }) }));
          return [];
        });
      };
      // The answers that open the boxes shut now, each once; an answer given stays, so the boxes behind it come next.
      const seen = new Set<string>();
      const nextAnswer = () => {
        const rows = new Set([...shut()].map((k) => s.resolvePreviewCell("c", k)).filter((t) => t?.gate).map((t) => t!.rowId));
        return [...rows].flatMap(answersOf).find((a) => !seen.has(a.id));
      };
      for (let answer = nextAnswer(); answer; answer = nextAnswer()) {
        seen.add(answer.id);
        const before = shut();
        answer.give();
        await settle();
        const now = shut();
        const opened = typed.filter(({ k }) => before.has(k) && !now.has(k));
        if (!opened.length) continue;
        // The answer of the same row that shuts them again.
        let closing: Answer | undefined;
        for (const other of answersOf(answer.row)) {
          if (other.id === answer.id) continue;
          answer.give();
          await settle();
          other.give();
          await settle();
          const after = shut();
          if (opened.every(({ k }) => after.has(k))) {
            closing = other;
            break;
          }
        }
        if (!closing) continue;
        const todo = s.todo().map((row) => row.id);
        for (const quick of [true, false]) {
          answer.give();
          await settle();
          for (const { k, text } of opened) {
            s.focus(k);
            s.edit(k, text);
          }
          if (!quick) await settle();
          closing.give();
          await settle();
          const kept = opened.filter(({ k }) => /\b(entries|specified) only\b/.test(s.boxMessageOf(k)));
          for (const { k } of kept) asked.add(k);
          if (kept.length) break;
          const held = opened.map(({ k }) => s.valueOf(k));
          // The boxes leave the page with the keys in them.
          for (const { k, text } of opened) {
            s.edit(k, text);
            s.blur(k);
          }
          await settle();
          const how = `${closing.id}, ${quick ? "typed just before" : "typed long before"}`;
          for (const { k } of opened) expect([how, k, s.boxMessageOf(k), s.refusalOf(k)]).toEqual([how, k, "", ""]);
          expect([how, ...opened.map(({ k }) => s.valueOf(k))]).toEqual([how, ...held]);
          expect([how, ...s.todo().map((row) => row.id)]).toEqual([how, ...todo]);
          tried.boxes += opened.length;
          tried.forms.add(form.c);
        }
        answer.give();
        await settle();
      }
    } finally {
      s.dispose();
    }
  }, 300_000);
}

test("boxes were opened and shut on most forms that have them", () => {
  expect([tried.boxes > 150, tried.forms.size > 20]).toEqual([true, true]);
  expect([...asked].sort()).toEqual(["frm1601c:txtTax28", "frm1606:j_id393_7", "frm1606:txtOthers20"]);
});
