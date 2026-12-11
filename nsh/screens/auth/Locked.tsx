// What stands in front of the frame (old main.js paint): the Buwiz account gate while the process is locked; first launch
// while the database has no access mode (and the help desk's recovery key until it was written down); the sign-in screen
// while appLocked. Shell.tsx's LockedFrame draws it under the bare title bar.
import { View } from "nsh";
import { app } from "../../shell";
import { AccessError } from "./AccessError";
import { LockPage } from "./LockPage";
import { BiometricOffer } from "./BiometricOffer";
import { SetPinPage } from "./SetPinPage";
import { FirstPinProofPage } from "./FirstPinProofPage";
import { migrationPage, MigrationPages } from "./migration";
import { AccountGate } from "./Gate";
import { Setup, SoloTaxpayer } from "./Setup";
import { SignIn } from "./SignIn";
import { WelcomeNote } from "./welcome";

/** True while first launch (or its recovery key, or the PIN page returned to from it) is in front. */
const setupShows = () =>
  app.needsSetup() || app.setup().step === "helpdesk-key" || app.setup().pending === "helpdesk";

/**
 * "Just me" is half done: first launch chose it and the first taxpayer is not typed yet. It stands in front whatever the
 * access mode says (a refresh or a restart in the middle can leave the mode set already), but never over the sign-in
 * screen: an app locked by an admin code asks for the code first.
 */
const soloPending = () => app.setup().pending === "solo" && (setupShows() || !app.appLocked());

/** An unproven owner gate owns the locked column: nothing under it may stay readable or clickable. */
const ownerGateCoversColumn = () => app.ownerLockApplies() && !app.ownerProven() && !app.clientSignOutBehindOwnerLock();
/** Older data has one exception: with no owner PIN yet, its page is the upgrade flow itself. A real lock or a client page gate covers it. */
const migrationCovered = () => ownerGateCoversColumn() && (app.ownerGate() === "locked" || app.clientSignInEntry());
const migrationVisible = () => migrationPage() !== null && !migrationCovered();
const columnCovered = () => ownerGateCoversColumn();

export function LockedScreen() {
  return (
    <View testID="locked-screen" class="min-h-0 flex-1">
      {/* After the first sign-in, when a page before the app comes first (first-run setup, the PIN sign-in). */}
      <WelcomeNote centred when={() => !app.cloudLocked() && !app.chromeVisible()} />
      <If when={migrationVisible()}>
        <MigrationPages />
      </If>
      <If when={!migrationVisible() && app.cloudLocked()}>
        <AccountGate />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && app.ownerGate() === "prove"}>
        <FirstPinProofPage face={app.ownerLockFace} />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && app.ownerGate() === "set"}>
        <SetPinPage face={app.ownerLockFace} />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && app.ownerGate() === "offer" && app.biometricOffer() !== null}>
        <BiometricOffer kind={app.biometricOffer() ?? "none"} yes={() => app.answerOwnerBiometricOffer(true)} notNow={() => app.answerOwnerBiometricOffer(false)} />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && app.ownerGate() === "locked" && !app.clientSignOutBehindOwnerLock()}>
        <LockPage face={app.ownerLockFace} />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && app.clientSignInEntry()}>
        <SignIn />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && !columnCovered() && app.accessError() !== null}>
        <AccessError />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && !columnCovered() && app.accessError() === null && soloPending()}>
        <SoloTaxpayer />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && !columnCovered() && app.accessError() === null && setupShows() && app.setup().pending !== "solo"}>
        <Setup />
      </If>
      <If when={!migrationVisible() && !app.cloudLocked() && !columnCovered() && app.accessError() === null && !setupShows() && app.appLocked() && !app.clientSignInEntry()}>
        <SignIn />
      </If>
    </View>
  );
}
