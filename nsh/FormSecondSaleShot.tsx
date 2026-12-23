// A test fixture of the form page, not a screen: shots/secondSale.test.tsx opens it. A 1706 of the demo taxpayer meets the day's other
// return, with long names: Queue asks (host params { show: "question" }) or refuses at the title number (the default). The two host
// answers are the fixture's, in the host's own words; nothing is queued. At the nsh root: a real-window run serves assets only from the
// entry's folder.
import { host as launch, mount, View } from "nsh";
import "./theme/fonts";
import { bir } from "./bir";
import { createDemoTaxpayer, DEMO } from "./bir/testing";
import { FormPage } from "./screens/form/FormPage";
import { Toaster } from "./ui";

const host = bir as { -readonly [K in keyof typeof bir]: (typeof bir)[K] };
const asks = (launch.params as { show?: string } | null)?.show === "question";
const TITLE = "T-2026000123456789012";
const QUESTION =
  `Another 1706 return for 09/30/2026 has title number ${TITLE}. Buyer: Maria Cristina Concepcion Villanueva-Santos and Juan Miguel ` +
  "Villanueva here, Bagong Pag-asa Multi-Purpose Cooperative and Development Corporation there. Both returns get the same file name at BIR. " +
  "Continue if this is another sale, or the same one sent again.";
const REFUSAL =
  `Another 1706 return for 09/30/2026 has title number ${TITLE} and the same buyer and seller. Open that return, or type this sale's own title number.`;

const validate = host.screen_form_validate;
host.screen_form_validate = (async (...args: Parameters<typeof validate>) => {
  const checked = await validate(...args);
  const refusal = {
    field: "tct_number",
    message: REFUSAL,
    keys: ["frm1706:txtTCT"],
    open: { year: 2026, period: 1, key: 1, label: "Open that return" },
  };
  return { ...checked, errors: asks ? [] : [refusal] };
}) as typeof validate;
host.screen_form_queue_check = () => ({ blocks: [], warns: asks ? [QUESTION] : [] });
host.screen_form_queue = () => {
  throw new Error("The fixture queues nothing.");
};

function Preview() {
  createDemoTaxpayer();
  return (
    <View class="flex-1 bg-card">
      <FormPage
        tin={DEMO.tin}
        formCode="1706"
        year={2026}
        period={9}
        mode="return"
        onSession={(s) =>
          void s.ready().then(() => {
            const part = Number(s.itemIdForKey("frm1706:txtTCT")!.split(":")[0]);
            if (!s.part(part)().open) s.togglePart(part);
          })
        }
      />
      <Toaster bottom={96} />
    </View>
  );
}

mount(Preview);
