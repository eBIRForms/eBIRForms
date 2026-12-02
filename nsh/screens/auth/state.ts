// The state of the client sign-in screen. The frame's session is shell/app.ts; this screen changes it only through
// app.startSession. Owner sign-in, owner recovery and first-run setup are the account-room lock/migration surfaces, never this page.
import { batch, signal } from "nsh";
import { errorText } from "../../lib/errors";
import { app, store, type Session } from "../../shell";
import { dismissWaitingNotice } from "../settings/cloud";
import { deviceCopy } from "../../ui/look";
import { pinLengthError, signInTarget, wrongPin } from "./logic";

const tin = signal("");
const error = signal<string | null>(null);
const tpPin = signal("");

function clearPin(): void {
  tpPin.set("");
}

function fail(message: string): void {
  batch(() => {
    error.set(message);
    clearPin();
  });
}

/** Signed in: the frame takes over; the screen is left clean for the next lock. */
function begin(session: Session): boolean {
  if (!app.startSession(session, session.kind === "taxpayer")) {
    error.set(null);
    clearPin();
    return false;
  }
  batch(() => {
    error.set(null);
    tin.set("");
    clearPin();
  });
  return true;
}

/** The switch's live host value, read at the decision itself. False when it cannot be read: client sign-in fails closed. */
function clientHandoffNow(): boolean {
  try {
    return store.call("client_handoff_state").enabled;
  } catch {
    return false;
  }
}

/** TIN plus that taxpayer's own PIN. */
function submitSignIn(): void {
  dismissWaitingNotice();
  const t = signInTarget(tin());
  if ("error" in t) return fail(t.error);
  if (!clientHandoffNow()) return fail("Client sign-in is off.");
  const short = pinLengthError(tpPin());
  if (short) return fail(short);
  let ok = false;
  try {
    ok = store.call("sign_in_taxpayer_pin", t.root, tpPin());
  } catch (e) {
    const message = errorText(e);
    if (message.startsWith("No taxpayer with TIN ")) {
      return fail(deviceCopy("No taxpayer has that TIN on this computer."));
    }
    return fail(message);
  }
  if (!ok) {
    let none = false;
    try {
      const c = store.taxpayerCreds(t.root);
      none = !c.has_pin;
    } catch {
      // A client scope being replaced cannot read another taxpayer's credential bit; the wrong-code answer is enough.
    }
    return fail(wrongPin(none));
  }
  begin({ kind: "taxpayer", root: t.root });
}

/** No code guards this legacy database, so there is nothing to sign in with: the owner is at the keyboard. */
function openWithoutSignIn(): void {
  if (app.adminCodeNow() !== false) return;
  begin({ kind: "open" });
}

/** Dev-start steps still meaningful here: "lock", "tin=<root>" and "signin=<root>:<pin>". Removed legacy keys are ignored. */
function accessStep(key: string, value: string): void {
  const [a, b = ""] = value.split(":");
  if (key === "lock") return app.lockApp();
  if (key === "tin") return tin.set(a);
  if (key === "signin") {
    tin.set(a);
    tpPin.set(b);
    return submitSignIn();
  }
}
app.setAccessSteps(accessStep);

const ro = <T,>(s: () => T) => () => s();

export const auth = {
  tin: ro(tin),
  error: ro(error),
  tpPin: ro(tpPin),
  setTin(digits: string): void {
    batch(() => {
      tin.set(digits.slice(0, 9));
      error.set(null);
    });
  },
  setTpPin: (v: string) => tpPin.set(v),
  submitSignIn,
  openWithoutSignIn,
  accessStep,
};
