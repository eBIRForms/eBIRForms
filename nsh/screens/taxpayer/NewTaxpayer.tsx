// New taxpayer (old renderNewTaxpayer): the 9-digit TIN, the type, the registered name, "Start from" (nothing, a setup
// for the type, or a copy of a taxpayer I have), the head office's address and contact. A field shows its error once
// it was left (the TIN once all 9 digits are in), every field after the first Create, and what the host answered.
import type { JSX } from "nsh";
import { batch, openUrl, signal, untracked, View } from "nsh";
import type { Taxpayer } from "../../bir";
import { errorText } from "../../lib/errors";
import { app, back, go, replace, store, toast } from "../../shell";
import { bir } from "../../bir";
import { AppButton, Dialog, DigitCells, Dropdown, Field, FieldCell, FieldGrid, FormActions, PageHeader, Text, TextField } from "../../ui";
import { SearchPick } from "../form/controls";
import { startFromChoice } from "./actions";
import { emptyNewTaxpayer, newTaxpayerErrors, newTaxpayerProblems, startHint, startYear, TAXPAYER_TYPES, type NewTaxpayerDraft } from "./logic";
import { knownRdo } from "./page";
import { pickOptions } from "./ProfileTab";
import { refreshTins } from "./tins";
import { createVerifyDraft, setFailedVerification, type TaxpayerKind } from "./verification";
import { VerifyTinSection } from "./VerificationSection";

type TextKey = "name" | "registered_address" | "phone" | "email";

/** The card the New taxpayer and New branch forms sit in. */
export function FormCard(props: { testID: string; error?: string | null; children?: JSX.Element; actions?: JSX.Element }) {
  return (
    <View testID={props.testID} class="mt-7 w-full rounded-(--radius-card) border border-border p-4 wide:p-5">
      {props.children}
      <If when={props.error}>
        <Text variant="meta" tone="danger" class="mt-4" testID={`${props.testID}-error`}>{props.error as string}</Text>
      </If>
      {props.actions}
    </View>
  );
}

export function NewTaxpayerPage() {
  if (app.session().kind === "taxpayer") {
    return (
      <View testID="new-tp-refused" class="gap-4">
        <PageHeader title="New tax profile" />
        <Text>A client cannot add a tax profile. Sign in as the owner or the help desk admin.</Text>
      </View>
    );
  }
  const n = signal<NewTaxpayerDraft>(emptyNewTaxpayer());
  const verifyDraft = createVerifyDraft();
  const verifyBusiness = signal(false);
  const switchAsk = signal<null | { apply: () => void; business: boolean }>(null);
  const switching = signal(false);
  untracked(() => app.closePanel());
  // A type change resets "Start from": a setup or a taxpayer of the old type does not fit the new one.
  const set = (patch: Partial<NewTaxpayerDraft>, key?: string) => {
    const cur = n();
    const hostErrors = { ...cur.hostErrors };
    if (key) delete hostErrors[key];
    n.set({ ...cur, ...patch, hostErrors, error: null });
  };
  const touch = (key: string) => {
    const cur = n();
    if (!cur.touched.includes(key)) n.set({ ...cur, touched: [...cur.touched, key] });
  };
  const problems = () => newTaxpayerProblems(n(), store.taxpayers(), knownRdo);
  const errors = () => newTaxpayerErrors(n(), problems());
  const setups = () => store.setups(n().type);
  const branches = () => {
    const out: { value: string; label: string }[] = [];
    for (const t of app.taxpayers()) {
      if (t.taxpayer_type !== n().type) continue;
      for (const b of t.branches) out.push({ value: b.tin, label: t.branches.length > 1 ? `${t.name} · ${b.name}` : t.name });
    }
    return out;
  };
  const startOptions = () => {
    const options = [
      { value: "none", label: "Nothing yet: I choose the forms" },
      ...setups().map((x) => ({ value: `setup:${x.id}`, label: x.built_in ? x.name : `${x.name} (yours)` })),
    ];
    if (branches().length) options.push({ value: "copy", label: "Same as a taxpayer I have…" });
    return options;
  };
  const start = () => (startOptions().some((o) => o.value === n().start) ? n().start : "none");
  const year = () => startYear(start(), n().from ? store.taxYears(n().from) : null);
  const chosen = () => (start().startsWith("setup:") ? setups().find((x) => `setup:${x.id}` === start()) ?? null : null);
  const verifyingKind = () => n().type !== "Individual" || verifyBusiness();
  const verifyState = () => {
    if (!verifyDraft.hasAny()) return "none";
    if (verifyDraft.allRequired(n().type as TaxpayerKind, verifyingKind())) return "all";
    return "some";
  };

  function applyType(type: Taxpayer["taxpayer_type"]): void {
    set({ type, start: "none", from: null });
    verifyBusiness.set(type !== "Individual");
    verifyDraft.clear();
  }

  async function performSwitch(pending: { apply: () => void; business: boolean }): Promise<void> {
    if (switching()) return;
    switching.set(true);
    try {
      const replacement = await verifyDraft.replaceRemoteProfile(`${n().tin}00000`, pending.business, n().name);
      if (replacement && !replacement.deleted) {
        if (replacement.needs_website && replacement.my_tins_url) void openUrl(replacement.my_tins_url);
        verifyDraft.patch({
          error: replacement.needs_website
            ? "Remove the old TIN row on My TINs, then switch again."
            : replacement.error ?? "The old TIN row could not be removed.",
        });
        return;
      }
      const replacementError = replacement?.error ?? null;
      pending.apply();
      if (replacementError) {
        verifyDraft.patch({ error: `The old TIN row was removed, but its replacement was not made: ${replacementError}` });
      }
    } catch (error) {
      verifyDraft.patch({ error: errorText(error) });
    } finally {
      switching.set(false);
    }
  }

  function askType(type: Taxpayer["taxpayer_type"]): void {
    if (type === n().type) return;
    const pending = { apply: () => applyType(type), business: type !== "Individual" };
    if (verifyDraft.hasAny()) switchAsk.set(pending);
    else void performSwitch(pending);
  }

  function askBusiness(business: boolean): void {
    if (business === verifyBusiness()) return;
    const pending = {
      apply: () => {
        verifyBusiness.set(business);
        verifyDraft.clear();
      },
      business,
    };
    if (verifyDraft.hasAny()) switchAsk.set(pending);
    else void performSwitch(pending);
  }

  async function confirmSwitch(): Promise<void> {
    const pending = switchAsk();
    if (!pending) return;
    await performSwitch(pending);
    switchAsk.set(null);
  }

  async function create(): Promise<void> {
    const cur = { ...n(), start: start(), submitted: true, error: null };
    n.set(cur);
    if (Object.keys(newTaxpayerProblems(cur, store.taxpayers(), knownRdo)).length) return;
    const name = cur.name.trim();
    // A failed send leaves the just-created local profile in place. Pressing Create and verify again retries
    // the account work only; it must not create the profile twice.
    const alreadyCreated = Boolean(verifyDraft.state().failure) && store.taxpayers().some((taxpayer) => taxpayer.tin_root === cur.tin);
    if (!alreadyCreated) {
      try {
        store.write("create_taxpayer", {
          tin_root: cur.tin,
          name,
          taxpayer_type: cur.type,
          head_office: {
            registered_address: cur.registered_address.trim(),
            zip_code: cur.zip_code.trim(),
            rdo_code: cur.rdo_code.trim(),
            phone: cur.phone.trim(),
            email: cur.email.trim(),
          },
        });
      } catch (e) {
        const text = errorText(e);
        if (/\bTIN\b/i.test(text)) n.set({ ...cur, hostErrors: { ...cur.hostErrors, tin: text } });
        else n.set({ ...cur, error: text });
        return;
      }
    }
    app.selectTaxpayer(cur.tin, { quiet: true });
    const headTin = `${cur.tin}00000`;
    const sentForReview = verifyState() === "all";
    if (sentForReview) {
      verifyDraft.patch({ sending: true, failure: null });
      try {
        await bir.create_verify_tin(headTin, verifyDraft.input(verifyingKind()));
      } catch (e) {
        const text = errorText(e);
        verifyDraft.patch({ sending: false, failure: text });
        // The local profile stands either way. The filled papers stay in this window's memory for a retry on the profile page.
        setFailedVerification({ draft: verifyDraft, tinFull: headTin, business: verifyingKind() });
        replace("profile");
        toast(`Couldn't send for review. Try again.${cur.start !== "none" ? " The tax year was not added." : ""}`, "triangle-alert");
        return;
      }
      verifyDraft.patch({ sending: false });
      setFailedVerification(null);
    }
    let startError: string | null = null;
    if (cur.start !== "none") {
      const y = startYear(cur.start, cur.from ? store.taxYears(cur.from) : null);
      try {
        if (cur.start === "copy") {
          const source = app.taxpayers().find((t) => t.tin_root === String(cur.from).slice(0, 9));
          startFromChoice("copy", headTin, y, { from: cur.from as string, label: `Same as ${source ? source.name : "the taxpayer"}` });
        } else {
          const id = cur.start.replace(/^setup:/, "");
          const setup = store.setups(cur.type).find((x) => x.id === id);
          startFromChoice("setup", headTin, y, { id, label: setup ? setup.name : "The setup" });
        }
        app.selectYear(y);
        replace("forms");
        if (sentForReview) {
          void refreshTins(0).catch(() => null);
          toast(`${name} added and sent for review.`);
        }
        return;
      } catch (e) {
        startError = errorText(e);
      }
    }
    // In place of this form, not after it: the taxpayer exists now, and Back must not return to the form that made it.
    replace("forms", { addYear: true });
    if (sentForReview) void refreshTins(0).catch(() => null);
    if (startError) {
      const added = sentForReview ? `${name} added and sent for review` : `${name} added`;
      toast(`${added}, but it did not start from your choice: ${startError}`, "triangle-alert");
    } else {
      toast(sentForReview ? `${name} added and sent for review. Add a tax year to choose its forms.` : `${name} added. Add a tax year to choose its forms.`);
    }
  }

  const text = (key: TextKey, label: string, full?: boolean, placeholder?: string) => (
    <FieldCell full={full}>
      <Field label={label} error={errors()[key]}>
        <TextField
          testID={`new-tp-${key}`}
          accessibilityLabel={label}
          placeholder={placeholder}
          value={n()[key]}
          onChange={(v) => set({ [key]: v } as Partial<NewTaxpayerDraft>, key)}
          onBlur={() => touch(key)}
          error={Boolean(errors()[key])}
        />
      </Field>
    </FieldCell>
  );
  const pick = (key: "zip_code" | "rdo_code", label: string) => (
    <FieldCell>
      <Field label={label} error={errors()[key]}>
        <SearchPick
          testID={`new-tp-${key}`}
          label={label}
          options={pickOptions(key)}
          searchKeyboard={key === "zip_code" ? "digits-first" : "default"}
          value={n()[key]}
          onPick={(v) => {
            batch(() => {
              set({ [key]: v } as Partial<NewTaxpayerDraft>, key);
              touch(key);
            });
          }}
          error={Boolean(errors()[key])}
        />
      </Field>
    </FieldCell>
  );
  return (
    <View testID="new-tp" class="w-full">
      <PageHeader
        title="New tax profile"
        lede="The 9-digit TIN, the registered name and the head office's address. Branches inherit the address unless you change it."
      />
      <FormCard
        testID="new-tp-card"
        error={n().error}
        actions={
          <FormActions
            testID="new-tp"
            saveLabel={verifyState() === "all" ? "Create and verify" : "Create taxpayer"}
            saveDisabled={verifyState() === "some" || verifyDraft.state().sending}
            onSaveDisabledPress={() => verifyDraft.revealMissing()}
            onCancel={() => {
              if (!back()) go("home");
            }}
            onSave={() => void create()}
          />
        }
      >
        <FieldGrid>
          <FieldCell>
            <Field label="TIN" error={errors().tin}>
              <DigitCells
                testID="new-tp-tin"
                label="TIN"
                length={9}
                groups={3}
                value={n().tin}
                onChange={(d) => set({ tin: d }, "tin")}
                onBlur={() => touch("tin")}
                error={Boolean(errors().tin)}
              />
            </Field>
          </FieldCell>
          <FieldCell>
            <Field label="Taxpayer type">
              <View class="w-full flex-row">
                <Dropdown
                  testID="new-tp-type"
                  label="Taxpayer type"
                  width={220}
                  options={TAXPAYER_TYPES.map((x) => ({ value: x, label: x }))}
                  value={n().type}
                  onChange={(v) => askType(v as Taxpayer["taxpayer_type"])}
                />
              </View>
            </Field>
          </FieldCell>
          {text("name", "Registered name", true, "As registered with BIR")}
          <FieldCell full>
            <Field label="Start from">
              <View class="w-full flex-row">
                <Dropdown
                  testID="new-tp-start"
                  label="Start from"
                  width={300}
                  options={startOptions()}
                  value={start()}
                  onChange={(v) => set({ start: v, from: v === "copy" ? n().from : null })}
                />
              </View>
            </Field>
            <Text variant="meta" tone="fg3" class="mt-1" testID="new-tp-start-hint">{startHint(chosen(), start(), year())}</Text>
          </FieldCell>
          <If when={start() === "copy"}>
            <FieldCell full>
              <Field label="Copy from" error={errors().from}>
                <View class="w-full flex-row">
                  <Dropdown testID="new-tp-from" label="Copy from" width={300} options={branches()} value={n().from} onChange={(v) => set({ from: v }, "from")} error={Boolean(errors().from)} />
                </View>
              </Field>
            </FieldCell>
          </If>
          {text("registered_address", "Head-office address", true)}
          {pick("zip_code", "ZIP code")}
          {pick("rdo_code", "RDO")}
          {text("phone", "Phone")}
          {text("email", "Email", false, "name@example.com")}
        </FieldGrid>
        <VerifyTinSection
          draft={verifyDraft}
          type={n().type as TaxpayerKind}
          business={verifyBusiness()}
          tin={n().tin}
          registeredName={n().name}
          onBusiness={askBusiness}
        />
      </FormCard>
      <Dialog open={switchAsk() !== null} onOpenChange={(open) => !open && switchAsk.set(null)} testID="verify-switch-dialog" width={390}>
        <View class="gap-4 p-4">
          <Text variant="emph">Switching clears the photos you added. Switch?</Text>
          <View class="flex-row justify-end gap-2">
            <AppButton label="Cancel" variant="ghost" testID="verify-switch-cancel" onPress={() => switchAsk.set(null)} />
            <AppButton
              label="Switch"
              variant="danger"
              testID="verify-switch-confirm"
              onPress={() => void confirmSwitch()}
            />
          </View>
        </View>
      </Dialog>
    </View>
  );
}
