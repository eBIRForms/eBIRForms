// The start-a-return dialog (the "+" and Cmd/Ctrl+N): the forms the branch files this year, a period, whether a template
// exists, and the facts the form reads that are not set (named, never blocking). Opens the form page. A form with one return per
// date (2552) asks for that date instead of a period; one that names its own month or quarter offers those (the index's `asks`).
// Where a day can have several (1606, 1706), a date that has one offers it and another.
import { fontScale, View, Scroll } from "nsh";
import { frequencyOf, periodOptions, type Frequency } from "../lib/periods";
import { notSetForForm, notSetSentence } from "../lib/facts";
import { parseTypedDate } from "../lib/dates";
import { AppButton, Chip, Code, DateField, Dialog, Dropdown, Icon, NavRow, phoneLayout, Text } from "../ui";
import { app } from "./app";
import { store } from "./store";

export function NewReturn() {
  const tp = () => app.taxpayer();
  const br = () => app.branch();
  const forms = () => app.yearForms();
  const entry = (code: string) => store.screenIndex().find((f) => f.c === code);
  /** The picked form, kept in the list. */
  const code = () => {
    const picked = app.newReturn().code;
    return picked && forms().includes(picked) ? picked : (forms()[0] ?? "");
  };
  const asks = () => entry(code())?.asks ?? null;
  const freq = (): Frequency => {
    const what = asks()?.what;
    if (what === "month") return "Monthly";
    if (what === "quarter") return "Quarterly";
    return (entry(code())?.freq ?? frequencyOf(store.screenIndex() as { c: string; freq: Frequency }[], code())) as Frequency;
  };
  const options = () => periodOptions(code(), freq(), app.year() ?? new Date().getFullYear());
  const dateReady = () => asks()?.what !== "date" || Boolean(parseTypedDate(app.newReturn().date));
  /** The picked period, kept among the options. */
  const period = () => {
    const picked = app.newReturn().period;
    return options().some((o) => o.value === picked) ? (picked as number) : (options()[0]?.value ?? 0);
  };
  const hasTemplate = () => app.templates().some((t) => t.form_code === code());
  // A fact this form reads that is not set is named, never blocks.
  const notSet = () => {
    const b = br();
    const y = app.year();
    if (!b || !y) return null;
    return notSetSentence(notSetForForm(store.yearFacts(b.tin, y), code(), store.electionReadiness(b.tin, y)));
  };
  const open = () => {
    const b = br();
    const y = app.year();
    if (!b || !y || !code() || !dateReady()) return;
    const to = { tin: b.tin, code: code() };
    switch (asks()?.what) {
      case "date": return void app.startReturn(to.tin, to.code, { date: app.newReturn().date });
      case "month": return void app.startReturn(to.tin, to.code, { year: y, month: period() });
      case "quarter": return void app.startReturn(to.tin, to.code, { year: y, quarter: period() });
      // Many of these share a period: each opens as a new form, which asks for its own.
      case "form": return app.openReturn({ ...to, year: y, period: 0, mode: "sample", start: {} });
      default: return app.openReturn({ ...to, year: y, period: period() });
    }
  };
  /** One more return for a day that has one: the title number tells them apart. */
  const another = () => {
    const b = br();
    if (b) void app.startReturn(b.tin, code(), { date: app.newReturn().date, another: true });
  };
  /** On a phone with text above one and a half times its size the dialog is taller than the screen: all of it scrolls but its buttons. */
  const large = () => phoneLayout() && fontScale() > 1.5;
  /** A box as wide as its text needs at the device's text size; the dialog's width is its limit. */
  const grown = (points: number) => ({ width: points * Math.max(1, fontScale()) });
  /** At the right, also on a line of their own: the two long ones always have one. */
  const actions = () => (
    <View testID="new-return-actions" class={`${app.newReturn().saved ? "w-full" : "ml-auto"} flex-row flex-wrap justify-end gap-2`}>
      <If
        when={app.newReturn().saved}
        else={
          <>
            <AppButton testID="new-return-cancel" label="Cancel" variant="ghost" onPress={app.closeOverlay} />
            <AppButton testID="new-return-open" label="Open form" variant="primary" disabled={!dateReady()} onPress={open} />
          </>
        }
      >
        {(saved) => (
          <>
            <AppButton testID="new-return-another" block={large()} label="Start another for this day" onPress={another} />
            <AppButton testID="new-return-saved" block={large()} label="Open the saved one" variant="primary" onPress={() => app.openReturn(saved())} />
          </>
        )}
      </If>
    </View>
  );
  const parts = () => (
    <>
      <View class="gap-0.5 px-5 pt-4 pb-1">
        <Text variant="title">Start a return</Text>
        {/* The old header (chrome.js): "name ·", the TIN with its branch code, the branch's name; 4 apart, no dots after the first. */}
        <View testID="new-return-who" class="mt-0.5 flex-row flex-wrap gap-x-1">
          <If when={tp()?.name}>
            <Text variant="meta" tone="fg2" class="shrink">{`${tp()?.name ?? ""} ·`}</Text>
          </If>
          <Code tone="fg2" class="font-normal">{br()?.tin_display ?? ""}</Code>
          <Text variant="meta" tone="fg2" class="shrink">{br()?.name ?? ""}</Text>
        </View>
      </View>
      <Scroll testID="new-return-list" class={large() ? "shrink-0" : "shrink"} style={{ maxHeight: 360 }} contentClass="gap-0.5 p-3">
        <Each of={forms()} key={(c) => c}>
          {(c) => (
            <NavRow
              testID={`new-return-${c()}`}
              leading={<Code class="w-15">{c()}</Code>}
              label={entry(c())?.t ?? c()}
              size="list"
              count={entry(c())?.freq ?? ""}
              current={c() === code()}
              onPress={() => app.pickNewReturnForm(c())}
            />
          )}
        </Each>
      </Scroll>
      <If when={notSet()}>
        <View testID="new-return-not-set" class="gap-2 px-5 pb-3">
          <View class="flex-row items-center gap-2">
            <Icon name="triangle-alert" size={14} tone="warning" />
            <Text variant="meta" tone="fg2" class="min-w-0 flex-1">{notSet() ?? ""}</Text>
          </View>
          {/* On its own line under the warning, as the old dialog wraps it (not to the right of the sentence). */}
          <View class="self-start">
            <AppButton
              testID="new-return-profile"
              label="Open the profile"
              variant="ghost"
              size="sm"
              onPress={() => {
                app.closeOverlay();
                app.openProfile();
              }}
            />
          </View>
        </View>
      </If>
      <View class="gap-2 border-t border-border px-5 pt-3 pb-4">
        <View class="flex-row flex-wrap items-center justify-between gap-2">
          <View class="max-w-full flex-row flex-wrap items-center gap-2">
            <If when={asks()?.what === "date"}>
              <Text testID="new-return-asks" variant="meta" tone="fg2" class="shrink">{asks()?.label ?? ""}</Text>
              <Each of={[code()]} key={(c) => c}>
                {() => (
                  <View class="max-w-full" style={grown(200)}>
                    <DateField
                      testID="new-return-date"
                      accessibilityLabel={asks()?.label ?? "Date"}
                      value={app.newReturn().date}
                      onChange={app.pickNewReturnDate}
                      onSubmit={open}
                    />
                  </View>
                )}
              </Each>
            </If>
            <If when={asks()?.what === "form"}>
              <Text testID="new-return-asks-later" variant="meta" tone="fg2" class="shrink">The form asks for its period.</Text>
            </If>
            <If when={asks()?.what !== "date" && asks()?.what !== "form"}>
              <View class="max-w-full" style={grown(160)}>
                <Dropdown
                  testID="new-return-period"
                  label="Period"
                  options={options().map((o) => ({ value: String(o.value), label: o.label }))}
                  value={String(period())}
                  onChange={(v) => app.pickNewReturnPeriod(Number(v))}
                />
              </View>
            </If>
            <If when={hasTemplate()} else={<Chip testID="new-return-no-template" label="No template" />}>
              <Chip testID="new-return-template" label="Template" tone="success" icon="layout-template" />
            </If>
          </View>
          <If when={!large()}>{actions()}</If>
        </View>
        <If when={app.newReturn().saved}>
          <Text testID="new-return-has-one" variant="meta" tone="fg2">{`You have a ${code()} return saved for ${app.newReturn().date}.`}</Text>
        </If>
        <If when={app.newReturn().refused}>
          <Text testID="new-return-refused" variant="meta" tone="danger">{app.newReturn().refused}</Text>
        </If>
      </View>
    </>
  );
  return (
    <Dialog testID="new-return" open={true} onOpenChange={(o) => !o && app.closeOverlay()} width={560}>
      <If when={large()} else={parts()}>
        <Scroll testID="new-return-parts" class="shrink">{parts()}</Scroll>
        <View class="border-t border-border px-5 py-3">{actions()}</View>
      </If>
    </Dialog>
  );
}
