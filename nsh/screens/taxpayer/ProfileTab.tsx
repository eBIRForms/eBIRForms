// The Profile tab (old profileTab): the tax-year segments over one group of seven sections laid out like the Certificate
// of Registration (Taxpayer, Registered activity, Tax types, Facts your forms use, Address and contact, Confirmation
// inbox, Agent filing), each editable one with an inline Edit; then Archive or delete for the admin. Narrow: the sections
// stack full width and an edit opens in a sheet with Save pinned at its foot.
import type { JSX } from "nsh";
import { cleanup, computed, effect, signal, untracked, View } from "nsh";
import type { BranchFieldName } from "../../bir";
import { shownDate } from "../../lib/dates";
import { joinNames, readerChips, type FactName } from "../../lib/facts";
import { formatTin } from "../../lib/format";
import { app, go, store, toast } from "../../shell";
import { errorText } from "../../lib/errors";
import { revealAndFocus } from "../../ui/focus";
import {
  AppButton, Card, Chip, Code, DateField, DateTouchField, DigitCells, Disclosure, DisclosureGroup, Dropdown, Field, FieldCell, FieldGrid,
  FormActions, Line, phoneLayout, PinCells, SectionTitle, Segmented, SettingRow, Sheet, Switch, Text, TextField,
} from "../../ui";
import { SearchPick } from "../form/controls";
import { StackRow } from "../settings/parts";
import { askClientPinRemove, askClientPinWrite, cancelClientPinWrite, clientHandoffEnabled, confirmClientPinWrite, security } from "../settings/securityState";
import { canRemove, deleteTaxpayer, setGrant, setSectionOpen, shared, toggleArchive } from "./actions";
import { ReplaceBanner } from "./Banners";
import { ShareCard, VerificationActionCard, VerificationFailureCard, VerificationStatusCard } from "./VerificationStatus";
import { copySentence } from "./copy";
import { openAction } from "./TinChip";
import { FactsBody, factsSummary } from "./Facts";
import { InboxBody } from "./Inbox";
import {
  ADDRESS_FIELDS, addressMeta, agentMeta, futureDateNote, inboxMeta, plural, profileDateProblem, profileDateShown, profileDateStored, realDate,
  TAXPAYER_TYPES, todayText, type EditableSection, type SectionId,
} from "./logic";
import type { PageState } from "./page";

const TITLES: Record<EditableSection, string> = { taxpayer: "Taxpayer", branch: "Registered activity", address: "Address and contact" };

/** An RDO or ZIP pick over the reference lists, the empty choice first. */
export function pickOptions(field: "rdo_code" | "zip_code") {
  const list = field === "rdo_code" ? store.rdoOptions() : store.zipOptions();
  return [{ value: "", label: "Choose…" }, ...list];
}

/** The year segments over the page ("Tax year"). */
export function YearSegments(props: { testID: string }) {
  return (
    <Segmented
      testID={props.testID}
      label="Tax year"
      wrap
      options={app.years().map((y) => ({ value: String(y), label: String(y) }))}
      value={String(app.year() ?? "")}
      onChange={(v) => app.selectYear(Number(v))}
    />
  );
}

/** A value in read mode, with a "Needed by" chip when a form on the list reads it and it is not set. */
function ReadCell(props: { label: string; value: string | null | undefined; full?: boolean; inherited?: boolean; flag?: string | null; testID?: string }) {
  return (
    <FieldCell full={props.full}>
      <View testID={props.testID}>
        <Field label={props.label} value={props.value} inherited={props.inherited} valueTestID={props.testID ? `${props.testID}-value` : undefined} />
        <If when={props.flag}>
          <View class="mt-1 flex-row">
            <Chip label={props.flag as string} tone="warning" icon="triangle-alert" />
          </View>
        </If>
      </View>
    </FieldCell>
  );
}

/** The fact a date or line of business row flags: "Needed by 1701Q" while not set. */
function useFlag(s: PageState) {
  return (fact: FactName): string | null => {
    const view = s.yearFacts();
    return view && (view.not_set || []).includes(fact) ? `Needed by ${joinNames(readerChips(fact, view.used_by[fact]))}` : null;
  };
}

const headOffice = () => app.taxpayer()?.branches.find((x) => x.is_head_office) ?? null;
const inherits = (f: BranchFieldName) => {
  const b = app.branch();
  return Boolean(b && !b.is_head_office && (b.inherited || []).includes(f));
};
const inheritable = () => Boolean(app.branch() && !app.branch()?.is_head_office && headOffice());
const startLabel = () => (app.taxpayer()?.taxpayer_type === "Individual" ? "Business start date" : "Date of incorporation");
/** The start date as a refusal names it ("A business start date can't be in the future."). */
const startNoun = () => (app.taxpayer()?.taxpayer_type === "Individual" ? "A business start date" : "A date of incorporation");

// ---------------------------------------------------------------- read mode

// ------------------------------------------------------ account sync line

const DETAILS_FIELD_LABELS: Record<string, string> = {
  taxpayer_type: "Taxpayer type",
  registered_address: "Registered address",
  zip_code: "ZIP code",
  rdo_code: "RDO",
  phone: "Phone",
  email: "Email",
  line_of_business: "Line of business",
  birth_date: "Birth date",
};

/**
 * How this profile's details stand with the Buwiz account, in plain sentences: saved, waiting, only on this device,
 * then every merge the account won with a one-tap way to put the device's value back, and every value the account
 * refuses with what to correct. A notice stays until the person acts on it or dismisses it:
 * a merge's "Use what you typed" must still be there when the finger arrives.
 */
function AccountSyncLine() {
  const tin = () => app.branch()?.tin ?? null;
  // Actions read the branch at click time: the branch switcher reuses this
  // line, so a captured mount-time TIN would write another branch's notice.
  const state = () => {
    const t = tin();
    return t ? store.detailsState(t) : null;
  };
  const notice = () => state()?.notice ?? {};
  const entries = () => Object.entries(notice());
  const merges = () => entries().filter(([, entry]) => entry.kind === "merge");
  const refusals = () => entries().filter(([, entry]) => entry.kind === "refused");
  const markSeen = () => {
    const key = tin();
    if (!key) return;
    try {
      store.writeFor(/^details:/, "profile_details_notice_seen", key);
    } catch {
      // The write failing leaves the notice for the next visit, which is the safe side.
    }
  };
  const putBack = (field: string) => {
    const key = tin() ?? "";
    try {
      // The host clears this field's notice only; other dropped or refused
      // values stay visible until the person answers or dismisses them.
      store.writeFor(/^details:/, "profile_details_merge_apply", key, field);
    } catch (error) {
      toast(errorText(error));
    }
  };
  const label = (field: string) => DETAILS_FIELD_LABELS[field] ?? field;
  return (
    <If when={state()}>
      <View testID="tp-account-sync" class="mt-1 w-full gap-1">
        <If when={state() && !state()!.on_account}>
          <Text testID="tp-account-sync-device-only" variant="meta" tone="fg2">
            This profile is only on this device. Add it to your Buwiz account to keep its details everywhere.
          </Text>
        </If>
        <If when={state() && state()!.on_account && !entries().length}>
          <Text testID={state()!.pending_write ? "tp-account-sync-waiting" : "tp-account-sync-saved"} variant="meta" tone="fg2">
            {state()!.pending_write ? "Waiting to save to your Buwiz account." : "Saved to your Buwiz account."}
          </Text>
        </If>
        <Each of={merges()}>
          {(pair) => {
            const [field, entry] = pair();
            return (
              <View class="w-full flex-row flex-wrap items-center gap-2">
                <Text testID={`tp-account-merge-${field}`} variant="meta" tone="fg2" class="min-w-0 flex-1">
                  {entry.kept
                    ? `Your account kept ${label(field)} as ${entry.kept}.${entry.dropped ? ` You typed ${entry.dropped}.` : ""}`
                    : `Your account cleared ${label(field)}.${entry.dropped ? ` You typed ${entry.dropped}.` : ""}`}
                </Text>
                <If when={entry.dropped}>
                  <AppButton size="sm" testID={`tp-account-merge-use-mine-${field}`} label="Use what you typed" onPress={() => putBack(field)} />
                </If>
              </View>
            );
          }}
        </Each>
        <Each of={refusals()}>
          {(pair) => {
            const [field, entry] = pair();
            return (
              <Text testID={`tp-account-refused-${field}`} variant="meta" tone="warning" class="w-full">
                {`Not saved to your account. ${entry.reason ?? ""}`}
              </Text>
            );
          }}
        </Each>
        <If when={entries().length}>
          <View class="w-full flex-row">
            <AppButton size="sm" testID="tp-account-notice-dismiss" label="Dismiss" onPress={markSeen} />
          </View>
        </If>
      </View>
    </If>
  );
}

function TaxpayerRead(props: { s: PageState }) {
  const flag = useFlag(props.s);
  const t = () => app.taxpayer();
  return (
    <View class="w-full gap-2">
      <FieldGrid>
        <ReadCell full label="Registered name" value={t()?.name} testID="tp-taxpayer-name-value" />
        <ReadCell label="TIN" value={formatTin(t()?.tin_root)} />
        <ReadCell label="Taxpayer type" value={t()?.taxpayer_type_confirmed ? t()?.taxpayer_type : "Choose taxpayer type"} />
        <If when={t()?.taxpayer_type === "Individual"}>
          <ReadCell label="Birth date" value={t()?.birth_date ? shownDate(t()?.birth_date) : null} flag={flag("birth_date")} />
        </If>
      </FieldGrid>
      <AccountSyncLine />
    </View>
  );
}

function ActivityRead(props: { s: PageState }) {
  const flag = useFlag(props.s);
  const b = () => app.branch();
  const view = () => props.s.yearFacts();
  return (
    <View class="w-full">
      <FieldGrid>
        <ReadCell label="Branch code" value={b()?.code} />
        <ReadCell label="Branch name" value={b()?.name} />
        <ReadCell label="RDO" value={b()?.facts.rdo_code} inherited={inherits("rdo_code")} testID="tp-read-rdo_code" />
        <If when={view()}>
          <ReadCell full label="Line of business" value={view()?.facts.line_of_business} flag={flag("line_of_business")} testID="tp-read-line_of_business" />
          <ReadCell
            label={startLabel()}
            value={view()?.facts.business_start_date ? shownDate(view()?.facts.business_start_date) : null}
            flag={flag("business_start_date")}
          />
        </If>
      </FieldGrid>
      <If when={!view()}>
        <Text variant="meta" tone="fg3" class="mt-3">Add a tax year to record the line of business and the start date.</Text>
      </If>
    </View>
  );
}

function AddressRead() {
  const b = () => app.branch();
  const copyWords = () => copySentence(b()?.copy);
  return (
    <View class="w-full">
      <FieldGrid>
        <Each of={ADDRESS_FIELDS} key={(f) => f[0]}>
          {(f) => <ReadCell full={f()[2]} label={f()[1]} value={b()?.facts[f()[0]]} inherited={inherits(f()[0])} testID={`tp-read-${f()[0]}`} />}
        </Each>
        <If when={b()?.confirmation_email}>
          <FieldCell full>
            <View class="min-w-0">
              <View class="mb-1 min-h-5 flex-row items-center gap-2">
                <Text variant="meta" tone="fg2" class="flex-1">Buwiz address</Text>
              </View>
              <Text tone="fg" testID="tp-confirmation-email">{b()?.confirmation_email}</Text>
            </View>
          </FieldCell>
        </If>
      </FieldGrid>
      <If when={b()?.confirmation_email}>
        <Text variant="meta" tone="fg3" testID="tp-confirmation-email-note" class="mt-2">The BIR&apos;s confirmations for this TIN&apos;s returns arrive at this address.</Text>
      </If>
      <If when={copyWords()}>
        <View testID="tp-copy-state" class="mt-3 gap-2">
          <Text variant="metaStrong" tone="fg2" testID="tp-copy-state-label">Copy of BIR confirmations</Text>
          <Text variant="meta" tone="fg3" testID="tp-copy-state-words">{copyWords()}</Text>
          <If when={b()?.copy_my_tins_url}>
            <View class="flex-row">
              <AppButton
                testID="tp-copy-my-tins"
                label="Change on My TINs"
                size="sm"
                onPress={() => openAction(b()?.copy_my_tins_url ?? "")}
              />
            </View>
          </If>
        </View>
      </If>
    </View>
  );
}

// ---------------------------------------------------------------- edit mode

/** A control in a section being edited: the label, the "Same as head office" switch, the error once shown. */
function EditCell(props: { s: PageState; field: string; label: string; full?: boolean; inherit?: boolean; note?: string; children?: JSX.Element }) {
  const f = props.field as BranchFieldName;
  return (
    <FieldCell full={props.full}>
      <Field
        label={props.label}
        error={props.note || props.s.errors()[props.field]}
        inheritSwitch={
          props.inherit && inheritable() ? (
            <Switch
              testID={`tp-inherit-${props.field}`}
              checked={Boolean(props.s.edit()?.inherit[f])}
              onChange={(on) => props.s.setInherit(f, on)}
              label={`${props.label}: same as head office`}
            />
          ) : undefined
        }
      >
        {props.children}
      </Field>
    </FieldCell>
  );
}

/** A text box of the section being edited. */
function EditText(props: { s: PageState; field: string; label: string; full?: boolean; inherit?: boolean; placeholder?: string; tabular?: boolean }) {
  const e = () => props.s.edit();
  const off = () => Boolean(props.inherit && inheritable() && e()?.inherit[props.field as BranchFieldName]);
  return (
    <EditCell s={props.s} field={props.field} label={props.label} full={props.full} inherit={props.inherit}>
      <TextField
        testID={`tp-${e()?.sec}-${props.field}`}
        accessibilityLabel={props.label}
        inputRef={(r) => {
          if (e()?.focusField === props.field) revealAndFocus(r);
        }}
        value={e()?.values[props.field] ?? ""}
        onChange={(v) => props.s.setValue(props.field, v)}
        onBlur={() => props.s.touch(props.field)}
        placeholder={props.placeholder}
        tabular={props.tabular}
        disabled={off()}
        error={Boolean(props.s.errors()[props.field])}
      />
    </EditCell>
  );
}

/**
 * A date of the section being edited, in the form page's date controls: the kit's DateField (typed MM/DD/YYYY or 08171990, a
 * calendar, "May 17, 1990" once left) in a wide window, the kit's DateTouchField (a row and its date sheet) in the phone layout,
 * as periodField.tsx does. The section keeps ISO (YYYY-MM-DD); profileDateShown and profileDateStored (logic.ts) convert here.
 * A day after today is not taken: the box goes back to the date it held and says so under it.
 */
function EditDate(props: { s: PageState; field: "birth_date" | "business_start_date"; label: string; noun: string }) {
  const e = () => props.s.edit();
  const stored = () => e()?.values[props.field] ?? "";
  const testID = () => `tp-${e()?.sec}-${props.field}`;
  const note = signal("");
  const past = (v: string) => realDate(v) && v <= todayText();
  // The date the box goes back to: the last past day it held.
  let kept = untracked(() => (past(stored()) ? stored() : ""));
  const take = (typed: string) => {
    const v = profileDateStored(typed);
    note.set("");
    if (past(v)) kept = v;
    props.s.setValue(props.field, v);
  };
  const settle = () => {
    const v = stored();
    if (realDate(v) && !past(v)) {
      props.s.setValue(props.field, kept);
      note.set(futureDateNote(props.noun, kept));
    } else if (past(v)) kept = v;
    props.s.touch(props.field);
  };
  const error = () => Boolean(note()) || Boolean(props.s.errors()[props.field]);
  return (
    <EditCell s={props.s} field={props.field} label={props.label} note={note()}>
      <If
        when={phoneLayout()}
        else={
          // The kit's DateField prints its own "Type the date as ..." under its box; the cell prints the same sentence, so the box is
          // clipped to its height and the sentence shows once (as FieldControl's DateBox does).
          <View class="h-8 min-w-0 overflow-hidden">
            <DateField
              testID={testID()}
              accessibilityLabel={props.label}
              value={profileDateShown(stored())}
              max={todayText()}
              calendarStart={past(stored()) ? stored() : undefined}
              error={error()}
              inputRef={(r) => {
                if (e()?.focusField === props.field) revealAndFocus(r);
              }}
              onChange={take}
              onBlur={settle}
            />
          </View>
        }
      >
        <DateTouchField
          testID={testID()}
          label={props.label}
          value={profileDateShown(stored())}
          start={past(stored()) ? stored() : todayText()}
          max={todayText()}
          error={error()}
          validate={(text) => profileDateProblem(text, props.noun)}
          // A form's link to this date (TaxpayerPage: focusField) opens its sheet once, as the wide box takes the keys.
          autoOpen={e()?.focusField === props.field}
          onAutoOpened={() => props.s.focusTaken(props.field)}
          onChange={(text) => {
            take(text);
            settle();
          }}
        />
      </If>
    </EditCell>
  );
}

/** An RDO or ZIP pick of the section being edited. */
function EditPick(props: { s: PageState; field: "rdo_code" | "zip_code"; label: string }) {
  const e = () => props.s.edit();
  return (
    <EditCell s={props.s} field={props.field} label={props.label} inherit>
      <SearchPick
        testID={`tp-${e()?.sec}-${props.field}`}
        label={props.label}
        options={pickOptions(props.field)}
        searchKeyboard={props.field === "zip_code" ? "digits-first" : "default"}
        value={e()?.values[props.field] ?? ""}
        onPick={(v) => {
          props.s.setValue(props.field, v);
          props.s.touch(props.field);
        }}
        disabled={Boolean(inheritable() && e()?.inherit[props.field])}
        error={Boolean(props.s.errors()[props.field])}
      />
    </EditCell>
  );
}

/** The fields of the section being edited (inline when wide, in the sheet when narrow). */
function SectionEditor(props: { s: PageState }) {
  const s = props.s;
  const e = () => s.edit();
  const sec = () => e()?.sec;
  return (
    <View class="w-full">
      <If when={sec() === "taxpayer"}>
        <FieldGrid>
          <EditText s={s} field="name" label="Registered name" full />
          <EditCell s={s} field="tin" label="TIN">
            <DigitCells
              testID="tp-taxpayer-tin"
              label="TIN"
              length={9}
              groups={3}
              value={e()?.values.tin ?? ""}
              onChange={(d) => s.setValue("tin", d)}
              onBlur={() => s.touch("tin")}
              error={Boolean(s.errors().tin)}
            />
          </EditCell>
          <EditCell s={s} field="type" label="Taxpayer type">
            <View class="w-full flex-row">
              <Dropdown
                testID="tp-type"
                label="Taxpayer type"
                width={260}
                options={TAXPAYER_TYPES.map((x) => ({ value: x, label: x }))}
                value={e()?.type ?? null}
                onChange={(v) => s.setType(v as (typeof TAXPAYER_TYPES)[number])}
              />
            </View>
          </EditCell>
          <If when={e()?.values.birth_date !== undefined}>
            <EditDate s={s} field="birth_date" label="Birth date" noun="A birth date" />
          </If>
        </FieldGrid>
        <Text variant="meta" tone="fg3" class="mt-4">Changing the TIN moves every branch, tax year, return and template to the new number.</Text>
      </If>
      <If when={sec() === "branch"}>
        <FieldGrid>
          <If when={e()?.values.code !== undefined} else={<ReadCell label="Branch code" value={app.branch()?.code} />}>
            <EditCell s={s} field="code" label="Branch code">
              <DigitCells
                testID="tp-branch-code"
                label="Branch code"
                length={5}
                value={e()?.values.code ?? ""}
                onChange={(d) => s.setValue("code", d)}
                onBlur={() => s.touch("code")}
                error={Boolean(s.errors().code)}
              />
            </EditCell>
          </If>
          <EditText s={s} field="name" label="Branch name" />
          <EditPick s={s} field="rdo_code" label="RDO" />
          <If when={e()?.yearFields}>
            <EditText s={s} field="line_of_business" label="Line of business" full placeholder="As on the Certificate of Registration" />
            <EditDate s={s} field="business_start_date" label={startLabel()} noun={startNoun()} />
          </If>
        </FieldGrid>
      </If>
      <If when={sec() === "address"}>
        <FieldGrid>
          <EditText s={s} field="registered_address" label="Registered address" full inherit />
          <EditPick s={s} field="zip_code" label="ZIP code" />
          <EditText s={s} field="phone" label="Phone" inherit />
          <EditText s={s} field="email" label="Email" full inherit placeholder="name@example.com" />
        </FieldGrid>
      </If>
    </View>
  );
}

/** Cancel and Save of the section being edited. */
function EditActions(props: { s: PageState }) {
  return <FormActions testID={`tp-${props.s.edit()?.sec ?? "edit"}`} onCancel={props.s.cancelEdit} onSave={props.s.saveSection} />;
}

/** One editable section's body: the editor inline while it is edited on a wide window, else the values. */
function EditableBody(props: { s: PageState; sec: EditableSection; read: JSX.Element }) {
  return (
    <If when={props.s.edit()?.sec === props.sec && !app.layout.narrow()} else={props.read}>
      <SectionEditor s={props.s} />
      <EditActions s={props.s} />
    </If>
  );
}

// ---------------------------------------------------------------- tax types and agent filing

/** Tax types · your forms for the year: the forms with their frequency, Change, the tax types as chips, Save as a setup. */
function TaxTypesBody(props: { s: PageState }) {
  const s = props.s;
  const b = () => app.branch();
  const forms = () => app.yearForms();
  const entry = (code: string) => store.screenIndex().find((f) => f.c === code) ?? { c: code, t: code, freq: "" };
  const chips = () => store.taxTypes(b()?.tin, app.year());
  return (
    <If
      when={app.year()}
      else={
        <View class="gap-3">
          <Text variant="meta" tone="fg2">{`${b()?.name ?? ""} has no tax year yet. Add one to choose the forms it files.`}</Text>
          <View class="flex-row">
            <AppButton testID="tp-taxtypes-add-year" label="Add year" size="sm" icon="plus" onPress={() => go("forms", { addYear: true })} />
          </View>
        </View>
      }
    >
      <View class="gap-3">
        <View testID="tp-taxtypes-forms" class="gap-1">
          <If when={forms().length === 0}>
            <Text tone="fg3">{`No forms for ${app.year()} yet.`}</Text>
          </If>
          <Each of={forms()} key={(c) => c}>
            {(code) => (
              <View testID={`tp-taxtypes-form-${code()}`} class="min-h-6 flex-row items-center gap-3">
                <View class="shrink-0" style={{ width: 68 }}>
                  <Code>{code()}</Code>
                </View>
                <Line class="min-w-0 flex-1">{entry(code()).t}</Line>
                <If when={entry(code()).freq}>
                  <Chip label={entry(code()).freq} />
                </If>
              </View>
            )}
          </Each>
        </View>
        <If when={chips().length > 0}>
          <View testID="tp-taxtypes-chips" class="flex-row flex-wrap gap-1.5">
            <Each of={chips()} key={(c) => c.type}>
              {(c) => <Chip label={`${c().label} · from ${c().forms.join(", ")}`} tone="accent" />}
            </Each>
          </View>
        </If>
        <View class="flex-row flex-wrap items-center gap-2">
          <AppButton
            testID="tp-taxtypes-change"
            label={forms().length ? "Change" : "Choose forms"}
            size="sm"
            icon="pencil"
            onPress={() => go("forms", { editForms: true })}
          />
          <If when={forms().length > 0 && !s.saveSetup()}>
            <AppButton testID="tp-save-setup-open" label="Save as a setup" variant="ghost" size="sm" icon="layout-template" onPress={s.openSaveSetup} />
          </If>
        </View>
        <If when={s.saveSetup()}>
          <View class="w-full" style={{ maxWidth: 360 }}>
            <Field label="Setup name" error={s.saveSetup()?.error ?? undefined}>
              <TextField
                testID="tp-save-setup-name"
                accessibilityLabel="Setup name"
                placeholder="Like: Bookkeeping clients"
                value={s.saveSetup()?.name ?? ""}
                onChange={(v) => s.saveSetup.set({ name: v, error: null })}
                error={Boolean(s.saveSetup()?.error)}
              />
            </Field>
            <Text variant="meta" tone="fg3" class="mt-2">
              {`Keeps the ${app.year()} forms and the facts they use. Never a name, TIN, address, date or line of business.`}
            </Text>
            <FormActions testID="tp-save-setup" saveLabel="Save setup" onCancel={() => s.saveSetup.set(null)} onSave={s.saveSetupNow} />
          </View>
        </If>
      </View>
    </If>
  );
}

/** Agent filing: a standing OK per form for an assistant to file it for this branch. */
function AgentBody() {
  const b = () => app.branch();
  const forms = () => {
    const list = app.yearForms();
    return list.length ? list : ["2551Q"];
  };
  const granted = () => new Set(store.sendGrants(b()?.tin).map((g) => g.form));
  return (
    <View class="gap-3">
      <Text variant="meta" tone="fg2">
        A standing OK lets an assistant file that form for this branch without asking each time. The Queue button does not need it. You can turn it off here.
      </Text>
      <Each of={forms()} key={(c) => c}>
        {(code) => (
          <View class="flex-row items-center gap-3">
            <Switch
              testID={`tp-agent-${code()}`}
              checked={granted().has(code())}
              onChange={(on) => {
                const tin = b()?.tin;
                if (tin) setGrant(tin, code(), on);
              }}
              label={`Allow the assistant to file ${code()}`}
            />
            <Text variant="control">{code()}</Text>
          </View>
        )}
      </Each>
    </View>
  );
}

// ---------------------------------------------------------------- client sign-in

function clientPinProfile() {
  const p = app.taxpayer();
  if (!p || app.session().kind === "taxpayer" || !clientHandoffEnabled()) return null;
  const a = app.authState();
  if (p.tin_root === "000000000" || (a.mode === "solo" && p.tin_root === a.admin_root)) return null;
  return p;
}

function clientPinHint() {
  const p = clientPinProfile();
  if (!p) return "";
  const shared = p.branches.length > 1 ? " All branches of this TIN share the PIN." : "";
  const has = store.taxpayerCreds(p.tin_root).has_pin;
  return (has ? `Asked when ${p.name} uses Client sign-in.` : `${p.name} cannot use Client sign-in yet.`) + shared;
}

/** The selected tax profile's client-PIN row. It follows the hand-off switch, never a stored hash alone. */
function ClientPinCard() {
  const profile = () => clientPinProfile();
  const creds = () => store.taxpayerCreds(profile()?.tin_root ?? "");
  // What is half typed belongs to this profile on this page: another profile, or leaving the page, forgets it.
  const root = computed(() => app.taxpayer()?.tin_root);
  effect(() => {
    root();
    untracked(cancelClientPinWrite);
  });
  cleanup(cancelClientPinWrite);
  return (
    <If when={profile()}>
      <View class="mt-4 w-full">
        <SectionTitle>Settings</SectionTitle>
        <Card testID="tp-client-pin-card">
          <StackRow testID="settings-client-pin" title="Client PIN" hint={clientPinHint()}>
            <PinCells testID="settings-client-pin-cells" length={4} masked label="Client PIN" value={security.clientPin()} onChange={security.setClientPin} />
            <AppButton testID="settings-client-pin-save" label={creds().has_pin ? "Change" : "Set PIN"} size="sm" onPress={askClientPinWrite} />
            <If when={creds().has_pin}>
              <AppButton testID="settings-client-pin-remove" label="Remove" variant="ghost" size="sm" onPress={askClientPinRemove} />
            </If>
          </StackRow>
          <If when={security.clientPinAsked() !== null}>
            <StackRow testID="settings-client-pin-owner" title="Owner PIN" hint="Changing this profile's client PIN needs the owner's PIN">
              <PinCells
                testID="settings-client-pin-owner-cells"
                length={4}
                masked
                label="Owner PIN"
                value={security.clientOwnerPin()}
                onChange={security.setClientOwnerPin}
                onComplete={(v) => {
                  security.setClientOwnerPin(v);
                  void confirmClientPinWrite(app.branch()?.tin ?? "");
                }}
              />
              <AppButton testID="settings-client-pin-confirm" label="Confirm" size="sm" disabled={security.clientPinBusy()} onPress={() => void confirmClientPinWrite(app.branch()?.tin ?? "")} />
              <AppButton testID="settings-client-pin-cancel" label="Cancel" variant="ghost" size="sm" onPress={cancelClientPinWrite} />
            </StackRow>
          </If>
        </Card>
      </View>
    </If>
  );
}

// ---------------------------------------------------------------- archive or delete

function RemoveCard(props: { s: PageState }) {
  const t = () => app.taxpayer();
  const armed = () => props.s.deleteArmed();
  return (
    <View class="w-full">
      <SectionTitle>Archive or delete</SectionTitle>
      <Card testID="tp-remove">
        <SettingRow
          testID="tp-archive"
          title={t()?.archived ? "Archived" : "Archive this taxpayer"}
          hint={t()?.archived ? "Kept with its returns, out of new work. Unarchive to file for it again" : "Keeps every return; it just leaves new work"}
        >
          <AppButton testID="tp-archive-btn" label={t()?.archived ? "Unarchive" : "Archive"} size="sm" icon="archive" onPress={toggleArchive} />
        </SettingRow>
        <SettingRow
          testID="tp-delete"
          title="Delete this taxpayer"
          hint={armed() ? "Every branch and return on this device goes. This cannot be undone. The TIN stays on your Buwiz account" : "Removes it and every branch and return on this device"}
        >
          <View class="flex-row gap-2">
            <If when={armed()}>
              <AppButton testID="tp-delete-cancel" label="Keep it" variant="ghost" size="sm" onPress={() => props.s.deleteArmed.set(false)} />
            </If>
            <AppButton
              testID="tp-delete-btn"
              label={armed() ? "Delete for good" : "Delete"}
              variant="danger"
              size="sm"
              icon="trash"
              onPress={() => {
                if (!armed()) return void props.s.deleteArmed.set(true);
                if (deleteTaxpayer()) props.s.deleteArmed.set(false);
              }}
            />
          </View>
        </SettingRow>
      </Card>
    </View>
  );
}

// ---------------------------------------------------------------- the tab

export function ProfileTab(props: { s: PageState }) {
  const s = props.s;
  const b = () => app.branch();
  const year = () => app.year();
  const forms = () => app.yearForms();
  const toggle = (id: SectionId) => {
    const on = !shared.open(id);
    setSectionOpen(id, on);
    if (!on && s.edit()?.sec === id) s.cancelEdit();
    if (!on && id === "facts") s.cancelFactEdit();
    if (!on && id === "inbox") s.inbox.set(null);
  };
  const inheritedCount = () => ADDRESS_FIELDS.filter(([f]) => inherits(f)).length;
  return (
    <View testID="tp-profile-tab" class="w-full">
      <If when={app.years().length > 0}>
        <View class="mb-4 w-full flex-row">
          <YearSegments testID="tp-profile-years" />
        </View>
      </If>
      <ReplaceBanner />
      <ShareCard />
      <VerificationActionCard />
      <VerificationFailureCard />
      <VerificationStatusCard />
      <DisclosureGroup testID="tp-profile">
        <Disclosure
          testID="tp-sec-taxpayer"
          title="Taxpayer"
          meta="Shared by every branch"
          open={shared.open("taxpayer")}
          onToggle={() => toggle("taxpayer")}
          onEdit={() => s.startEdit("taxpayer")}
          editing={s.edit()?.sec === "taxpayer"}
        >
          <EditableBody s={s} sec="taxpayer" read={<TaxpayerRead s={s} />} />
        </Disclosure>
        <Disclosure
          testID="tp-sec-branch"
          title="Registered activity"
          meta={`${b()?.is_head_office ? "Head office" : `Branch ${b()?.code}`}${year() ? ` · ${year()}` : ""}`}
          open={shared.open("branch")}
          onToggle={() => toggle("branch")}
          onEdit={() => s.startEdit("branch")}
          editing={s.edit()?.sec === "branch"}
        >
          <EditableBody s={s} sec="branch" read={<ActivityRead s={s} />} />
        </Disclosure>
        <Disclosure
          testID="tp-sec-taxtypes"
          title={year() ? `Tax types · your forms for ${year()}` : "Tax types · your forms"}
          meta={year() ? plural(forms().length, "form") : "Add a tax year first"}
          open={shared.open("taxtypes")}
          onToggle={() => toggle("taxtypes")}
        >
          <TaxTypesBody s={s} />
        </Disclosure>
        <Disclosure testID="tp-sec-facts" title="Facts your forms use" meta={factsSummary(s)} open={shared.open("facts")} onToggle={() => toggle("facts")}>
          <FactsBody s={s} />
        </Disclosure>
        <Disclosure
          testID="tp-sec-address"
          title="Address and contact"
          meta={addressMeta(Boolean(b()?.is_head_office), inheritedCount())}
          open={shared.open("address")}
          onToggle={() => toggle("address")}
          onEdit={() => s.startEdit("address")}
          editing={s.edit()?.sec === "address"}
        >
          <EditableBody s={s} sec="address" read={<AddressRead />} />
        </Disclosure>
        <Disclosure testID="tp-sec-inbox" title="Confirmation inbox" meta={inboxMeta(store.inboxState(b()?.tin))} open={shared.open("inbox")} onToggle={() => toggle("inbox")}>
          <InboxBody s={s} />
        </Disclosure>
        <Disclosure testID="tp-sec-agent" title="Agent filing" meta={agentMeta(store.sendGrants(b()?.tin))} open={shared.open("agent")} onToggle={() => toggle("agent")}>
          <AgentBody />
        </Disclosure>
      </DisclosureGroup>
      <ClientPinCard />
      <If when={canRemove()}>
        <RemoveCard s={s} />
      </If>
      <If when={app.layout.narrow()}>
        <Sheet
          testID="tp-edit-sheet"
          open={s.edit() !== null}
          onOpenChange={(o) => {
            if (!o) s.cancelEdit();
          }}
          title={TITLES[s.edit()?.sec ?? "taxpayer"]}
          footer={<EditActions s={s} />}
        >
          <If when={s.edit()}>
            <View testID="tp-edit-sheet-body" class="w-full">
              <SectionEditor s={s} />
            </View>
          </If>
        </Sheet>
      </If>
    </View>
  );
}
