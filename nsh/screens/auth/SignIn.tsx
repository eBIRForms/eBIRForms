// Client sign-in: one TIN and that taxpayer's own PIN. Owner unlock, owner recovery, authenticator proof and legacy
// first-run setup live outside this page; this page never offers an admin TIN, a recovery key or a Forgot-PIN override.
import { cleanup, keymap, View } from "nsh";
import { app } from "../../shell";
import { AppButton, DigitCells, PinCells, Text } from "../../ui";
import { signInLine } from "./logic";
import { returnsWaitingNotice } from "../settings/cloud";
import { Actions, AuthCard, ErrorLine, Heading, Labelled } from "./parts";
import { auth } from "./state";

export function SignIn() {
  const failed = () => Boolean(auth.error());
  let focusPin: (() => void) | undefined;
  let pinHasFocus = false;
  let focusTin: (() => void) | undefined;
  cleanup(
    keymap.bind(
      "backspace",
      () => {
        if (pinHasFocus && auth.tpPin() === "") focusTin?.();
      },
      { when: "always", passThrough: true },
    ),
  );
  return (
    <View testID="sign-in" class="min-h-0 flex-1">
      <AuthCard testID="auth-card">
        <Heading title="Sign in" line={signInLine()} testID="auth-title" />
        <If when={returnsWaitingNotice() > 0}>
          <Text variant="meta" tone="fg2" testID="returns-waiting-notice">
            {"Returns are waiting to send on this device. They send when their account signs in again."}
          </Text>
        </If>
        <Labelled label="TIN">
          <DigitCells
            testID="auth-tin"
            label="TIN"
            length={9}
            groups={3}
            value={auth.tin()}
            onChange={auth.setTin}
            onComplete={() => focusPin?.()}
            focusRef={(f) => (focusTin = f)}
          />
        </Labelled>
        <Labelled label="PIN">
          <PinCells
            testID="auth-tp-pin"
            label="PIN"
            length={4}
            masked
            value={auth.tpPin()}
            onChange={auth.setTpPin}
            onComplete={(v) => {
              auth.setTpPin(v);
              auth.submitSignIn();
            }}
            error={failed()}
            focusRef={(f) => (focusPin = f)}
            onFocus={() => (pinHasFocus = true)}
            onBlur={() => (pinHasFocus = false)}
          />
        </Labelled>
        <ErrorLine message={auth.error() ?? app.clientSessionRefusal()} />
        <Actions right={<AppButton testID="auth-submit" label="Sign in" variant="primary" onPress={auth.submitSignIn} />} />
        <If when={!app.adminHasCode()}>
          <View class="items-center">
            <AppButton testID="auth-open" label="Open without signing in" variant="ghost" size="sm" onPress={auth.openWithoutSignIn} />
          </View>
        </If>
      </AuthCard>
    </View>
  );
}
