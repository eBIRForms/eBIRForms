// What stands in front of the frame: the Buwiz account gate while the process is locked; the account-room owner lock;
// legacy database migration; or client sign-in while appLocked. Shell.tsx's LockedFrame draws it under the bare title bar.
import { View } from "nsh";
import { app } from "../../shell";
import { AccessError } from "./AccessError";
import { LockPage } from "./LockPage";
import { BiometricOffer } from "./BiometricOffer";
import { SetPinPage } from "./SetPinPage";
import { migrationPage, MigrationPages } from "./migration";
import { AccountGate } from "./Gate";
import { SignIn } from "./SignIn";
import { WelcomeNote } from "./welcome";

export function LockedScreen() {
  return (
    <View testID="locked-screen" class="min-h-0 flex-1">
      <WelcomeNote centred when={() => !app.cloudLocked() && !app.chromeVisible()} />
      <If when={migrationPage() !== null}>
        <MigrationPages />
      </If>
      <If when={migrationPage() === null && app.cloudLocked()}>
        <AccountGate />
      </If>
      <If when={migrationPage() === null && !app.cloudLocked() && app.ownerGate() === "set"}>
        <SetPinPage face={app.ownerLockFace} />
      </If>
      <If when={migrationPage() === null && !app.cloudLocked() && app.ownerGate() === "offer" && app.biometricOffer() !== null}>
        <BiometricOffer kind={app.biometricOffer() ?? "none"} yes={() => app.answerOwnerBiometricOffer(true)} notNow={() => app.answerOwnerBiometricOffer(false)} />
      </If>
      <If when={migrationPage() === null && !app.cloudLocked() && app.ownerGate() === "locked"}>
        <LockPage face={app.ownerLockFace} />
      </If>
      <If when={migrationPage() === null && !app.cloudLocked() && app.accessError() !== null}>
        <AccessError />
      </If>
      <If when={migrationPage() === null && !app.cloudLocked() && app.accessError() === null && app.ownerGate() === "open" && app.appLocked()}>
        <SignIn />
      </If>
    </View>
  );
}
