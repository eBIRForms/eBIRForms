// Settings > Account > Security (old security.js SecurityActions): the signed-in account's own PIN and authenticator, and the
// admin's recovery key. Whose codes these are follows the session: a taxpayer edits its own (one PIN and one authenticator per
// taxpayer, shared by every branch); the admin edits the admin codes, which in "Just me" mode are the owner taxpayer's own and
// on a help desk belong to the reserved admin account. The host refuses a change that would leave a help desk's admin with no
// way in. Half-typed codes and a recovery key on screen live here and are forgotten when Settings is left (leave()).
import { signal } from "nsh";
import { errorText } from "../../lib/errors";
import { app, go, store, toast } from "../../shell";
import { bir, type OwnerBiometricState } from "../../bir";
import { withSystemProof } from "../auth/biometricFlow";

const pin = signal("");
const totpCode = signal("");
const totpSecret = signal<string | null>(null);
const recoveryKey = signal<string | null>(null);
const ownerPin = signal("");
const ownerPinAsked = signal<"on" | "off" | null>(null);
const clientPin = signal("");
const clientOwnerPin = signal("");
const clientPinAsked = signal<"write" | "remove" | null>(null);
const clientPinBusy = signal(false);
const biometric = signal<OwnerBiometricState | null>(null);
const biometricBusy = signal(false);
let biometricAsked = false;

/** Whose codes Settings edits, and what they already have. */
export type SecurityTarget = { admin: true; has_pin: boolean; has_totp: boolean } | { admin: false; root: string; has_pin: boolean; has_totp: boolean };

/** The account whose codes Settings edits: the admin, or the signed-in taxpayer. */
export function securityTarget(): SecurityTarget {
  if (app.isAdmin()) {
    const a = app.authState();
    return { admin: true, has_pin: Boolean(a.has_admin_pin), has_totp: Boolean(a.has_admin_totp) };
  }
  const s = app.session();
  const root = s.kind === "taxpayer" ? s.root : "";
  const creds = store.taxpayerCreds(root);
  return { admin: false, root, has_pin: Boolean(creds.has_pin), has_totp: Boolean(creds.has_totp) };
}

/** What the Security card shows of the typing, read-only. */
export const security = {
  pin: (): string => pin(),
  setPin: (v: string): void => pin.set(v),
  totpCode: (): string => totpCode(),
  setTotpCode: (v: string): void => totpCode.set(v),
  /** The authenticator key being added (until it is confirmed or cancelled), or null. */
  totpSecret: (): string | null => totpSecret(),
  /** A recovery key just made: shown until Settings is left, never again. */
  recoveryKey: (): string | null => recoveryKey(),
  /** The owner PIN typed only to turn client handoff off; never kept after an attempt. */
  ownerPin: (): string => ownerPin(),
  setOwnerPin: (v: string): void => ownerPin.set(v),
  /** Whether the card is asking for that PIN. */
  ownerPinAsked: (): "on" | "off" | null => ownerPinAsked(),
  /** The client PIN typed in the selected profile's row; never kept after an attempt. */
  clientPin: (): string => clientPin(),
  setClientPin: (v: string): void => clientPin.set(v),
  /** The owner PIN typed for that row's fresh owner check; never kept after an attempt. */
  clientOwnerPin: (): string => clientOwnerPin(),
  setClientOwnerPin: (v: string): void => clientOwnerPin.set(v),
  /** Whether that row is asking for the owner PIN, and for which change. */
  clientPinAsked: (): "write" | "remove" | null => clientPinAsked(),
  clientPinBusy: (): boolean => clientPinBusy(),
};

/** The device biometric switch Settings shows, or null while unavailable/unknown (fail closed: nothing shows). */
export function biometricSecurity(): OwnerBiometricState | null {
  return biometric();
}

export function biometricSecurityBusy(): boolean {
  return biometricBusy();
}

/** Read the offer once per Settings visit. No room, no PIN or no biometric simply leaves the row hidden. */
export function loadBiometricSecurity(): void {
  if (biometricAsked) return;
  biometricAsked = true;
  void bir.owner_biometric_state()
    .then((state) => biometric.set(state.kind === "none" ? null : state))
    .catch(() => biometric.set(null));
}

/** The Settings switch. Enabling asks the OS first inside the host; a refusal leaves the switch off. */
export function setBiometricSecurity(enabled: boolean): void {
  if (biometricBusy()) return;
  biometricBusy.set(true);
  void (enabled ? withSystemProof(() => bir.set_owner_biometrics(enabled)) : bir.set_owner_biometrics(enabled))
    .then((answer) => {
      biometric.set(answer.kind === "none" ? null : answer);
      toast(answer.enabled ? "Biometric unlock is on." : enabled ? "Biometric unlock was not turned on." : "Biometric unlock is off.", "lock");
    })
    .catch(fail)
    .finally(() => biometricBusy.set(false));
}

export function leaveSecurity(): void {
  pin.set("");
  totpCode.set("");
  totpSecret.set(null);
  recoveryKey.set(null);
  ownerPin.set("");
  ownerPinAsked.set(null);
  clientPin.set("");
  clientOwnerPin.set("");
  clientPinAsked.set(null);
  clientPinBusy.set(false);
  biometric.set(null);
  biometricAsked = false;
}
// Nor does it outlive the session (a lock, a sign-out or another taxpayer signing in): the next person never sees a half-typed code.
app.onSessionChange(leaveSecurity);

function fail(error: unknown): void {
  toast(errorText(error), "triangle-alert");
}

/** The device switch that offers client sign-in. False on a read failure: the safe side is no client door. */
export function clientHandoffEnabled(): boolean {
  return store.read("client_handoff", () => store.call("client_handoff_state").enabled, false);
}

/** Start turning the switch either way. The owner PIN is package A's account PIN; this package only uses its verify interface. */
export function askClientHandoffOn(): void {
  ownerPin.set("");
  ownerPinAsked.set("on");
}

export function askClientHandoffOff(): void {
  ownerPin.set("");
  ownerPinAsked.set("off");
}

export function cancelClientHandoffOff(): void {
  ownerPin.set("");
  ownerPinAsked.set(null);
}

/** Check the owner PIN through package A's interface, then write the switch. A failure leaves the switch as it was. */
export async function turnClientHandoffWithOwnerPin(): Promise<void> {
  const typed = ownerPin();
  const action = ownerPinAsked();
  ownerPin.set("");
  if (typed.length !== 4) return void toast("Type all 4 digits of the owner's PIN first.", "lock");
  try {
    if (!(await store.writeAsync("verify_owner_pin", typed))) {
      toast("Wrong PIN.", "lock");
      return;
    }
    store.write("set_client_handoff", action === "on");
    ownerPinAsked.set(null);
  } catch (error) {
    fail(error);
  }
}

/** Ask for the fresh owner PIN before writing the selected profile's client PIN. */
export function askClientPinWrite(): void {
  if (clientPin().length !== 4) return void toast("Type all 4 digits of the client PIN first.", "lock");
  clientOwnerPin.set("");
  clientPinAsked.set("write");
}

export function askClientPinRemove(): void {
  clientOwnerPin.set("");
  clientPinAsked.set("remove");
}

export function cancelClientPinWrite(): void {
  clientPin.set("");
  clientOwnerPin.set("");
  clientPinAsked.set(null);
}

/** Write the selected profile's client PIN in the same host call that checks the owner PIN. */
export async function confirmClientPinWrite(tin: string): Promise<void> {
  const action = clientPinAsked();
  if (!action || clientPinBusy()) return;
  const typedOwner = clientOwnerPin();
  const typedClient = clientPin();
  clientOwnerPin.set("");
  if (typedOwner.length !== 4) return void toast("Type all 4 digits of the owner's PIN first.", "lock");
  if (action !== "remove" && typedClient.length !== 4) {
    clientPinAsked.set(null);
    return void toast("Type all 4 digits of the client PIN first.", "lock");
  }
  clientPin.set("");
  clientPinBusy.set(true);
  try {
    const written = await store.writeAsync("set_client_pin", tin, action === "remove" ? null : typedClient, typedOwner);
    if (!written) {
      clientPinAsked.set(null);
      toast("Wrong PIN.", "lock");
      return;
    }
    clientPinAsked.set(null);
    toast(action === "remove" ? "Client PIN removed." : "Client PIN saved.", "lock");
  } catch (error) {
    fail(error);
  } finally {
    clientPinBusy.set(false);
  }
}

function makeRecoveryKey(): void {
  recoveryKey.set(store.write("create_recovery_key").recovery_key);
}

/**
 * The admin's first code was just set. Nobody signed in until now (no code existed), so the person at the keyboard becomes
 * the signed-in admin, and gets a recovery key if there is none yet. The frame's session seam is startSession, which also
 * starts from Home: Settings is opened again on the Account section, then the key is made (so it is shown on that page).
 */
async function afterAdminCode(): Promise<void> {
  if (app.session().kind === "open") {
    app.startSession({ kind: "admin" });
    go("settings", { section: "account" });
    await app.settled();
  }
  if (!app.authState().has_recovery_key) makeRecoveryKey();
}

export function setPin(): void {
  const typed = pin();
  if (typed.length !== 4) return void toast("Type all 4 digits of the new PIN first.", "lock");
  const t = securityTarget();
  try {
    if (t.admin) store.write("set_admin_pin", typed);
    else store.write("set_taxpayer_pin", t.root, typed);
    pin.set("");
    if (t.admin) afterAdminCode().catch(fail);
    toast(t.has_pin ? "PIN changed." : "PIN saved. Sign-in asks for it from now on.", "lock");
  } catch (error) {
    fail(error);
  }
}

export function clearPin(): void {
  const t = securityTarget();
  try {
    if (t.admin) store.write("set_admin_pin", null);
    else store.write("set_taxpayer_pin", t.root, null);
    toast("PIN removed.", "lock");
  } catch (error) {
    fail(error);
  }
}

/** Makes a key for the authenticator app; the code it shows confirms it. */
export function startTotp(): void {
  const t = securityTarget();
  const who = t.admin ? (app.isHelpdesk() ? "admin" : app.taxpayer()?.tin_display || "admin") : app.taxpayer()?.tin_display || t.root;
  try {
    totpSecret.set(store.call("generate_totp_secret", `Buwiz Forms ${who}`).secret);
    totpCode.set("");
  } catch (error) {
    fail(error);
  }
}

export function confirmTotp(): void {
  const t = securityTarget();
  const secret = totpSecret();
  if (!secret) return;
  try {
    if (t.admin) store.write("set_admin_totp", secret, totpCode());
    else store.write("set_taxpayer_totp", t.root, secret, totpCode());
    totpSecret.set(null);
    totpCode.set("");
    if (t.admin) afterAdminCode().catch(fail);
    toast("Authenticator added.", "lock");
  } catch (error) {
    fail(error);
  }
}

export function cancelTotp(): void {
  totpSecret.set(null);
  totpCode.set("");
}

export function clearTotp(): void {
  const t = securityTarget();
  try {
    if (t.admin) store.write("set_admin_totp", null);
    else store.write("set_taxpayer_totp", t.root, null);
    toast("Authenticator removed.", "lock");
  } catch (error) {
    fail(error);
  }
}

/** A new recovery key; the old one stops working. */
export function newRecoveryKey(): void {
  try {
    makeRecoveryKey();
  } catch (error) {
    fail(error);
  }
}
