// The proof before the first owner PIN after a locked older file moved here. The page offers only the proofs this
// file and device can have; none of them unlocks the filing data, and one successful proof only lets Set PIN open.
import { signal, View } from "nsh";
import { PinCells, Text, TextField } from "../../ui";
import { ErrorLine, Labelled, OpenPage, PageButton, PageHeading, TextLink } from "./parts";
import { maskAccount, type LockInterface } from "./lockInterface";

export function FirstPinProofPage(props: { face: LockInterface }) {
  const state = signal(props.face.lockState());
  const key = signal("");
  const keyWrong = signal(false);
  const resetOpen = signal(false);
  const resetCode = signal("");
  const resetError = signal(false);
  const note = signal<string | null>(null);
  const reread = () => state.set(props.face.lockState());
  const useKey = () => {
    void Promise.resolve(props.face.useRecoveryKey(key())).then((ok) => {
      keyWrong.set(!ok);
      if (ok) key.set("");
      reread();
    });
  };
  const emailProof = () => {
    void Promise.resolve(props.face.startReset()).then((started) => {
      if (started.kind === "code") {
        note.set(null);
        resetError.set(false);
        resetCode.set("");
        resetOpen.set(true);
      } else {
        note.set(started.message || "The email proof is not available right now. If this device is offline, connect it and try again, or sign in again below.");
        resetOpen.set(false);
      }
    });
  };
  const deviceProofFailed = () => note.set("This device’s login did not verify. Use another way below.");
  const deviceProof = () => {
    void Promise.resolve(props.face.forgot())
      .then((verified) => {
        if (!verified) deviceProofFailed();
      })
      .catch(deviceProofFailed);
  };
  const verifyReset = (typed: string) => {
    void Promise.resolve(props.face.verifyReset(typed)).then((result) => {
      resetCode.set("");
      if (result.kind === "verified") {
        resetOpen.set(false);
        resetError.set(false);
        note.set(null);
        return;
      }
      resetError.set(result.kind === "wrong");
      note.set(result.message || (result.kind === "expired" ? "That reset code has expired. Ask for a new one." : "The email proof is not available right now. If this device is offline, connect it and try again, or sign in again below."));
    });
  };
  return (
    <OpenPage testID="first-pin-proof-page">
      <PageHeading testID="first-pin-proof-heading">Prove this older data is yours</PageHeading>
      <Text variant="body" tone="fg2" class="text-center" testID="first-pin-proof-copy">It was locked before it was moved here. Prove it is yours once, then choose this device’s PIN.</Text>
      <If when={state().recovery_key}>
        <Labelled label="Recovery key">
          <TextField testID="first-pin-proof-key" accessibilityLabel="Recovery key" placeholder="XXXX-XXXX-XXXX-XXXX" autoCapitalize="characters" tabular value={key()} onChange={(v) => { key.set(v); keyWrong.set(false); }} onSubmit={useKey} error={keyWrong()} />
        </Labelled>
        <PageButton testID="first-pin-proof-key-submit" label="Use recovery key" onPress={useKey} />
        <If when={keyWrong()}>
          <ErrorLine message="That recovery key does not match." testID="first-pin-proof-key-error" />
        </If>
      </If>
      <If when={props.face.deviceProofAvailable?.() === true}>
        <PageButton testID="first-pin-proof-device" label="Use this device’s login" icon="lock" onPress={deviceProof} />
      </If>
      <View class="items-center gap-1">
        <TextLink testID="first-pin-proof-email" label={`Email a code to ${maskAccount(state().account_masked)}`} onPress={emailProof} />
        <If when={resetOpen()}>
          <View class="w-full items-center gap-2" testID="first-pin-proof-reset-panel">
            <Text variant="meta" tone="fg2" class="text-center" testID="first-pin-proof-reset-sent">We sent a 6-digit code to {maskAccount(state().account_masked)}</Text>
            <PinCells testID="first-pin-proof-reset-code" label="Email code" length={6} value={resetCode()} onChange={(v) => { resetCode.set(v); resetError.set(false); }} onComplete={verifyReset} error={resetError()} />
          </View>
        </If>
        <If when={note() !== null}>
          <Text variant="meta" tone={resetError() ? "danger" : "fg2"} class="text-center" testID="first-pin-proof-note">{note()}</Text>
        </If>
        <TextLink testID="first-pin-proof-sign-in-again" label="Sign in again instead" onPress={() => void props.face.signOut()} />
      </View>
    </OpenPage>
  );
}
