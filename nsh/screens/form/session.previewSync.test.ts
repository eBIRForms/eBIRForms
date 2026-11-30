// #636 review: an edit made within the debounce window of leaving the page must still reach an open print preview —
// the filer prints from that window. finish() applies the edit, but a sync that is only re-armed on the debounced
// timer never fires: dispose clears every timer a tick later. So flushNow and dispose sync the preview synchronously.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { FormSession, type FormTarget } from "./session";

warmForms();

const at = (formCode: string, year: number, period: number): FormTarget => ({ tin: DEMO.tin, formCode, year, period, mode: "return" });
const KEY = "frm2551Qv2018:txt17Specify";

function stubSync() {
  const calls: string[] = [];
  const real = bir.screen_form_preview_sync;
  (bir as { screen_form_preview_sync: unknown }).screen_form_preview_sync = (_code: string, draft: unknown, pending: unknown) => {
    calls.push(JSON.stringify(draft) + "|" + JSON.stringify(pending));
  };
  return { calls, restore: () => ((bir as { screen_form_preview_sync: unknown }).screen_form_preview_sync = real) };
}

async function opened(): Promise<FormSession> {
  createDemoTaxpayer();
  const s = new FormSession(at("2551Q", 2026, 3));
  expect(await s.open()).toBe(null);
  await s.idle();
  // A whitebox stand-in for the print preview being open (deterministic across platforms, where a real
  // print() depends on a second window or a native preview being there).
  (s as unknown as { st: { previewOpen: boolean } }).st.previewOpen = true;
  return s;
}

test("dispose in the same tick as an edit still syncs the open preview with the edit", async () => {
  const s = await opened();
  const stub = stubSync();
  try {
    s.edit(KEY, "xyzzy-dispose");
    s.dispose();
    expect(stub.calls.length).toBeGreaterThan(0);
    expect(stub.calls.some((c) => c.includes("xyzzy-dispose"))).toBe(true);
  } finally {
    stub.restore();
  }
}, 30_000);

test("flushNow right after an edit still syncs the open preview with the edit", async () => {
  const s = await opened();
  const stub = stubSync();
  try {
    s.edit(KEY, "xyzzy-flush");
    await s.flushNow();
    expect(stub.calls.some((c) => c.includes("xyzzy-flush"))).toBe(true);
  } finally {
    stub.restore();
    s.dispose();
  }
}, 30_000);
