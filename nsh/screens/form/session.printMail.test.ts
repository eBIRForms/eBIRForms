// The receipt page of a confirmed return is made from the BIR's email. While that email is not on this device, Print reads it from the Buwiz
// account first. The return prints whatever becomes of that read, and only once.
import { expect, test } from "nsh/test";
import { bir, type AccountConfirmationRow } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { Print } from "../print/native";
import { FormSession } from "./session";

// The first form call of a process builds every form's schema; a test's JS call has 2 s on the headless runner, a file's load 10 s.
warmForms();

const RECEIPT = 7;
const EMAIL: AccountConfirmationRow = {
  id: "email-1", tin: DEMO.tinDisplay, file_name: null, form_type: "2551Qv2018", period: "122025Q1", bir_received_at: 1_744_250_400, received_at: 1_744_250_430,
  stored_at: 1_744_250_431, size_bytes: 600, sent_through_share: false, match_state: "matched", receipt_id: RECEIPT, raw_fetched: false,
};
const NO_RECEIPT_PAGE = "This print has no receipt page: the BIR's email could not be downloaded. Print again later.";

/** The parts of the session's state that make a return a confirmed one, and its timer. */
interface Inner {
  st: { draft: Record<string, unknown>; editable: boolean; confirmedAt: string | null; accountConfirmation: AccountConfirmationRow | null };
  later(ms: number, fn: () => void): unknown;
}

/** A confirmed return on the page, with the host's print and email doors stood in for. */
async function confirmed(clientSignIn = false) {
  createDemoTaxpayer();
  const toasts: string[] = [];
  const s = new FormSession(
    { tin: DEMO.tin, formCode: "2551Q", year: 2025, period: 1, mode: "return" },
    { toast: (message) => void toasts.push(message), clientSignIn: () => clientSignIn },
  );
  expect(await s.open()).toBe(null);
  await s.idle();
  const inner = s as unknown as Inner;
  Object.assign(inner.st, { editable: false, confirmedAt: "2025-04-10T10:00:00", accountConfirmation: EMAIL, draft: { ...inner.st.draft, receipt_id: RECEIPT } });

  const native = Print as unknown as { previewsNatively: () => boolean };
  const door = bir as unknown as Record<"screen_form_print" | "fetch_account_confirmation", (...args: never[]) => unknown>;
  const real = { native: native.previewsNatively, print: door.screen_form_print, read: door.fetch_account_confirmation };
  const w = { s, inner, toasts, prints: 0, reads: [] as string[], arrives: () => {}, fails: () => {} };
  native.previewsNatively = () => true;
  door.screen_form_print = () => {
    w.prints += 1;
    return { render_key: "print-mail", preview_key: "print-mail" };
  };
  door.fetch_account_confirmation = (id: string) => {
    w.reads.push(id);
    return new Promise((resolve, reject) => {
      w.arrives = () => resolve({ ready: true });
      w.fails = () => reject(new Error("The original email could not be downloaded yet. Try again later."));
    });
  };
  const done = () => {
    s.dispose();
    native.previewsNatively = real.native;
    door.screen_form_print = real.print;
    door.fetch_account_confirmation = real.read;
  };
  return { w, done };
}

const pause = (ms: number) => new Promise<void>((over) => setTimeout(over, ms));

test("the email is read first, once, and the return prints when it is here", async () => {
  const { w, done } = await confirmed();
  try {
    w.s.print();
    // Another press while it waits is the same print.
    w.s.print();
    expect(w.prints).toBe(0);
    w.arrives();
    await pause(20);
    expect(w.prints).toBe(1);
    expect(w.toasts).not.toContain(NO_RECEIPT_PAGE);
    // From now on the email is on this device.
    w.s.print();
    expect(w.prints).toBe(2);
    expect(w.reads).toEqual(["email-1"]);
  } finally {
    done();
  }
});

for (const end of ["is refused", "never ends"] as const) {
  test(`a read that ${end}: the return prints once, and the page says that the receipt page is missing`, async () => {
    const { w, done } = await confirmed();
    try {
      const later = w.inner.later.bind(w.s);
      w.inner.later = (ms, fn) => later(Math.min(ms, 30), fn);
      w.s.print();
      if (end === "is refused") w.fails();
      await pause(200);
      expect(w.prints).toBe(1);
      expect(w.toasts).toContain(NO_RECEIPT_PAGE);
    } finally {
      done();
    }
  });
}

test("a print that needs no email opens at once and reads nothing", async () => {
  for (const [why, state] of [
    ["the email is on this device", { accountConfirmation: { ...EMAIL, raw_fetched: true } }],
    ["no confirmation from the Buwiz account", { accountConfirmation: null }],
    ["the BIR's time was missing", { accountConfirmation: { ...EMAIL, match_state: "missing_time" as const, receipt_id: null } }],
    ["the confirmation is of the original this return amends", { accountConfirmation: { ...EMAIL, receipt_id: RECEIPT + 1 } }],
    ["not confirmed", { confirmedAt: null }],
    ["a client's sign-in", {}],
  ] as const) {
    const { w, done } = await confirmed(why === "a client's sign-in");
    try {
      Object.assign(w.inner.st, state);
      w.s.print();
      expect(`${why}: ${w.prints} print, ${w.reads.length} reads`).toBe(`${why}: 1 print, 0 reads`);
    } finally {
      done();
    }
  }
});

test("a page that is left while the email is read prints nothing", async () => {
  const { w, done } = await confirmed();
  try {
    w.s.print();
    w.s.dispose();
    w.arrives();
    await pause(20);
    expect(w.prints).toBe(0);
  } finally {
    done();
  }
});
