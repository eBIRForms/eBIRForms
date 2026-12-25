// The migration pages (A3a, sign-in look B: OpenPage, PageHeading, PageButton, BackControl, the whole BrandLogo,
// never the emblem alone): what stands between the account gate and the frame while the legacy claim decides —
// Opening/Moving (progress), Could not be moved yet (transient: Try again / Sign out), Moved, not opened
// (support, Sign out), and the offer (Add them to this account / Not now). Could not be moved (permanent) does not
// block the frame: the account opens its empty room, and the note shows on Home once per account, then under
// Settings › Account (migrationNote.tsx). Every control carries a stable test id.
import { signal, View } from "nsh";
import { OsLogin } from "ebirforms/native";
import { bir } from "../../bir";
import { errorText } from "../../lib/errors";
import { app, store, toast } from "../../shell";
import { PinCells, Spinner, Text, TextField } from "../../ui";
import { withSystemProof } from "./biometricFlow";
import { OpenPage, PageButton, PageHeading, SoftLine, TextLink } from "./parts";

/** The migration state the host answered after the last session open or answer (migration_state()). `kind` "none" is no page. */
export interface MigrationPage {
  kind: "none" | "opening" | "moving" | "transient" | "permanent" | "moved_not_opened" | "offered" | "device_store" | "legacy_unlock";
  copySaved: boolean;
  detail: string;
}
const state = signal<MigrationPage>({ kind: "none", copySaved: false, detail: "" });

/** The migration page now up, if one is: the frame waits behind it. Permanent is not a page — the empty room opens. */
export const migrationPage = () => {
  const kind = state().kind;
  return kind === "opening" || kind === "moving" || kind === "transient" || kind === "moved_not_opened" || kind === "offered" || kind === "device_store" || kind === "legacy_unlock" ? state() : null;
};

/** The permanent failure's detail for the Home note and the Settings › Account row, or null. */
export const migrationPermanent = () => (state().kind === "permanent" ? state().detail : null);

let activeSince: number | null = null;
let activeKind: "opening" | "moving" | null = null;
const progress = signal<string | null>(null);
const signOutError = signal<string | null>(null);

/** The one Opening/Moving sentence, or null during its first second. It never flips between the two while the claim runs. */
export const migrationProgress = () => progress();

function noteProgress(kind: MigrationPage["kind"]): void {
  const active = kind === "opening" || kind === "moving";
  if (!active) {
    activeSince = null;
    activeKind = null;
    progress.set(null);
    return;
  }
  if (activeSince === null || activeKind === null) {
    activeSince = Date.now();
    activeKind = kind;
    progress.set(null);
    return;
  }
  if (progress() === null && Date.now() - activeSince >= 1000) {
    progress.set(activeKind === "opening" ? "Opening your account…" : "Moving your returns…");
  }
}

/** Ask the host what the migration state is now (after a session open, a Try again, an offer answer). */
export function rereadMigration(): void {
  try {
    const answer = bir.migration_state() as { kind: MigrationPage["kind"]; copy_saved: boolean; detail: string };
    const kind = answer.kind ?? "none";
    state.set({ kind, copySaved: answer.copy_saved === true, detail: answer.detail ?? "" });
    signOutError.set(null);
    noteProgress(kind);
  } catch {
    state.set({ kind: "none", copySaved: false, detail: "" });
    noteProgress("none");
  }
}

/** The host's sign-out refusal, shown on the migration page that stays up. */
function SignOutErrorLine() {
  return (
    <If when={signOutError() !== null}>
      <Text variant="meta" tone="danger" testID="migration-sign-out-error">{signOutError()}</Text>
    </If>
  );
}

/** Sign out of the migration pages: the real sign-out removes the stored account first, then the gate comes back. */
function signOut(): void {
  signOutError.set(null);
  void (async () => {
    try {
      await bir.cloud_account_sign_out();
      app.lockCloud();
    } catch (error) {
      signOutError.set(errorText(error));
    }
  })();
}

/** Opening/Moving: the progress page while the claim runs (a spinner, no buttons). */
export function MovingPage() {
  const neutral = signal(false);
  setTimeout(() => neutral.set(true), 1000);
  const title = () => migrationProgress() ?? (neutral() ? "Opening your account…" : null);
  return (
    <OpenPage testID="migration-moving">
      <View class="items-center gap-4">
        <If when={title() !== null}>
          <PageHeading testID="migration-moving-title">{title()}</PageHeading>
        </If>
        <Spinner size={20} label="Opening your account…" />
      </View>
    </OpenPage>
  );
}

/** "Could not be moved yet" (transient): Try again / Sign out; the copy line only after step 3 passed. */
export function TransientPage(props: { copySaved: boolean; detail: string }) {
  const busy = signal(false);
  const error = signal<string | null>(null);
  const tryAgain = async () => {
    busy.set(true);
    error.set(null);
    try {
      await bir.migration_try_again();
      rereadMigration();
      await app.watchAccountOpen();
    } catch (e) {
      error.set(errorText(e));
    } finally {
      busy.set(false);
    }
  };
  return (
    <OpenPage testID="migration-transient">
      <View class="items-center gap-3">
        <PageHeading testID="migration-transient-title">Your tax profiles could not be moved to this account yet.</PageHeading>
        <SoftLine testID="migration-transient-copy">
          {props.copySaved
            ? "Nothing was changed: they are still where they were, and a copy is saved in this app's storage."
            : "Nothing was changed: they are still where they were."}
        </SoftLine>
        <If when={props.detail.length > 0}>
          <SoftLine testID="migration-transient-detail" size={12}>{props.detail}</SoftLine>
        </If>
        <If when={error() !== null}>
          <Text variant="meta" tone="danger" testID="migration-transient-error">{error()}</Text>
        </If>
        <SignOutErrorLine />
      </View>
      <View class="w-full gap-2.5">
        <PageButton testID="migration-try-again" label="Try again" busy={busy()} onPress={() => void tryAgain()} />
        <View class="items-center">
          <TextLink testID="migration-transient-sign-out" label="Sign out" onPress={signOut} />
        </View>
      </View>
    </OpenPage>
  );
}


/** The device store cannot be read: its own plain page, support plus Try again. */
export function DeviceStorePage(props: { detail: string }) {
  const busy = signal(false);
  const error = signal<string | null>(null);
  const tryAgain = async () => {
    busy.set(true);
    error.set(null);
    try {
      await bir.migration_try_again();
      rereadMigration();
      await app.watchAccountOpen();
    } catch (e) {
      error.set(errorText(e));
    } finally {
      busy.set(false);
    }
  };
  return (
    <OpenPage testID="migration-device-store">
      <View class="items-center gap-3">
        <PageHeading testID="migration-device-store-title">This device's account store cannot be read.</PageHeading>
        <SoftLine testID="migration-device-store-line">Your tax profiles are still on this device, unchanged. Write to support@buwiz.com.</SoftLine>
        <If when={props.detail.length > 0}>
          <SoftLine testID="migration-device-store-detail" size={12}>{props.detail}</SoftLine>
        </If>
        <If when={error() !== null}>
          <Text variant="meta" tone="danger" testID="migration-device-store-error">{error()}</Text>
        </If>
        <SignOutErrorLine />
      </View>
      <View class="w-full gap-2.5">
        <PageButton testID="migration-device-store-try-again" label="Try again" busy={busy()} onPress={() => void tryAgain()} />
        <View class="items-center">
          <TextLink testID="migration-device-store-sign-out" label="Sign out" onPress={signOut} />
        </View>
      </View>
    </OpenPage>
  );
}

/** "Moved, not opened" (a step-6 failure): support, Sign out. */
export function MovedNotOpenedPage(props: { detail: string }) {
  return (
    <OpenPage testID="migration-moved-not-opened">
      <View class="items-center gap-3">
        <PageHeading testID="migration-moved-title">Your tax profiles were moved, but could not be opened.</PageHeading>
        <SoftLine testID="migration-moved-line">
          They are safe in this account's storage, and a copy is saved. Write to support@buwiz.com.
        </SoftLine>
        <If when={props.detail.length > 0}>
          <SoftLine testID="migration-moved-detail" size={12}>{props.detail}</SoftLine>
        </If>
        <SignOutErrorLine />
      </View>
      <View class="w-full gap-2.5">
        <PageButton testID="migration-moved-sign-out" label="Sign out" onPress={signOut} />
      </View>
    </OpenPage>
  );
}


/** The older-data move's result line: exactly what the import counted as restored, kept or skipped. */
export function moveCountsSentence(input: unknown): string {
  const counts = input as Record<string, unknown>;
  const numberOf = (key: string) => Number(counts[key] ?? 0);
  const restored = numberOf("restored");
  const kept = numberOf("kept");
  const skipped = numberOf("skipped");
  const parts: string[] = [];
  if (restored > 0) parts.push(`Restored ${restored} ${restored === 1 ? "item" : "items"}.`);
  if (kept > 0) parts.push(`Kept ${kept} ${kept === 1 ? "item" : "items"} already in this account.`);
  if (skipped > 0) parts.push(`Skipped ${skipped} ${skipped === 1 ? "item" : "items"}.`);
  return parts.length === 0 ? "Nothing was restored, kept, or skipped." : parts.join(" ");
}

function noteMoveCounts(counts: unknown): void {
  toast(moveCountsSentence(counts), "upload");
}

/** The locked older-data page: the old PIN, authenticator or recovery key opens it; Not mine never touches it. */
export function LegacyUnlockPage() {
  const read = () => {
    try {
      return bir.legacy_unlock_state();
    } catch {
      return { offered: false, pin: false, authenticator: false, recovery_key: false, computer_login: false };
    }
  };
  const state = signal(read());
  const pin = signal("");
  const code = signal("");
  const recovery = signal("");
  const busy = signal(false);
  const error = signal<string | null>(null);
  const wait = signal(0);
  const finish = (result: { kind: "ok" | "wrong" | "wait" | "unavailable"; wait_secs: number }) => {
    if (result.kind === "ok") {
      error.set(null);
      wait.set(0);
      noteMoveCounts(result);
      rereadMigration();
      // The successful legacy credential is the owner proof the host has already bound. It is
      // the old file's administrator proof too, so enter that owner session once the account
      // reload has finished: the reload itself applies the ordinary sign-in lock first.
      void app.ownerPinAccepted().then(() => {
        if (app.ownerGate() === "open") app.startSession({ kind: "admin" });
      });
    } else if (result.kind === "wrong") {
      wait.set(result.wait_secs);
      error.set(result.wait_secs > 0 ? `Too many wrong tries. Try again in ${Math.ceil(result.wait_secs / 60)} minutes.` : "That did not open the older data.");
    } else if (result.kind === "wait") {
      wait.set(result.wait_secs);
      error.set(`Too many wrong tries. Try again in ${Math.ceil(result.wait_secs / 60)} minutes.`);
    } else error.set("The older data could not be checked. Try again.");
  };
  const tryCredential = async (kind: "pin" | "authenticator" | "recovery_key" | "computer_login", secret = "") => {
    if (busy()) return;
    busy.set(true);
    error.set(null);
    try {
      finish(await bir.legacy_unlock_try(kind, secret));
    } catch (e) {
      error.set(errorText(e));
    } finally {
      busy.set(false);
    }
  };
  const computerLogin = async () => {
    busy.set(true);
    error.set(null);
    try {
      const available = await OsLogin.ownerCheck();
      if (available === "none") {
        error.set("This computer cannot confirm its login here. Use the old PIN, authenticator code or recovery key, or contact support.");
        return;
      }
      const proof = await withSystemProof(() => OsLogin.proveOwner("Confirm it is you to open the older data."));
      if (proof === "verified") finish(await bir.legacy_unlock_try("computer_login", ""));
      else if (proof === "locked_out") error.set("The computer login is locked. Use the old PIN, authenticator code or recovery key.");
      else if (proof === "unavailable") error.set("The computer login is not available. Use the old PIN, authenticator code or recovery key.");
    } catch {
      error.set("The computer login is not available. Use the old PIN, authenticator code or recovery key.");
    } finally {
      busy.set(false);
    }
  };
  const notMine = async () => {
    busy.set(true);
    error.set(null);
    try {
      await bir.legacy_unlock_not_mine();
      rereadMigration();
    } catch (e) {
      error.set(errorText(e));
    } finally {
      busy.set(false);
    }
  };
  const notNow = async () => {
    busy.set(true);
    error.set(null);
    try {
      await bir.legacy_unlock_not_now();
      rereadMigration();
    } catch (e) {
      error.set(errorText(e));
    } finally {
      busy.set(false);
    }
  };
  return (
    <OpenPage testID="legacy-unlock">
      <View class="items-center gap-3">
        <PageHeading testID="legacy-unlock-title">This older data is locked.</PageHeading>
        <Text variant="body" tone="fg2" class="text-center">Open it with its old PIN, authenticator code or recovery key. Not now leaves it locked for later; Not mine leaves it exactly where it is.</Text>
        <If when={error() !== null}><Text variant="meta" tone="danger" testID="legacy-unlock-error">{error()}</Text></If>
      </View>
      <View class="w-full gap-4">
        <If when={state().pin}>
          <View class="items-center gap-2">
            <Text variant="meta" tone="fg2">Old PIN</Text>
            <PinCells testID="legacy-unlock-pin" length={4} value={pin()} onChange={(value) => pin.set(value)} onComplete={(typed) => void tryCredential("pin", typed)} masked={true} label="Old PIN" />
          </View>
        </If>
        <If when={state().authenticator}>
          <View class="gap-2">
            <Text variant="meta" tone="fg2">Authenticator code</Text>
            <TextField testID="legacy-unlock-code" value={code()} onChange={(value) => code.set(value)} placeholder="123456" keyboardType="number-pad" maxLength={6} />
            <PageButton testID="legacy-unlock-code-go" label="Use authenticator code" busy={busy()} onPress={() => void tryCredential("authenticator", code())} />
          </View>
        </If>
        <If when={state().recovery_key}>
          <View class="gap-2">
            <Text variant="meta" tone="fg2">Recovery key</Text>
            <TextField testID="legacy-unlock-recovery" value={recovery()} onChange={(value) => recovery.set(value)} placeholder="Recovery key" />
            <PageButton testID="legacy-unlock-recovery-go" label="Use recovery key" busy={busy()} onPress={() => void tryCredential("recovery_key", recovery())} />
          </View>
        </If>
        <If when={state().computer_login}>
          <PageButton testID="legacy-unlock-computer" label="Use this computer's login" busy={busy()} onPress={() => void computerLogin()} />
        </If>
        <If when={!state().computer_login}>
          <Text variant="meta" tone="fg2" class="text-center">If the old lock is not yours or cannot be opened, write to support@buwiz.com.</Text>
        </If>
        <View class="items-center gap-2">
          <TextLink testID="legacy-unlock-not-now" label="Not now" onPress={() => void notNow()} />
          <TextLink testID="legacy-unlock-not-mine" label="Not mine" onPress={() => void notMine()} />
        </View>
      </View>
    </OpenPage>
  );
}

/** The offer (§A.3.6): "Tax profiles from an older version of Buwiz Forms were found on this device."
 *  Add them to this account / No / Not now. */
export function OfferPage() {
  const busy = signal(false);
  const error = signal<string | null>(null);
  const answer = async (answer: "add" | "no" | "not_now") => {
    busy.set(true);
    error.set(null);
    try {
      const counts = await bir.migration_offer_answer(answer);
      if (answer === "add") {
        noteMoveCounts(counts);
        // The import writes inside the already open room behind the shell's back. Drop every cached read
        // before the page can clear, or Home keeps the pre-offer taxpayer list while reading deadlines fresh.
        store.bump();
      }
      rereadMigration();
    } catch (e) {
      error.set(errorText(e));
    } finally {
      busy.set(false);
    }
  };
  return (
    <OpenPage testID="migration-offer">
      <View class="items-center gap-3">
        <PageHeading testID="migration-offer-title">Tax profiles from an older version of Buwiz Forms were found on this device.</PageHeading>
        <Text variant="body" tone="fg2">Choose No only if this isn't yours. The older data stays untouched and won't be offered to this account again; there is no undo.</Text>
        <If when={error() !== null}>
          <Text variant="meta" tone="danger" testID="migration-offer-error">{error()}</Text>
        </If>
      </View>
      <View class="w-full gap-2.5">
        <PageButton testID="migration-offer-add" label="Add them to this account" busy={busy()} onPress={() => void answer("add")} />
        <PageButton testID="migration-offer-no" label="No" busy={busy()} onPress={() => void answer("no")} />
        <View class="items-center">
          <TextLink testID="migration-offer-not-now" label="Not now" onPress={() => void answer("not_now")} />
        </View>
      </View>
    </OpenPage>
  );
}

/** The migration page for the state now up, if one is (LockedScreen draws it before everything else). */
export function MigrationPages() {
  const kind = () => migrationPage()?.kind ?? "none";
  return (
    <>
      <If when={kind() === "opening" || kind() === "moving"}><MovingPage /></If>
      <If when={kind() === "transient"}><TransientPage copySaved={migrationPage()?.copySaved === true} detail={migrationPage()?.detail ?? ""} /></If>
      <If when={kind() === "moved_not_opened"}><MovedNotOpenedPage detail={migrationPage()?.detail ?? ""} /></If>
      <If when={kind() === "device_store"}><DeviceStorePage detail={migrationPage()?.detail ?? ""} /></If>
      <If when={kind() === "legacy_unlock"}><LegacyUnlockPage /></If>
      <If when={kind() === "offered"}><OfferPage /></If>
    </>
  );
}
