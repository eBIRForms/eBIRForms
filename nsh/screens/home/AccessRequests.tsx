// Home's owner-facing list of open Ask-to-file requests.
import { signal, View } from "nsh";
import type { JSX } from "nsh";
import type { AccountAccessRequest } from "../../bir";
import { isoDate } from "../../lib/dates";
import { AppButton, Dialog, ListGroup, ListRow, NameCell, SectionTitle, Text } from "../../ui";
import { accessRequestBusy, accessRequests, answerAccessRequest, refreshAccessRequests } from "./requests";

function tinText(request: AccountAccessRequest): string {
  if (!request.tin_root || !request.branch) return request.tin_masked;
  const root = request.tin_root;
  return `${root.slice(0, 3)}-${root.slice(3, 6)}-${root.slice(6, 9)}-${request.branch}`;
}

function nameAndTin(request: AccountAccessRequest): string {
  return request.registered_name ? `${request.registered_name} · ${tinText(request)}` : request.tin_masked;
}

function subject(request: AccountAccessRequest): string {
  return request.registered_name ?? request.tin_masked;
}

function RequestRow(props: { request: AccountAccessRequest; onAllowFull: () => void }) {
  const request = () => props.request;
  const running = () => accessRequestBusy(request().id);
  return (
    <ListRow testID={`home-request-${request().id}`}>
      <View class="min-w-0 flex-1 flex-col gap-2 wide:flex-row wide:items-center">
        <View class="min-w-0 flex-1 flex-row items-center gap-3">
          <NameCell title={request().requester_email} sub={nameAndTin(request())} />
          <Text variant="meta" tone="fg2" class="shrink-0">{`Asked ${isoDate(new Date(request().asked_at * 1000))}`}</Text>
        </View>
        <View class="shrink-0 flex-row flex-wrap justify-end gap-1">
          <AppButton
            testID={`home-request-${request().id}-decline`}
            label="Decline"
            variant="ghost"
            size="sm"
            disabled={running()}
            onPress={() => void answerAccessRequest(request(), "decline")}
          />
          <AppButton
            testID={`home-request-${request().id}-allow-view`}
            label="Allow view"
            size="sm"
            disabled={running()}
            onPress={() => void answerAccessRequest(request(), "view")}
          />
          <AppButton
            testID={`home-request-${request().id}-allow-full`}
            label="Allow filing"
            variant="primary"
            size="sm"
            disabled={running()}
            onPress={props.onAllowFull}
          />
        </View>
      </View>
    </ListRow>
  );
}

/** Open requests to file for the signed-in owner's verified TINs. */
export function AccessRequests(): JSX.Element {
  void refreshAccessRequests();
  const confirming = signal<AccountAccessRequest | null>(null);
  return (
    <If when={(accessRequests()?.length ?? 0) > 0}>
      <SectionTitle>Requests to file</SectionTitle>
      <ListGroup testID="home-requests">
        <Each of={accessRequests() ?? []} key={(request) => request.id}>
          {(request) => <RequestRow request={request()} onAllowFull={() => confirming.set(request())} />}
        </Each>
      </ListGroup>
      <Dialog testID="home-request-confirm" width={420} open={confirming() !== null} onOpenChange={(open) => !open && confirming.set(null)}>
        <If when={confirming()}>
          {(request) => (
            <View class="gap-3 p-5">
              <Text testID="home-request-confirm-title" variant="title">{`Let ${request().requester_email} file for ${subject(request())}?`}</Text>
              <Text testID="home-request-confirm-text" variant="control">They can prepare and send returns for this TIN. You can remove this on account.buwiz.com.</Text>
              <AppButton
                testID="home-request-confirm-allow"
                variant="primary"
                block
                label="Allow filing"
                onPress={() => {
                  const current = request();
                  confirming.set(null);
                  void answerAccessRequest(current, "file");
                }}
              />
              <AppButton testID="home-request-confirm-cancel" block label="Cancel" onPress={() => confirming.set(null)} />
            </View>
          )}
        </If>
      </Dialog>
    </If>
  );
}
