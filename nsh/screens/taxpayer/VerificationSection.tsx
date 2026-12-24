// The optional "Verify this TIN" section of New tax profile: its paper tiles, phone camera path,
// desktop file picker and phone hand-off QR. The draft object owns the bytes; this component only drives pickers.
import type { JSX, ViewRef } from "nsh";
import { cleanup, Clipboard, Image, platform, signal, View } from "nsh";
import { bir } from "../../bir";
import { errorText } from "../../lib/errors";
import { ownScreens, systemCameraAvailable, toast } from "../../shell";
import { AppButton, Dialog, Icon, PressCard, PressCell, Segmented, Text } from "../../ui";
import { TOUCH } from "../../ui/look";
import {
  handoffPaperKinds,
  PAPER_LABEL,
  paperAddHint,
  paperFromFile,
  requiredPaperKinds,
  visiblePaperKinds,
  type PaperKind,
  type TaxpayerKind,
  type VerifyDraft,
} from "./verification";

const MAX_PAPER_BYTES = 10 * 1024 * 1024;

function paperNoun(kind: PaperKind): string {
  return kind === "form_2303" || kind === "authority" ? "document" : "photo";
}

/** One tile: dashed and quiet when empty, a thumbnail or document row with Replace/Remove when filled. */
function PaperTile(props: {
  kind: PaperKind;
  draft: VerifyDraft;
  missing: boolean;
  testID: string;
  tileRef?: (ref: ViewRef) => void;
  onAdd: () => void;
  onRemove: () => void;
}) {
  const paper = () => props.draft.paper(props.kind);
  const label = () => PAPER_LABEL[props.kind];
  const filled = () => Boolean(paper());
  const border = () => (props.missing && !filled() ? "border-danger border-dashed" : filled() ? "border-border" : "border-dashed");
  return (
    <View ref={props.tileRef} testID={props.testID} class="min-w-0 flex-1" style={{ minWidth: 220 }}>
      <If
        when={filled()}
        else={
          <PressCard
            label={`Add ${label()}`}
            testID={`${props.testID}-add`}
            class={`items-center justify-center gap-2 ${border()}`}
            style={{ minHeight: TOUCH ? 132 : 112 }}
            onPress={props.onAdd}
          >
            <Icon name="upload" tone={props.missing ? "danger" : "fg3"} />
            <Text variant="metaStrong" tone={props.missing ? "danger" : "fg2"}>{label()}</Text>
            <Text variant="meta" tone={props.missing ? "danger" : "fg3"} testID={`${props.testID}-add-hint`}>
              {props.missing ? "Required" : paperAddHint(TOUCH)}
            </Text>
          </PressCard>
        }
      >
        <View class={`gap-2 rounded-(--radius-card) border bg-card p-3 ${border()}`} style={{ minHeight: TOUCH ? 132 : 112 }}>
          <View class="flex-row items-center gap-2">
            <If
              when={paper()?.previewUrl}
              else={
                <View class="size-11 shrink-0 items-center justify-center rounded-(--radius-row) bg-hover">
                  <Icon name={paper()?.contentType === "application/pdf" ? "file-text" : paper()?.remote ? "check" : "user"} tone="fg2" />
                </View>
              }
            >
              <Image src={paper()?.previewUrl ?? ""} class="size-11 rounded-(--radius-row) object-cover" testID={`${props.testID}-thumb`} />
            </If>
            <View class="min-w-0 flex-1">
              <View class="flex-row items-center gap-1.5">
                <Icon name="circle-check" size={14} tone="success" />
                <Text variant="metaStrong" lines={1}>{label()}</Text>
              </View>
              <Text variant="meta" tone="fg3" lines={1} testID={`${props.testID}-filename`}>
                {paper()?.contentType === "application/pdf"
                  ? `${paper()?.filename ?? ""}${paper()?.pages ? ` · ${paper()?.pages} page${paper()?.pages === 1 ? "" : "s"}` : ""}`
                  : paper()?.filename ?? ""}
              </Text>
            </View>
          </View>
          <View class="flex-row gap-2">
            <AppButton label="Replace" size="sm" testID={`${props.testID}-replace`} onPress={props.onAdd} />
            <AppButton label="Remove" size="sm" variant="ghost" testID={`${props.testID}-remove`} onPress={props.onRemove} />
          </View>
        </View>
      </If>
    </View>
  );
}

export function VerifyTinSection(props: {
  draft: VerifyDraft;
  type: TaxpayerKind;
  business: boolean;
  tin: string;
  registeredName: string;
  onBusiness: (business: boolean) => void;
}) {
  const methodFor = signal<PaperKind | null>(null);
  const removeFor = signal<PaperKind | null>(null);
  const handoffVisible = signal(false);
  const handoffBusy = signal(false);
  const refs: Partial<Record<PaperKind, ViewRef>> = {};
  let polling: ReturnType<typeof setInterval> | undefined;

  const state = () => props.draft.state();
  const business = () => props.type !== "Individual" || props.business;
  const required = () => requiredPaperKinds(props.type, business());
  const visible = () => {
    const kinds = visiblePaperKinds(props.type, business());
    if (!business() && state().nationalOpen) kinds.push("national_id");
    return kinds;
  };
  const missing = () => props.draft.missing(props.type, business());
  const partial = () => props.draft.partial(props.type, business());

  function stopPolling(): void {
    if (polling) clearInterval(polling);
    polling = undefined;
  }
  cleanup(stopPolling);

  function revealFirstMissing(): void {
    const first = missing()[0];
    if (first) refs[first]?.reveal({ vertical: "nearest", animated: true });
  }
  props.draft.setRevealMissing(revealFirstMissing);

  async function acceptFile(kind: PaperKind, file: File, fallbackName: string): Promise<void> {
    try {
      const paper = await paperFromFile(kind, file, fallbackName);
      if (paper.size > MAX_PAPER_BYTES) {
        props.draft.patch({ error: "Each photo or PDF can be 10 MB at most." });
        return;
      }
      if (kind === "selfie" && paper.contentType === "application/pdf") {
        props.draft.patch({ error: "The selfie must be a photo, not a PDF." });
        return;
      }
      props.draft.setPaper(paper);
    } catch (error) {
      props.draft.patch({ error: errorText(error) });
    }
  }

  async function chooseFiles(kind: PaperKind): Promise<void> {
    methodFor.set(null);
    try {
      if (kind === "selfie") {
        const images = await ownScreens.pickImages({ maxDimension: 2048, quality: 0.88 });
        const first = images[0];
        if (first?.file) await acceptFile(kind, first.file, "selfie.jpg");
        return;
      }
      const files = await ownScreens.pickFiles({
        maxSize: MAX_PAPER_BYTES,
        filters: [{ name: "Photos and PDFs", extensions: ["jpg", "jpeg", "png", "webp", "heic", "pdf"] }],
      });
      const first = files[0];
      if (!first) return;
      if (first.status === "tooLarge" || !first.file) {
        props.draft.patch({ error: "Each photo or PDF can be 10 MB at most." });
        return;
      }
      await acceptFile(kind, first.file, first.name);
    } catch (error) {
      props.draft.patch({ error: errorText(error) });
    }
  }

  async function takeCamera(kind: PaperKind): Promise<void> {
    methodFor.set(null);
    try {
      if (await systemCameraAvailable()) {
        const photo = await ownScreens.takePhoto({ maxDimension: 2048, quality: 0.88 });
        if (photo?.file) {
          await acceptFile(kind, photo.file, `${kind}.jpg`);
          return;
        }
        return;
      }
      // Simulator and devices without a camera still need a truthful path: the system's file/photo picker,
      // never a fake viewfinder. The custom guide frame is reported as a kit gap.
      await chooseFiles(kind);
    } catch (error) {
      props.draft.patch({ error: errorText(error) });
    }
  }

  function pressTile(kind: PaperKind): void {
    if (platform.os === "ios" || platform.os === "android") {
      void takeCamera(kind);
    } else {
      methodFor.set(kind);
    }
  }

  async function startHandoff(): Promise<void> {
    const kind = methodFor();
    if (!kind) return;
    if (props.tin.replace(/\D/g, "").length !== 9) {
      props.draft.patch({ handoffError: "Enter the 9-digit TIN first." });
      return;
    }
    if (!props.registeredName.trim()) {
      props.draft.patch({ handoffError: "Enter the registered name first." });
      return;
    }
    handoffBusy.set(true);
    props.draft.patch({ handoffError: null });
    try {
      const tinFull = `${props.tin.replace(/\D/g, "")}00000`;
      const kinds = handoffPaperKinds(
        required(),
        props.draft.papers().map((paper) => paper.kind),
        kind,
      );
      const made = await bir.create_verification_handoff(tinFull, {
        ...props.draft.input(business(), props.registeredName.trim()),
        kinds,
      });
      const svg = bir.verification_qr_svg(made.handoff.url ?? "");
      props.draft.patch({
        profileId: made.profile_id,
        handoff: made.handoff,
        handoffQrUrl: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`,
        handoffError: null,
      });
      handoffVisible.set(true);
      stopPolling();
      polling = setInterval(() => {
        void (async () => {
          try {
            const answer = await bir.poll_verification_handoff(made.profile_id);
            props.draft.patch({ handoff: answer, handoffError: null });
            for (const received of answer.received) {
              if (received in PAPER_LABEL) props.draft.markRemote(received as PaperKind);
            }
            if (answer.state === "done" || answer.state === "expired") stopPolling();
          } catch (error) {
            props.draft.patch({ handoffError: errorText(error) });
          }
        })();
      }, 2500);
    } catch (error) {
      props.draft.patch({ handoffError: errorText(error) });
    } finally {
      handoffBusy.set(false);
    }
  }

  function closeMethod(): void {
    methodFor.set(null);
    handoffVisible.set(false);
    stopPolling();
  }

  async function removeConfirmed(): Promise<void> {
    const kind = removeFor();
    if (!kind) return;
    const paper = props.draft.paper(kind);
    try {
      if (paper?.remote && state().profileId) {
        await bir.delete_verification_paper(state().profileId as string, kind);
      }
      props.draft.removePaper(kind);
      removeFor.set(null);
    } catch (error) {
      props.draft.patch({ error: errorText(error) });
      removeFor.set(null);
    }
  }

  const tile = (kind: PaperKind): JSX.Element => (
    <PaperTile
      kind={kind}
      draft={props.draft}
      missing={partial() && missing().includes(kind)}
      testID={`verify-tile-${kind}`}
      tileRef={(ref) => {
        refs[kind] = ref;
      }}
      onAdd={() => pressTile(kind)}
      onRemove={() => removeFor.set(kind)}
    />
  );

  return (
    <View testID="verify-tin" class="mt-6 gap-3 border-t border-border pt-5">
      <View class="flex-row items-baseline gap-2">
        <Text variant="emph">Verify this TIN</Text>
        <Text variant="meta" tone="fg3">Optional</Text>
      </View>
      <Text variant="meta" tone="fg2">Add both photos to send returns from the app. Skip this and you can still prepare and print; you can verify later.</Text>
      <If when={props.type === "Individual"}>
        <Segmented
          testID="verify-kind"
          label="TIN verification kind"
          wrap
          value={props.business ? "business" : "employee"}
          options={[
            { value: "employee", label: "No Form 2303 (employee)" },
            { value: "business", label: "Has a Form 2303 (business)" },
          ]}
          onChange={(value) => props.onBusiness(value === "business")}
        />
      </If>
      <If when={props.type !== "Individual"}>
        <Text variant="meta" tone="fg3" testID="verify-kind-fixed">Business verification</Text>
      </If>
      <View class="flex-row flex-wrap gap-3">
        <Each of={visible()} key={(kind) => kind}>{(kind) => tile(kind())}</Each>
      </View>
      <If when={!business() && !state().nationalOpen}>
        <PressCell
          label="+ National ID (optional, makes the check stronger)"
          testID="verify-national-open"
          class="items-center justify-center px-2 py-2"
          style={{ minHeight: 44 }}
          onPress={() => props.draft.patch({ nationalOpen: true })}
        >
          <Text variant="metaStrong" tone="fg2" class="text-center">+ National ID (optional, makes the check stronger)</Text>
        </PressCell>
      </If>
      <If when={partial()}>
        <Text variant="meta" tone="danger" testID="verify-missing-helper">{props.draft.missingHelper(props.type, business())}</Text>
      </If>
      <If when={state().error}>
        <Text variant="meta" tone="danger" testID="verify-error">{state().error as string}</Text>
      </If>
      <If when={state().failure}>
        <Text variant="meta" tone="danger" testID="verify-send-failure">{`Couldn't send for review. Try again. ${state().failure}`}</Text>
      </If>

      <Dialog open={methodFor() !== null} onOpenChange={(open) => !open && closeMethod()} testID="verify-method" width={430}>
        <View class="gap-4 p-4">
          <Text variant="emph">Add {methodFor() ? PAPER_LABEL[methodFor() as PaperKind] : "paper"}</Text>
          <If when={!handoffVisible()}>
            <View class="gap-3">
              <AppButton
                label="Use my phone"
                hint="Recommended: scan a QR code. The link works once, for 10 minutes, only for this TIN."
                variant="primary"
                testID="verify-use-phone"
                disabled={handoffBusy()}
                onPress={() => void startHandoff()}
              />
              <AppButton label="Choose files" testID="verify-choose-files" onPress={() => methodFor() && void chooseFiles(methodFor() as PaperKind)} />
              <If when={state().handoffError}>
                <Text variant="meta" tone="danger" testID="verify-handoff-error">{state().handoffError as string}</Text>
              </If>
            </View>
          </If>
          <If when={handoffVisible()}>
            <View class="items-center gap-3" testID="verify-handoff-live">
              <If when={state().handoffQrUrl}>
                <Image src={state().handoffQrUrl ?? ""} testID="verify-handoff-qr" style={{ width: 220, height: 220 }} />
              </If>
              <Text variant="meta" tone="fg2" class="text-center">Scan with your phone's camera. The link works once, for 10 minutes, only for this TIN. No sign-in needed on the phone.</Text>
              <Text variant="meta" tone="fg3" testID="verify-handoff-url">{state().handoff?.url ?? ""}</Text>
              <Text variant="metaStrong" testID="verify-handoff-state">
                {state().handoff?.state === "opened"
                  ? "Your phone opened the link."
                  : state().handoff?.state === "done"
                    ? "The phone finished."
                    : state().handoff?.state === "expired"
                      ? "This link expired."
                      : "Waiting for your phone…"}
              </Text>
              <If when={(state().handoff?.received.length ?? 0) > 0}>
                <Text variant="meta" tone="success" testID="verify-handoff-received">{`Received: ${(state().handoff?.received ?? []).map((kind) => PAPER_LABEL[kind as PaperKind] ?? kind).join(", ")}`}</Text>
              </If>
              <If when={state().handoffError}>
                <Text variant="meta" tone="danger">{state().handoffError as string}</Text>
              </If>
              <View class="flex-row gap-2">
                <AppButton
                  label="Copy link"
                  size="sm"
                  testID="verify-copy-link"
                  onPress={() => {
                    const url = state().handoff?.url;
                    if (url) {
                      Clipboard.writeText(url).then(() => toast("Phone link copied."), () => undefined);
                    }
                  }}
                />
                <AppButton label="Close" size="sm" variant="ghost" testID="verify-handoff-close" onPress={closeMethod} />
              </View>
            </View>
          </If>
        </View>
      </Dialog>

      <Dialog open={removeFor() !== null} onOpenChange={(open) => !open && removeFor.set(null)} testID="verify-remove-dialog" width={390}>
        <View class="gap-4 p-4">
          <Text variant="emph">Remove this photo?</Text>
          <View class="flex-row justify-end gap-2">
            <AppButton label="Cancel" variant="ghost" testID="verify-remove-cancel" onPress={() => removeFor.set(null)} />
            <AppButton label="Remove" variant="danger" testID="verify-remove-confirm" onPress={() => void removeConfirmed()} />
          </View>
        </View>
      </Dialog>
    </View>
  );
}

export type { JSX };
