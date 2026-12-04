// The owner-PIN lock page as a component. Every decision and action is the injected LockInterface; nothing here is
// the app's real lock.
import { cleanup, effect, signal, View } from "nsh";
import { Dialog, PinCells, Text } from "../../ui";
import { ErrorLine, Labelled, OpenPage, PageButton, PageHeading, SoftLine, TextLink } from "./parts";
import { maskAccount, type LockInterface } from "./lockInterface";

const BIOMETRIC_LABEL = {
  face_id: "Unlock with Face ID",
  touch_id: "Unlock with Touch ID",
  windows_hello: "Unlock with Windows Hello",
} as const;

function clock(secs: number): string {
  return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
}

export function LockPage(props: { face: LockInterface; automatic?: boolean }) {
  const state = signal(props.face.lockState());
  const pin = signal("");
  const wrong = signal(false);
  const clientEnded = signal(false);
  const readRetry = signal(false);
  const forgotNote = signal(false);
  const signOutAsk = signal(false);
  const reread = () => state.set(props.face.lockState());
  let automaticAsked = false;
  effect(() => {
    const next = props.face.lockState();
    state.set(next);
    // Windows Hello asks once by itself; Face ID and Touch ID wait for their button. The PIN remains visible as
    // the fallback while the system sheet is up; a cancel changes nothing.
    if (
      !automaticAsked &&
      props.automatic !== false &&
      (props.face.biometricKind?.() ?? next.biometric) === "windows_hello" &&
      next.has_pin &&
      !next.unlocked &&
      !next.store_lost &&
      next.wait_secs <= 0
    ) {
      automaticAsked = true;
      setTimeout(props.face.biometric, 0);
    }
  });
  const timer = setInterval(() => {
    if (state().wait_secs > 0) reread();
  }, 1000);
  cleanup(() => {
    clearInterval(timer);
    pin.set("");
  });

  const verify = (typed: string) => {
    const call = state().needs_totp && !state().totp_proven ? props.face.verifyTotp(typed) : props.face.verify(typed);
    void Promise.resolve(call).then((result) => {
      pin.set("");
      wrong.set(result.kind === "wrong");
      clientEnded.set(result.kind === "client-ended");
      readRetry.set(result.kind === "retry");
      if (result.kind === "wait") {
        state.set({ ...state(), wait_secs: result.secs });
      } else if (result.kind === "lost") {
        state.set({ ...state(), store_lost: true, wait_secs: 0 });
      }
      reread();
    });
  };
  const biometric = () => props.face.biometricKind?.() ?? state().biometric;
  const forgot = () => {
    void Promise.resolve(props.face.forgot())
      .then((verified) => forgotNote.set(!verified))
      .catch(() => forgotNote.set(true));
  };
  const signOutPressed = () => {
    if (state().returns_waiting > 0) signOutAsk.set(true);
    else void props.face.signOut();
  };
  const signOutNow = () => {
    signOutAsk.set(false);
    void props.face.signOut();
  };
  return (
    <OpenPage testID="owner-lock-page">
      <PageHeading testID="owner-lock-heading">Unlock eBIRForms</PageHeading>
      <SoftLine testID="owner-lock-account">{maskAccount(state().account_masked)}</SoftLine>
      <If when={state().store_lost} else={
        <>
          <If when={state().wait_secs > 0} else={
            <Labelled label={state().needs_totp && !state().totp_proven ? "Authenticator code" : "PIN"}>
              <PinCells testID="owner-lock-pin" label={state().needs_totp && !state().totp_proven ? "Authenticator code" : "PIN"} length={state().needs_totp && !state().totp_proven ? 6 : 4} masked value={pin()} onChange={(v) => { pin.set(v); wrong.set(false); }} onComplete={verify} error={wrong()} />
            </Labelled>
          }>
            <Text variant="emph" tone="danger" class="text-center" testID="owner-lock-wait">Try again in {clock(state().wait_secs)}</Text>
          </If>
          <If when={wrong()}>
            <ErrorLine message={state().needs_totp && !state().totp_proven ? "Wrong PIN or code." : "Wrong PIN."} testID="owner-lock-error" />
          </If>
          <If when={clientEnded()}>
            <Text variant="meta" tone="fg2" class="text-center" testID="owner-lock-client-ended">{state().needs_totp && !state().totp_proven ? "Client sign-in ended. Enter your authenticator code, then the owner PIN, to unlock." : "Client sign-in ended. Enter the owner PIN again to unlock."}</Text>
          </If>
          <If when={readRetry()}>
            <Text variant="meta" tone="fg2" class="text-center" testID="owner-lock-read-retry">The lock could not be read just then. Try again.</Text>
          </If>
          <If when={biometric() !== "none"}>
            <PageButton testID="lock-biometric" label={BIOMETRIC_LABEL[biometric() as keyof typeof BIOMETRIC_LABEL]} icon="lock" onPress={props.face.biometric} />
          </If>
        </>
      }>
        <Text variant="body" tone="danger" class="text-center" testID="owner-lock-lost">This device's lock can't be read. Sign out and sign in again, or write to support@buwiz.com.</Text>
      </If>
      <View class="items-center gap-1">
        <TextLink testID="lock-forgot" label="Forgot PIN?" onPress={forgot} />
        <If when={forgotNote()}>
          <Text variant="meta" tone="fg2" class="text-center" testID="lock-forgot-note">PIN reset is not available yet. Try again later.</Text>
        </If>
        <TextLink testID="lock-sign-out" label="Not you? Sign out" onPress={signOutPressed} />
        <If when={state().client_sign_in && !state().store_lost}>
          <TextLink testID="lock-client-sign-in" label="Client sign-in" onPress={props.face.clientSignIn} />
        </If>
      </View>
      <Dialog testID="lock-sign-out-ask" width={420} open={signOutAsk()} onOpenChange={(open) => !open && signOutAsk.set(false)}>
        <View class="gap-4 p-5">
          <Text variant="title" testID="lock-sign-out-ask-title">Sign out?</Text>
          <Text tone="fg2" testID="lock-sign-out-ask-count">{state().returns_waiting === 1 ? "1 return is still waiting to be sent." : `${state().returns_waiting} returns are still waiting to be sent.`}</Text>
          <View class="flex-row justify-end gap-2">
            <PageButton testID="lock-sign-out-cancel" label="Cancel" onPress={() => signOutAsk.set(false)} />
            <PageButton testID="lock-sign-out-confirm" label="Sign out" onPress={signOutNow} />
          </View>
        </View>
      </Dialog>
    </OpenPage>
  );
}
