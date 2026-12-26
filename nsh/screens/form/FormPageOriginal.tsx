// A test fixture, not a screen: the filed original of an amended 2551Q of the demo taxpayer (FormPageOriginal.test.tsx). The host's answer is
// stood in for, and so are the two doors of the BIR's email.
// host.params { confirmed }: the Buwiz account has the BIR's confirmation of that original.
// Readout (text): "email: ..." what the page asked of the two doors, in order.
import { host, mount, signal, Text, View } from "nsh";
import "../../theme/fonts";
import { bir, type AccountConfirmationRow } from "../../bir";
import { createDemoTaxpayer, DEMO } from "../../bir/testing";
import { FormPage } from "./FormPage";

const asked = signal<string[]>([]);
const params = (host.params || {}) as { confirmed?: boolean };
const CONFIRMATION: AccountConfirmationRow = {
  id: "email-1",
  tin: DEMO.tinDisplay,
  file_name: null,
  form_type: "2551Qv2018",
  period: "122025Q1",
  bir_received_at: 1_744_250_400,
  received_at: 1_744_250_430,
  stored_at: 1_744_250_431,
  size_bytes: 600,
  sent_through_share: false,
  match_state: "matched",
  receipt_id: null,
  raw_fetched: false,
};

function Fixture() {
  createDemoTaxpayer();
  const fake = bir as unknown as Record<string, unknown>;
  fake.screen_form_filed_original = async () => ({
    ...(await bir.screen_form_open(DEMO.tin, "2551Q", 2025, 1)),
    status: "Submitted",
    editable: false,
    filed_original_view: { status: "Submitted", filed_on: "2025-04-10" },
    account_confirmation: params.confirmed ? CONFIRMATION : null,
  });
  fake.fetch_account_confirmation = async (id: string) => {
    asked.update((list) => [...list, `read ${id}`]);
    return { ready: true };
  };
  fake.open_account_confirmation = (id: string) => asked.update((list) => [...list, `open ${id}`]);
  return (
    <View class="flex-1 bg-card">
      <FormPage tin={DEMO.tin} formCode="2551Q" year={2025} period={1} mode="filed_original" snapshotId={1} />
      <Text testID="fx-email" class="absolute bottom-0 left-0">{`email: ${asked().join(", ") || "none"}`}</Text>
    </View>
  );
}

mount(Fixture);
