// The tax-profile verification status card: the only place a needs-a-fix reason is written out.
// It reads the detailed row once per account profile id and can replace one paper in memory-to-server flow.
import type { JSX } from "nsh";
import { effect, Image, Picker, signal, View } from "nsh";
import { bir, type VerificationProfile } from "../../bir";
import { errorText } from "../../lib/errors";
import { app, toast } from "../../shell";
import { AppButton, Card, Dialog, Text } from "../../ui";
import { failedVerification, paperFromFile, PAPER_LABEL, requiredPaperKinds, setFailedVerification, type PaperKind, type TaxpayerKind } from "./verification";
import { refreshTins, tinRow } from "./tins";

const MAX_PAPER_BYTES = 10 * 1024 * 1024;

function inferredFixKind(detail: VerificationProfile | null, type: string): PaperKind | null {
  if (!detail) return null;
  if (detail.fix_reasons.some((reason) => reason.code === "authority_missing")) return "authority";
  const business = type !== "Individual";
  const required = requiredPaperKinds(type as TaxpayerKind, business);
  const missing = required.filter((kind) => !detail.documents.some((document) => document.kind === kind));
  return missing.length === 1 ? missing[0] : null;
}


/** Window-memory retry card after the local profile was created but its papers could not be sent. */
export function VerificationFailureCard(): JSX.Element {
  const busy = signal(false);
  const failure = () => failedVerification();

  async function retry(): Promise<void> {
    const current = failure();
    if (!current) return;
    busy.set(true);
    current.draft.patch({ sending: true, failure: null });
    try {
      await bir.create_verify_tin(current.tinFull, current.draft.input(current.business));
      await refreshTins(0);
      setFailedVerification(null);
      toast("Sent for review.", "circle-check");
    } catch (error) {
      current.draft.patch({ sending: false, failure: errorText(error) });
    } finally {
      busy.set(false);
    }
  }

  return (
    <If when={failure() !== null}>
      <Card testID="tp-verification-failure" class="mt-4 gap-3 py-4">
        <View class="gap-1">
          <Text variant="emph" tone="danger">Couldn't send for review. Try again</Text>
          <If when={failure()?.draft.state().failure}>
            <Text variant="meta" tone="fg2">{failure()?.draft.state().failure ?? ""}</Text>
          </If>
        </View>
        <View class="gap-2" testID="tp-verification-failure-papers">
          <Each of={failure()?.draft.papers() ?? []} key={(paper) => paper.kind}>
            {(paper) => (
              <View class="flex-row items-center gap-2">
                <If
                  when={paper().previewUrl}
                  else={<Text variant="meta" testID={`tp-failure-doc-${paper().kind}`}>PDF</Text>}
                >
                  <Image src={paper().previewUrl ?? ""} class="size-8 rounded-(--radius-row) object-cover" testID={`tp-failure-thumb-${paper().kind}`} />
                </If>
                <Text variant="meta" tone="fg2">{`${PAPER_LABEL[paper().kind]} · ${paper().filename}`}</Text>
              </View>
            )}
          </Each>
        </View>
        <View class="flex-row gap-2">
          <AppButton label={busy() ? "Sending…" : "Try again"} variant="primary" disabled={busy()} testID="tp-verification-retry" onPress={() => void retry()} />
          <AppButton
            label="Remove photos"
            variant="ghost"
            testID="tp-verification-forget"
            onPress={() => {
              failure()?.draft.hardReset();
              setFailedVerification(null);
            }}
          />
        </View>
      </Card>
    </If>
  );
}

/** The status card under the profile header. The header's compact chip stays the only status in the header itself. */
export function VerificationStatusCard(): JSX.Element {
  const detail = signal<VerificationProfile | null>(null);
  const readError = signal<string | null>(null);
  const chooseKind = signal(false);
  const busy = signal<PaperKind | null>(null);
  const writeError = signal<string | null>(null);
  let asked: string | null = null;

  const row = () => {
    const taxpayer = app.taxpayer();
    const branch = app.branch();
    return taxpayer && branch ? tinRow(taxpayer.tin_root, branch.code) : null;
  };

  effect(() => {
    const profileId = row()?.profile_id;
    const key = `${profileId ?? ""}:${row()?.state ?? ""}`;
    if (!profileId || asked === key) return;
    asked = key;
    void (async () => {
      try {
        detail.set(await bir.verification_profile(profileId));
        readError.set(null);
      } catch (error) {
        readError.set(errorText(error));
      }
    })();
  });

  async function replacePaper(kind: PaperKind): Promise<void> {
    const taxpayer = app.taxpayer();
    const branch = app.branch();
    const profileId = row()?.profile_id;
    if (!taxpayer || !branch || !profileId) return;
    chooseKind.set(false);
    busy.set(kind);
    writeError.set(null);
    try {
      let file: File | null = null;
      let fallback = `${kind}.jpg`;
      if (kind === "selfie") {
        const images = await Picker.pickImages({ maxDimension: 2048, quality: 0.88 });
        file = images[0]?.file ?? null;
      } else {
        const files = await Picker.pickFiles({
          maxSize: MAX_PAPER_BYTES,
          filters: [{ name: "Photos and PDFs", extensions: ["jpg", "jpeg", "png", "webp", "heic", "pdf"] }],
        });
        if (files[0]?.status === "tooLarge") throw new Error("Each photo or PDF can be 10 MB at most.");
        file = files[0]?.file ?? null;
        fallback = files[0]?.name ?? fallback;
      }
      if (!file) return;
      const paper = await paperFromFile(kind, file, fallback);
      if (paper.size > MAX_PAPER_BYTES) throw new Error("Each photo or PDF can be 10 MB at most.");
      await bir.create_verify_tin(`${taxpayer.tin_root}${branch.code}`, {
        profile_id: profileId,
        business: taxpayer.taxpayer_type !== "Individual",
        papers: [
          {
            kind: paper.kind,
            filename: paper.filename,
            content_type: paper.contentType,
            data_base64: paper.dataBase64 ?? "",
          },
        ],
      });
      await refreshTins(0);
      detail.set(await bir.verification_profile(profileId));
      toast("Sent for review again.", "circle-check");
    } catch (error) {
      writeError.set(errorText(error));
    } finally {
      busy.set(null);
    }
  }

  const fixKind = () => inferredFixKind(detail(), app.taxpayer()?.taxpayer_type ?? "Individual");
  const reasons = () => detail()?.fix_reasons ?? [];

  return (
    <If when={row()?.state === "fix"}>
      <Card testID="tp-verification-status" class="mt-4 gap-3 py-4">
        <View class="gap-1">
          <Text variant="emph" tone="danger">Needs a fix</Text>
          <If when={reasons().length > 0}>
            <View class="gap-2" style={{ maxWidth: 300 }}>
              <Each of={reasons()} key={(reason) => `${reason.code}-${reason.message}`}>
                {(reason) => (
                  <View class="gap-0.5">
                    <Text variant="metaStrong">{reason().label}</Text>
                    <Text variant="meta" tone="fg2" testID="tp-verification-fix-reason">{reason().message}</Text>
                  </View>
                )}
              </Each>
            </View>
          </If>
          <If when={!reasons().length && row()?.message}>
            <View style={{ maxWidth: 300 }}>
              <Text variant="meta" tone="fg2" testID="tp-verification-fix-reason">{row()?.message}</Text>
            </View>
          </If>
          <If when={detail()?.fix_note}>
            <View style={{ maxWidth: 300 }}>
              <Text variant="meta" tone="fg3" testID="tp-verification-fix-note">{detail()?.fix_note}</Text>
            </View>
          </If>
          <If when={readError()}>
            <Text variant="meta" tone="danger">{readError()}</Text>
          </If>
        </View>
        <View class="flex-row items-center gap-2">
          <AppButton
            label={busy() ? "Sending…" : "Fix it"}
            size="sm"
            variant="primary"
            testID="tp-verification-fix"
            disabled={busy() !== null}
            onPress={() => {
              const kind = fixKind();
              if (kind) void replacePaper(kind);
              else chooseKind.set(true);
            }}
          />
          <If when={writeError()}>
            <Text variant="meta" tone="danger" testID="tp-verification-write-error">{writeError()}</Text>
          </If>
        </View>
      </Card>
      <Dialog open={chooseKind()} onOpenChange={(open) => !open && chooseKind.set(false)} testID="tp-verification-fix-kind" width={390}>
        <View class="gap-4 p-4">
          <Text variant="emph">Which paper needs replacing?</Text>
          <View class="gap-2">
            <Each of={requiredPaperKinds((app.taxpayer()?.taxpayer_type ?? "Individual") as TaxpayerKind, app.taxpayer()?.taxpayer_type !== "Individual")} key={(kind) => kind}>
              {(kind) => <AppButton label={PAPER_LABEL[kind()]} testID={`tp-verification-fix-${kind()}`} onPress={() => void replacePaper(kind())} />}
            </Each>
          </View>
        </View>
      </Dialog>
    </If>
  );
}
