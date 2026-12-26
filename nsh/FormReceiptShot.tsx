// A test fixture of the form page, not a screen: shots/receipt.test.tsx opens it. A 1706 of the demo taxpayer reads as sent, and a BIR
// confirmation fits it and the day's other return, so its page asks which one it is for. Nothing is sent or confirmed: the two host
// answers are the fixture's. At the nsh root: a real-window run serves assets only from the entry's folder.
import { mount, View } from "nsh";
import "./theme/fonts";
import { bir, type ReceiptQuestion } from "./bir";
import { createDemoTaxpayer, DEMO } from "./bir/testing";
import { FormPage } from "./screens/form/FormPage";
import { Toaster } from "./ui";

const host = bir as { -readonly [K in keyof typeof bir]: (typeof bir)[K] };
const openReturn = host.screen_form_open;
const AT = (minute: string) => `2026-09-18T07:${minute}:00Z`;
let question: ReceiptQuestion | null = {
  receipt_id: 1,
  received: "18 September 2026, 03:13 PM",
  returns: [
    { draft_id: 2, party: "Buyer: Ben Cruz", amount: 90000, submitted_at: AT("05") },
    { draft_id: 1, party: "Buyer: Maria Cristina Concepcion Villanueva-Santos and Juan Miguel Villanueva", amount: 60000, submitted_at: AT("01") },
  ],
};
host.screen_form_open = (async (...args: Parameters<typeof openReturn>) => {
  const opened = await openReturn(...args);
  return { ...opened, status: "Submitted", editable: false, submitted_at: AT("05"), receipt_question: question };
}) as typeof openReturn;
host.screen_form_receipt_answer = () => {
  question = null;
  return true;
};

function Preview() {
  createDemoTaxpayer();
  return (
    <View class="flex-1 bg-card">
      <FormPage tin={DEMO.tin} formCode="1706" year={2026} period={9} mode="return" />
      <Toaster bottom={96} />
    </View>
  );
}

mount(Preview);
