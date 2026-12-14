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
  const forgotMessage = signal("PIN reset is not available yet. Try again later.");
  const resetOpen = signal(false);
  const resetCode = signal("");
  const resetError = signal(false);
  const resetMessage = signal<string | null>(null);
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
      .then(async (verified) => {
        if (verified) return;
        try {
          const started = await props.face.startReset();
          if (started.kind === "code") {
            forgotNote.set(false);
            resetMessage.set(null);
            resetError.set(false);
            resetCode.set("");
            resetOpen.set(true);
          } else {
            forgotMessage.set(started.message || "PIN reset is not available yet. Try again later.");
            forgotNote.set(true);
          }
        } catch {
          forgotMessage.set("PIN reset is not available yet. Try again later.");
          forgotNote.set(true);
        }
      })
      .catch(() => {
        forgotMessage.set("PIN reset is not available yet. Try again later.");
        forgotNote.set(true);
      });
  };
  const verifyReset = (typed: string) => {
    void Promise.resolve(props.face.verifyReset(typed)).then((result) => {
      resetCode.set("");
      if (result.kind === "verified") {
        resetOpen.set(false);
        resetError.set(false);
        resetMessage.set(null);
        return;
      }
      resetError.set(result.kind === "wrong");
      resetMessage.set(result.message || (result.kind === "expired" ? "That reset code has expired. Ask for a new one." : "PIN reset is not available yet. Try again later."));
    }).catch(() => {
      resetCode.set("");
      resetError.set(false);
      resetMessage.set("PIN reset is not available yet. Try again later.");
    });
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
      <PageHeading testID="owner-lock-heading">Unlock Buwiz Forms</PageHeading>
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
        <If when={resetOpen()}>
          <View class="w-full items-center gap-2" testID="lock-reset-panel">
            <Text variant="meta" tone="fg2" class="text-center" testID="lock-reset-sent">We sent a 6-digit reset code to {maskAccount(state().account_masked)}</Text>
            <PinCells testID="lock-reset-code" label="PIN reset code" length={6} value={resetCode()} onChange={(v) => { resetCode.set(v); resetError.set(false); }} onComplete={verifyReset} error={resetError()} />
            <If when={resetMessage() !== null}>
              <Text variant="meta" tone={resetError() ? "danger" : "fg2"} class="text-center" testID="lock-reset-message">{resetMessage()}</Text>
            </If>
          </View>
        </If>
        <If when={forgotNote()}>
          <Text variant="meta" tone="fg2" class="text-center" testID="lock-forgot-note">{forgotMessage()}</Text>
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
