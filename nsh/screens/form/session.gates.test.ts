// Form guide on every form: every printed box with an editor field leads somewhere on the page. A field the page draws
// leads to itself (locked and computed ones too); a field another answer keeps shut leads to that answer, with a hint
// that names what opens it; a box of a schedule row not added yet leads to the schedule's Add row.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { FormSession } from "./session";

warmForms();

test("every printed box of every form with an editor field leads to it, its gate, or its schedule's Add row", async () => {
  createDemoTaxpayer();
  let gated = 0;
  let unadded = 0;
  let fields = 0;
  for (const form of bir.screen_forms_index()) {
    const s = new FormSession({ tin: DEMO.tin, formCode: form.c, year: 2025, period: form.freq === "Annual" ? 0 : 1, mode: "return" });
    try {
      expect(await s.open()).toBe(null);
      await s.idle();
      const schema = s.schema!;
      // Every box the page knows (fields and schedule cells), and every printed key a join names.
      const keys = new Set<string>(Object.keys(schema.print_keys ?? {}));
      for (const part of schema.parts) {
        for (const it of part.items) {
          for (const f of it.f ?? []) keys.add(f.k);
          for (const row of it.keys ?? []) for (const k of row) keys.add(k);
        }
      }
      for (const key of keys) {
        const joined = Boolean(schema.print_keys?.[key]);
        if (!joined && !s.itemIdForKey(key)) continue;
        const target = s.resolvePreviewCell("c", key);
        // A join whose `when` holds for no field now (1600WP's WB lines before a row picks that code) leads nowhere.
        if (joined && !target) continue;
        const where = `${form.c} ${key}`;
        expect([where, target !== null]).toEqual([where, true]);
        expect([where, s.row(target!.rowId)().hidden]).toEqual([where, false]);
        if (target!.gate) {
          expect([where, target!.gate.hint.length > 0]).toEqual([where, true]);
          gated++;
        } else if (target!.focusKey?.startsWith("add-row:")) {
          expect([where, target!.focusKey]).toEqual([where, `add-row:${target!.rowId}`]);
          unadded++;
        } else {
          fields++;
        }
      }
    } finally {
      s.dispose();
    }
  }
  expect(gated).toBeGreaterThan(50);
  expect(unadded).toBeGreaterThan(100);
  expect(fields).toBeGreaterThan(1000);
}, 600_000);
