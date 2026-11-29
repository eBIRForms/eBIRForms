// The one line the last inbox job left. A browser that could not open for Google sign-in gets the issue's two answers:
// Try again starts the whole sign-in again (new state and PKCE challenge in the host); Cancel clears the line. The raw
// consent link is never part of the message.
import { View } from "nsh";
import { AppButton, Text } from "../../ui";
import { cancelInboxMessage, retryInboxConnect, shared } from "./actions";

export function InboxMessage(props: { testID: string }) {
  return (
    <If when={shared.inboxMsg()}>
      <View class="mt-2 gap-2">
        <Text testID={props.testID} variant="meta" tone={shared.inboxMsg()?.ok ? "success" : "danger"}>{shared.inboxMsg()?.text ?? ""}</Text>
        <If when={shared.inboxMsg()?.browserRetry}>
          <View class="flex-row flex-wrap gap-2">
            <AppButton
              testID={`${props.testID}-try-again`}
              label="Try again"
              variant="primary"
              size="sm"
              disabled={shared.inboxBusy()}
              onPress={() => void retryInboxConnect()}
            />
            <AppButton testID={`${props.testID}-cancel`} label="Cancel" variant="ghost" size="sm" onPress={cancelInboxMessage} />
          </View>
        </If>
      </View>
    </If>
  );
}
