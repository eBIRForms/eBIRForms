// The in-memory draft of optional TIN verification papers for New tax profile. Bytes live only in this
// module's signals and object URLs, never on disk; the host receives them as base64 only when Create and verify runs.
import { signal, untracked } from "nsh";
import { Buffer } from "buffer";
import { bir, type VerificationHandoff, type VerificationInput, type VerificationPaperInput, type VerificationProfileReplacement } from "../../bir";

export type PaperKind = "tin_id" | "selfie" | "national_id" | "form_2303" | "government_id" | "authority";
export type TaxpayerKind = "Individual" | "Corporation" | "Partnership" | "Cooperative" | "Estate" | "Trust";

export interface PaperDraft {
  kind: PaperKind;
  filename: string;
  contentType: string;
  size: number;
  dataBase64?: string;
  previewUrl?: string;
  pages?: number;
  remote?: boolean;
}

export interface VerifyState {
  papers: Partial<Record<PaperKind, PaperDraft>>;
  profileId: string | null;
  handoff: VerificationHandoff | null;
  handoffQrUrl: string | null;
  handoffError: string | null;
  error: string | null;
  nationalOpen: boolean;
  sending: boolean;
  failure: string | null;
}

export const PAPER_LABEL: Record<PaperKind, string> = {
  tin_id: "TIN ID",
  selfie: "Selfie",
  national_id: "National ID",
  form_2303: "Form 2303",
  government_id: "Government ID",
  authority: "Proof of authority",
};

/** The empty tile's verb: a finger taps on touch platforms, a pointer clicks on desktop. */
export function paperAddHint(touch: boolean): string {
  return touch ? "Tap to add" : "Click to add";
}

/** Required tiles of the approved kind. The optional National ID never decides all-or-nothing. */
export function requiredPaperKinds(type: TaxpayerKind, business: boolean): PaperKind[] {
  if (!business) return ["tin_id", "selfie"];
  const kinds: PaperKind[] = ["form_2303", "government_id"];
  if (type !== "Individual") kinds.push("authority");
  return kinds;
}

/** Tiles visible before the optional National ID link is opened. */
export function visiblePaperKinds(type: TaxpayerKind, business: boolean): PaperKind[] {
  return requiredPaperKinds(type, business);
}

/** The kinds one phone hand-off accepts: every missing required paper, plus the tile it was opened from.
 * The pressed tile belongs even when it is already filled (a replacement) or optional (National ID). */
export function handoffPaperKinds(required: PaperKind[], present: PaperKind[], selected: PaperKind): PaperKind[] {
  return [selected, ...required.filter((kind) => kind !== selected && !present.includes(kind))];
}

function revoke(paper: PaperDraft | undefined): void {
  if (paper?.previewUrl && !paper.previewUrl.startsWith("blob:never")) {
    try {
      URL.revokeObjectURL(paper.previewUrl);
    } catch {
      // A revoked or never-created object URL is harmless here.
    }
  }
}

type PaperSink = { state: () => VerifyState; setPaper: (paper: PaperDraft) => void; patch: (part: Partial<VerifyState>) => void };
let activePaperSink: PaperSink | null = null;

/** One screen's verification draft. */
export interface FailedVerification {
  draft: VerifyDraft;
  tinFull: string;
  business: boolean;
}

const failedVerificationState = signal<FailedVerification | null>(null);

/** The one window-memory verification send that failed after its profile was created. Nothing is written to disk. */
export function failedVerification(): FailedVerification | null {
  return failedVerificationState();
}

export function setFailedVerification(failure: FailedVerification | null): void {
  failedVerificationState.set(failure);
}

export function createVerifyDraft() {
  const state = signal<VerifyState>({
    papers: {},
    profileId: null,
    handoff: null,
    handoffQrUrl: null,
    handoffError: null,
    error: null,
    nationalOpen: false,
    sending: false,
    failure: null,
  });

  function patch(part: Partial<VerifyState>): void {
    state.set({ ...state(), ...part });
  }

  function clear(): void {
    for (const paper of Object.values(state().papers)) revoke(paper);
    patch({ papers: {}, error: null, failure: null });
  }

  function hardReset(): void {
    clear();
    patch({
      profileId: null,
      handoff: null,
      handoffQrUrl: null,
      handoffError: null,
      nationalOpen: false,
      sending: false,
    });
  }

  function setPaper(paper: PaperDraft): void {
    const prior = state().papers[paper.kind];
    revoke(prior);
    // A local replacement of a phone-uploaded draft is still the server paper's replacement:
    // keeping the remote mark lets Remove delete the draft already on the row.
    const next = prior?.remote ? { ...paper, remote: true } : paper;
    patch({ papers: { ...state().papers, [paper.kind]: next }, error: null, failure: null });
  }

  function markRemote(kind: PaperKind): void {
    if (state().papers[kind]) return;
    patch({
      papers: {
        ...state().papers,
        [kind]: {
          kind,
          filename: "Added on your phone",
          contentType: "",
          size: 0,
          remote: true,
        },
      },
      error: null,
      failure: null,
    });
  }

  function removePaper(kind: PaperKind): void {
    const next = { ...state().papers };
    revoke(next[kind]);
    delete next[kind];
    patch({ papers: next, error: null, failure: null });
  }

  /** Delete the pre-create account row and add it again with the switched employee/business kind. */
  async function replaceRemoteProfile(tinFull: string, business: boolean, registeredName: string): Promise<VerificationProfileReplacement | null> {
    const profileId = state().profileId;
    if (!profileId) return null;
    const replacement = await bir.replace_verification_profile(tinFull, {
      profile_id: profileId,
      business,
      registered_name: registeredName,
      papers: [],
    });
    if (replacement.deleted) {
      patch({
        profileId: replacement.profile_id,
        handoff: null,
        handoffQrUrl: null,
        handoffError: null,
      });
    }
    return replacement;
  }

  function paper(kind: PaperKind): PaperDraft | undefined {
    return state().papers[kind];
  }

  function papers(): PaperDraft[] {
    return Object.values(state().papers).filter((paper): paper is PaperDraft => Boolean(paper));
  }

  function hasAny(): boolean {
    return Object.keys(state().papers).length > 0;
  }

  function missing(type: TaxpayerKind, business: boolean): PaperKind[] {
    return requiredPaperKinds(type, business).filter((kind) => !state().papers[kind]);
  }

  function allRequired(type: TaxpayerKind, business: boolean): boolean {
    return missing(type, business).length === 0 && hasAny();
  }

  function partial(type: TaxpayerKind, business: boolean): boolean {
    return hasAny() && missing(type, business).length > 0;
  }

  function localInputs(): VerificationPaperInput[] {
    return Object.values(state().papers)
      .filter((paper): paper is PaperDraft => Boolean(paper?.dataBase64))
      .map((paper) => ({
        kind: paper.kind,
        filename: paper.filename,
        content_type: paper.contentType,
        data_base64: paper.dataBase64 ?? "",
      }));
  }

  function input(business: boolean, registeredName?: string): VerificationInput {
    return {
      profile_id: state().profileId,
      business,
      registered_name: registeredName,
      papers: localInputs(),
    };
  }

  /** The exact all-or-nothing helper. One missing paper gets the design's direct sentence. */
  function missingHelper(type: TaxpayerKind, business: boolean): string {
    const absent = missing(type, business);
    if (!absent.length) return "";
    if (absent.length === 1) {
      const present = Object.keys(state().papers)[0] as PaperKind | undefined;
      if (present) {
        return `Add your ${PAPER_LABEL[absent[0]].toLowerCase()} to verify, or remove the ${PAPER_LABEL[present]} photo to create without verifying.`;
      }
    }
    const names = absent.map((kind) => PAPER_LABEL[kind]).join(", ");
    return `Add ${names} to verify, or remove the papers you added to create without verifying.`;
  }

  let revealMissingNow: () => void = () => undefined;
  const draft = {
    state,
    patch,
    setRevealMissing(reveal: () => void): void {
      revealMissingNow = reveal;
    },
    revealMissing(): void {
      revealMissingNow();
    },
    clear,
    hardReset,
    setPaper,
    markRemote,
    removePaper,
    replaceRemoteProfile,
    paper,
    papers,
    hasAny,
    missing,
    allRequired,
    partial,
    localInputs,
    input,
    missingHelper,
  };
  activePaperSink = draft;
  return draft;
}

/**
 * The agent/e2e seam for a platform picker the window control plane cannot drive: put the picked bytes into
 * the open New tax profile draft exactly as a picker answer would. The app must already show the draft.
 */
export function agentVerificationPaper(kind: PaperKind, filename: string, contentType: string, dataBase64: string): boolean {
  if (!activePaperSink) return false;
  const bytes = Buffer.from(dataBase64, "base64");
  activePaperSink.setPaper({
    kind,
    filename,
    contentType,
    size: bytes.byteLength,
    dataBase64,
    previewUrl: contentType.startsWith("image/") ? `data:${contentType};base64,${dataBase64}` : undefined,
  });
  return true;
}


/** Test-only account-row marker for switch-retry tests; the real app gets it only from a hand-off answer. */
export function agentVerificationProfileId(profileId: string): boolean {
  if (!activePaperSink) return false;
  activePaperSink.patch({ profileId });
  return true;
}

/** Test-only phone side of the real loopback hand-off: PUT the bytes to the link the open draft shows; polling marks them. */
export async function agentVerificationPhonePaper(kind: PaperKind, contentType: string, dataBase64: string): Promise<boolean> {
  const url = activePaperSink?.state().handoff?.url;
  if (!url) return false;
  await bir.test_handoff_upload(url, kind, contentType, dataBase64);
  return true;
}

export type VerifyDraft = ReturnType<typeof createVerifyDraft>;

/** Decode a picked File to the memory-only draft shape. */
export async function paperFromFile(kind: PaperKind, file: File, fallbackName: string): Promise<PaperDraft> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const contentType = file.type || "application/octet-stream";
  let pages: number | undefined;
  if (contentType === "application/pdf" || file.name.toLowerCase().endsWith(".pdf")) {
    const text = Buffer.from(bytes).toString("latin1");
    const matches = text.match(/\/Type\s*\/Page(?!s)\b/g);
    pages = matches?.length || undefined;
  }
  return {
    kind,
    filename: file.name || fallbackName,
    contentType,
    size: bytes.byteLength,
    dataBase64: Buffer.from(bytes).toString("base64"),
    previewUrl: contentType.startsWith("image/") ? URL.createObjectURL(file) : undefined,
    pages,
  };
}

/** Read the draft's reactive state once, outside a render closure. */
export function verifySnapshot(draft: VerifyDraft): VerifyState {
  return untracked(() => draft.state());
}
