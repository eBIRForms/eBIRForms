// The tax-profile verification status card: the only place a needs-a-fix reason is written out.
// It reads the detailed row once per account profile id and can replace one paper in memory-to-server flow.
import type { JSX } from "nsh";
import { effect, Image, signal, View } from "nsh";
import { bir, type TinStatusRow, type VerificationProfile } from "../../bir";
import { isoDate } from "../../lib/dates";
import { errorText } from "../../lib/errors";
import { app, ownScreens, toast } from "../../shell";
import { AppButton, Card, Dialog, Text } from "../../ui";
import { failedVerification, paperFromFile, PAPER_LABEL, requiredPaperKinds, setFailedVerification, type PaperKind, type TaxpayerKind } from "./verification";
import { openAction, ActivateRow, RefusalRow } from "./TinChip";
import { askToFile, clearTinRefusal, refreshTins, tinAsking, tinRefusal, tinRow } from "./tins";

const MAX_PAPER_BYTES = 10 * 1024 * 1024;

function detailRequiredKinds(detail: VerificationProfile | null, type: string): PaperKind[] {
  const business = type !== "Individual";
  const fallback = requiredPaperKinds(type as TaxpayerKind, business);
  if (!detail) return fallback;
  const kinds = new Set<PaperKind>((detail.required.length ? detail.required : fallback) as PaperKind[]);
  if (business) for (const kind of detail.required_if_company) kinds.add(kind as PaperKind);
  return [...kinds];
}

function inferredFixKind(detail: VerificationProfile | null, type: string): PaperKind | null {
  if (!detail) return null;
  if (detail.fix_reasons.some((reason) => reason.code === "authority_missing")) return "authority";
  const missing = detailRequiredKinds(detail, type).filter((kind) => !detail.documents.some((document) => document.kind === kind));
  return missing.length === 1 ? missing[0] : null;
}

function shareCardState(row: TinStatusRow | null | undefined): TinStatusRow["share"] | null {
  if (!row || row.test_only || row.share === "none") return null;
  return row.share;
}

function shareCopy(row: TinStatusRow): { title: string; text: string } {
  const asked = row.access_request?.asked_at ? isoDate(new Date(row.access_request.asked_at * 1000)) : "";
  const again = row.ask_again_at ? isoDate(new Date(row.ask_again_at * 1000)) : "";
  switch (row.share) {
    case "can_ask":
      return {
        title: "Verified by another account",
        text: "Another Buwiz account verified this TIN. You can still prepare and print. To send returns, ask its owner.",
      };
    case "asked":
      return { title: "Asked to file", text: `Waiting for the owner's answer. Asked on ${asked}.` };
    case "declined":
      return { title: "The owner declined", text: `You can ask again on ${again}.` };
    case "view":
      return {
        title: "View only",
        text: "The owner lets you prepare and print returns for this TIN, but not send them.",
      };
    case "full":
      return {
        title: "Can file",
        text: "The owner lets you prepare, print and send returns for this TIN.",
      };
    case "held":
      return {
        title: "Can't file right now",
        text: "The owner lets you file for this TIN, but sending is not available right now. Try again later.",
      };
    case "ended":
      return {
        title: "Sharing ended",
        text: "Sharing of this TIN with your account has ended.",
      };
    default:
      return { title: "", text: "" };
  }
}

/** The sharing state of a row owned elsewhere or shared with this account. It replaces the plain Not verified card. */
export function ShareCard(): JSX.Element {
  void refreshTins(60);
  const tp = () => app.taxpayer();
  const br = () => app.branch();
  const row = () => (tp() && br() ? tinRow(tp()!.tin_root, br()!.code) : undefined);
  const tinFull = () => (tp() && br() ? `${tp()!.tin_root}${br()!.code}` : "");
  const state = () => {
    const current = row();
    if (!shareCardState(current)) return null;
    try {
      if (bir.cloud_account_status().practice) return null;
    } catch {
      return null;
    }
    return current?.share ?? null;
  };
  const copy = () => (row() ? shareCopy(row()!) : { title: "", text: "" });
  const refusal = () => tinRefusal(tinFull());
  const canAsk = () => (state() === "can_ask" || state() === "ended") && Boolean(row()?.profile_id);
  return (
    <If when={state()}>
      <Card testID="tp-share" class="mt-4 gap-3 py-4">
        <View class="gap-1" style={{ maxWidth: 420 }}>
          <Text testID="tp-share-title" variant="emph">{copy().title}</Text>
          <Text testID="tp-share-text" variant="meta" tone="fg2">{copy().text}</Text>
        </View>
        <View class="flex-row flex-wrap gap-2">
          <If when={canAsk()}>
            <AppButton
              label="Ask to file"
              size="sm"
              variant="primary"
              testID="tp-share-ask"
              disabled={tinAsking(tinFull())}
              onPress={() => void askToFile(tinFull(), row()!.profile_id!)}
            />
          </If>
          <If when={row()?.server_status === "unverified" && row()?.action_url}>
            <AppButton
              label="Verify on your account"
              size="sm"
              variant="ghost"
              testID="tp-share-verify"
              onPress={() => openAction(row()!.action_url!)}
            />
          </If>
        </View>
        <If when={refusal()}>
          <View class="flex-row flex-wrap items-center gap-2">
            <Text testID="tp-share-refusal" variant="meta" tone="danger">{refusal()}</Text>
            <AppButton testID="tp-share-refusal-dismiss" label="Dismiss" size="sm" onPress={() => clearTinRefusal(tinFull())} />
          </View>
        </If>
      </Card>
    </If>
  );
}

/** The later verification entry for a profile that was created without papers. It is an action card, not a second chip. */
export function VerificationActionCard(): JSX.Element {
  void refreshTins(60);
  const tp = () => app.taxpayer();
  const br = () => app.branch();
  const row = () => (tp() && br() ? tinRow(tp()!.tin_root, br()!.code) : undefined);
  const tinFull = () => (tp() && br() ? `${tp()!.tin_root}${br()!.code}` : "");
  const serverUnverified = () => row()?.server_status === "unverified";
  const localUnverified = () => row()?.state === "not_activated" && !row()?.profile_id;
  const shared = () => shareCardState(row()) !== null;
  return (
    <If when={!shared() && (serverUnverified() || localUnverified())}>
      <Card testID="tp-verification-action" class="mt-4 gap-3 py-4">
        <View class="gap-1" style={{ maxWidth: 300 }}>
          <Text variant="emph">Not verified</Text>
          <Text variant="meta" tone="fg2">
            {serverUnverified()
              ? "You can still prepare and print. Verify this TIN on your Buwiz account to send returns from the app."
              : "You can still prepare and print. Activate this TIN to send returns from the app."}
          </Text>
          <If when={row()?.message}>
            <Text variant="meta" tone="fg3">{row()?.message}</Text>
          </If>
        </View>
        <If when={serverUnverified() && row()?.action_url}>
          <View>
            <AppButton
              label="Verify on your account"
              size="sm"
              variant="primary"
              testID="tp-verification-account"
              onPress={() => openAction(row()!.action_url!)}
            />
          </View>
        </If>
        <If when={localUnverified() && tp()?.taxpayer_type_confirmed !== false}>
          <View class="gap-1">
            <ActivateRow tinFull={tinFull()} testID="tp-verification" />
            <RefusalRow tinFull={tinFull()} testID="tp-verification" />
          </View>
        </If>
      </Card>
    </If>
  );
}

/** Window-memory retry card after the local profile was created but its papers could not be sent. */
export function VerificationFailureCard(): JSX.Element {
  const busy = signal(false);
  const openTinFull = () => {
    const taxpayer = app.taxpayer();
    const branch = app.branch();
    return taxpayer && branch ? `${taxpayer.tin_root}${branch.code}` : "";
  };
  const failure = () => {
    const current = failedVerification();
    return current && current.tinFull === openTinFull() ? current : null;
  };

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
    const key = `${profileId ?? ""}:${row()?.state ?? ""}:${row()?.server_status ?? ""}`;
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
        const images = await ownScreens.pickImages({ maxDimension: 2048, quality: 0.88 });
        file = images[0]?.file ?? null;
      } else {
        const files = await ownScreens.pickFiles({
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

  const taxpayerType = () => app.taxpayer()?.taxpayer_type ?? "Individual";
  const fixKind = () => inferredFixKind(detail(), taxpayerType());
  const fixKinds = () => detailRequiredKinds(detail(), taxpayerType());
  const reasons = () => detail()?.fix_reasons ?? [];
  const rejected = () => row()?.server_status === "rejected";
  const shown = () => row()?.server_status === "needs_fix" || rejected();

  return (
    <If when={shown()}>
      <Card testID="tp-verification-status" class="mt-4 gap-3 py-4">
        <View class="gap-1">
          <Text testID="tp-verification-status-heading" variant="emph" tone="danger">
            {rejected() ? "Rejected" : "Needs a fix"}
          </Text>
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
        <If when={!rejected()}>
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
        </If>
      </Card>
      <Dialog open={chooseKind()} onOpenChange={(open) => !open && chooseKind.set(false)} testID="tp-verification-fix-kind" width={390}>
        <View class="gap-4 p-4">
          <Text variant="emph">Which paper needs replacing?</Text>
          <View class="gap-2">
            <Each of={fixKinds()} key={(kind) => kind}>
              {(kind) => <AppButton label={PAPER_LABEL[kind()]} testID={`tp-verification-fix-${kind()}`} onPress={() => void replacePaper(kind())} />}
            </Each>
          </View>
        </View>
      </Dialog>
    </If>
  );
}
