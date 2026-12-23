// A test fixture of the form page, not a screen: shots/dstRows.test.tsx opens it. A stored 2000 of the demo taxpayer (made-up rows) with as
// many rows in Schedules 1 and 2 as host params { rows } asks (3 when none), both schedules' parts open. At the nsh root: a real-window
// run serves assets only from the entry's folder.
import { host as launch, mount, signal, View } from "nsh";
import "./theme/fonts";
import { bir } from "./bir";
import { createDemoTaxpayer, DEMO, warmForms } from "./bir/testing";
import { FormPage } from "./screens/form/FormPage";
import { Toaster } from "./ui";

const PERIOD = { formCode: "2000", year: 2025, period: 11 };
const rows = (launch.params as { rows?: number } | null)?.rows ?? 3;
const ready = signal(false);

async function store() {
  createDemoTaxpayer();
  const opened = await bir.screen_form_open(DEMO.tin, PERIOD.formCode, PERIOD.year, PERIOD.period);
  const mode = { "frm2000:optMode_1": "false", "frm2000:optMode_2": "true", "frm2000:optMode_3": "false" };
  const draft = bir.screen_form_fill(PERIOD.formCode, opened.draft, mode).draft as Record<string, unknown>;
  const each = <T,>(make: (n: number) => T) => Array.from({ length: rows }, (_, n) => make(n));
  draft.schedule1 = each((n) => ({ atc_code: "DS102", description: "", tax_base: 10_000 * (n + 1), tax_due: 0 }));
  draft.schedule2 = each((n) => ({ date: `11/${String(n + 1).padStart(2, "0")}/2025`, receipt_number: `OR-${1001 + n}`, amount: 100 + n }));
  bir.screen_form_save(PERIOD.formCode, bir.screen_form_fill(PERIOD.formCode, draft, { "frm2000:sched2:txtReceipt0": "OR-1001" }).draft);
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
          {...PERIOD}
          mode="return"
          onSession={(s) =>
            void s.ready().then(() => {
              for (const key of ["drpATCCode0", "frm2000:sched2:txtPaymentDate0"]) {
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
