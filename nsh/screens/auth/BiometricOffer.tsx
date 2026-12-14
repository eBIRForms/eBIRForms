// The offer after a PIN is set. Its warning is deliberately fixed text: the system prompt and this page never name
// the account, a taxpayer or a TIN, because anyone enrolled on the device can pass them.
import { Text, View } from "nsh";
import { OpenPage, PageButton, PageHeading } from "./parts";
import type { BiometricKind } from "./lockInterface";

export const BIOMETRIC_OFFER_WARNING = "Anyone whose face or fingerprint is set up on this device can unlock Buwiz Forms.";

export function BiometricOffer(props: {
  kind: BiometricKind;
  busy?: boolean;
  yes: () => void;
  notNow: () => void;
}) {
  const label = () =>
    props.kind === "face_id"
      ? "Use Face ID"
      : props.kind === "touch_id"
        ? "Use Touch ID"
        : props.kind === "windows_hello"
          ? "Use Windows Hello"
          : "Yes";
  return (
    <OpenPage testID="biometric-offer-page">
      <PageHeading testID="biometric-offer-heading">Unlock faster next time</PageHeading>
      <Text testID="biometric-offer-warning" class="text-body text-muted-foreground">
        {props.kind === "windows_hello" ? `${BIOMETRIC_OFFER_WARNING} Windows Hello may accept its own PIN.` : BIOMETRIC_OFFER_WARNING}
      </Text>
      <View class="w-full gap-2.5">
        <PageButton testID="biometric-offer-yes" label={label()} busy={props.busy === true} onPress={props.yes} />
        <PageButton testID="biometric-offer-not-now" label="Not now" onPress={props.notNow} />
      </View>
    </OpenPage>
  );
}
