// A test fixture of the form page, not a screen: shots/rows2000.test.tsx opens it. The demo taxpayer's return of host params { code, period }, made-up
// figures only: 2000 takes { rows } rows in Schedule 1 and in the schedules of item 13's answer { mode }, then { edits } fills boxes, and the parts of
// the boxes of { open } stand open.
// At the nsh root: a real-window run serves assets only from the entry's folder.
import { host as launch, mount, signal, View } from "nsh";
import "./theme/fonts";
import { bir } from "./bir";
import { createDemoTaxpayer, DEMO, warmForms } from "./bir/testing";
import { FormPage } from "./screens/form/FormPage";
import { Toaster } from "./ui";

interface Params {
  code?: string;
  period?: number;
  rows?: number;
  mode?: number;
  edits?: Record<string, string>;
  open?: string[];
}

const { code = "2000", period = 11, rows = 0, mode = 0, edits = {}, open = [] } = (launch.params ?? {}) as Params;
const ready = signal(false);

const ATCS = [
  ["DS102", "SALES, AGREEMENT TO SELL > MEMORANDA OF SALES DELIVERIES OR TRANSFER OF DUE BILL CERTIFICATE OF OBLIGATION"],
  ["DS104", "CERTIFICATE OF PROFITS OR INTEREST IN PROPERTY OR ACCUMULATIONS"],
  ["DS110", "POLICIES OF INSURANCE UPON PROPERTY"],
  ["DS108", "FOREIGN BILLS OF EXCHANGE AND LETTERS OF CREDIT"],
  ["DS101", "ORIGINAL ISSUE OF SHARES OF STOCKS"],
] as const;

async function store() {
  createDemoTaxpayer();
  const opened = await bir.screen_form_open(DEMO.tin, code, 2025, period);
  const answered = mode ? bir.screen_form_fill(code, opened.draft, { [`frm2000:optMode_${mode}`]: "true" }).draft : opened.draft;
  const draft = answered as Record<string, unknown>;
  if (rows > 0) {
    const each = <T,>(make: (n: number, date: string) => T) => Array.from({ length: rows }, (_, n) => make(n, `11/${String(n + 1).padStart(2, "0")}/2025`));
    draft.schedule1 = each((n) => ({ atc_code: ATCS[n % ATCS.length][0], description: ATCS[n % ATCS.length][1], tax_base: 25_000 * (n + 1), tax_due: 0 }));
    draft.schedule2 = each((n, date) => ({ date, receipt_number: `CA${1001 + n}`, amount: 150 + 25 * n }));
    draft.schedule3 = each((n, date) => ({ date, receipt_number: `AP${2001 + n}`, amount: 200 + 30 * n }));
    draft.schedule4 = each((n, date) => ({
      rco_code: `RCO${String(n + 1).padStart(2, "0")}`, date, bank: "Sample Bank Manila", amount: 300 + 45 * n, number_from: String(100 * n + 1), number_to: String(100 * (n + 1)),
    }));
  }
  bir.screen_form_save(code, bir.screen_form_fill(code, draft, edits).draft);
  ready.set(true);
}

warmForms();
void store();

function Preview() {
  return (
    <View class="flex-1 bg-card">
      <If when={ready()}>
        <FormPage
          tin={DEMO.tin}
          formCode={code}
          year={2025}
          period={period}
          mode="return"
          onSession={(s) =>
            void s.ready().then(() => {
              for (const key of open) {
                const part = Number(s.itemIdForKey(key)!.split(":")[0]);
                if (!s.part(part)().open) s.togglePart(part);
              }
            })
          }
        />
      </If>
      <Toaster bottom={96} />
    </View>
  );
}

mount(Preview);
