// The preview key is privacy-safe, so it is no longer the bare form code: a form page says which previews are its own
// (its stored return's, and those its own Prints opened), the page on top answers, and a page that goes takes only
// its own bridge with it.
import { expect, test } from "nsh/test";
import { focusPreviewTarget, registerFormBridge, resolvePreviewCell, storedPreviewKey, type PreviewFormBridge, type PreviewTarget } from "./focusBridge";

const TARGET: PreviewTarget = { groupId: "g", mode: "single", rowId: "1:1" };

/** A 2551Q page that owns the previews of `keys`. Its hover answer carries `name`, and `clicks` counts its clicks. */
function page(name: string, ...keys: string[]): PreviewFormBridge & { clicks: number } {
  const made = {
    formCode: "2551Q",
    clicks: 0,
    owns: (previewKey: string) => keys.includes(previewKey),
    resolveCell: (): PreviewTarget => ({ ...TARGET, groupId: name }),
    focusTarget: () => {
      made.clicks += 1;
      return true;
    },
  };
  return made;
}

/** Which page a hover on the preview of `previewKey` reaches: its name, or null when none answers. */
const hover = (previewKey: string) => resolvePreviewCell(previewKey, "c", "k")?.groupId ?? null;

test("a page answers for the previews it owns, and for no other", () => {
  const a = page("a", "draft-17", "2551Q-preview-pid-nanos-seq");
  const leave = registerFormBridge(a);
  try {
    expect(hover("draft-17")).toBe("a");
    expect(hover("2551Q-preview-pid-nanos-seq")).toBe("a");
    expect(hover("draft-18")).toBe(null);
    expect(hover("1601C-draft-17")).toBe(null);
    expect(focusPreviewTarget("draft-17", TARGET)).toBe(true);
    expect(focusPreviewTarget("draft-18", TARGET)).toBe(false);
    expect(a.clicks).toBe(1);
  } finally {
    leave();
  }
  // The page gone, nothing answers its preview.
  expect(hover("draft-17")).toBe(null);
  expect(focusPreviewTarget("draft-17", TARGET)).toBe(false);
});

test("a stored return's preview key is its row's, as the Rust side names it", () => {
  expect(storedPreviewKey({ id: 17 })).toBe("draft-17");
  // An amendment not saved yet has no row of its own: its preview is keyed by the filed return it was copied from.
  expect(storedPreviewKey({ screen_form_amendment: { id: 42 } })).toBe("draft-42");
  expect(storedPreviewKey({ id: 7, screen_form_amendment: { id: 42 } })).toBe("draft-7");
  // No stored row (a sample, a return never saved): the key is random, and only Print tells it.
  expect(storedPreviewKey({})).toBe(null);
  expect(storedPreviewKey({ screen_form_amendment: null })).toBe(null);
  expect(storedPreviewKey(null)).toBe(null);
  // Only a whole number is a row id, as on the Rust side.
  expect(storedPreviewKey({ id: "17" })).toBe(null);
  expect(storedPreviewKey({ id: 1.5 })).toBe(null);
});

test("the page of a return goes and is made again while its preview stays open: hover and click work at once", () => {
  const first = page("first", "draft-17");
  const leaveFirst = registerFormBridge(first);
  expect(hover("draft-17")).toBe("first");
  leaveFirst();
  expect(hover("draft-17")).toBe(null);
  const second = page("second", "draft-17");
  const leaveSecond = registerFormBridge(second);
  try {
    expect(hover("draft-17")).toBe("second");
    expect(focusPreviewTarget("draft-17", TARGET)).toBe(true);
    expect(second.clicks).toBe(1);
    expect(first.clicks).toBe(0);
  } finally {
    leaveSecond();
  }
});

test("the new page is made before the old one goes: the old page's leave takes only its own bridge", () => {
  const old = page("old", "draft-17");
  const leaveOld = registerFormBridge(old);
  const next = page("next", "draft-17");
  const leaveNext = registerFormBridge(next);
  try {
    // Both stand: the newest answers.
    expect(hover("draft-17")).toBe("next");
    leaveOld();
    expect(hover("draft-17")).toBe("next");
    expect(focusPreviewTarget("draft-17", TARGET)).toBe(true);
    expect(next.clicks).toBe(1);
    expect(old.clicks).toBe(0);
    // A second leave of the old page takes nothing more.
    leaveOld();
    expect(hover("draft-17")).toBe("next");
  } finally {
    leaveOld();
    leaveNext();
  }
  expect(hover("draft-17")).toBe(null);
});

test("a page opened over another answers while it is on top; closed, the page beneath answers again", () => {
  const a = page("a", "draft-17");
  const leaveA = registerFormBridge(a);
  const b = page("b", "draft-18");
  const leaveB = registerFormBridge(b);
  try {
    // B is the page on screen: its own preview resolves, A's does not while A is beneath.
    expect(hover("draft-18")).toBe("b");
    expect(hover("draft-17")).toBe(null);
    expect(focusPreviewTarget("draft-17", TARGET)).toBe(false);
    // B closes: A's hover and click resolve again, with no new registration.
    leaveB();
    expect(hover("draft-17")).toBe("a");
    expect(focusPreviewTarget("draft-17", TARGET)).toBe(true);
    expect(a.clicks).toBe(1);
    expect(hover("draft-18")).toBe(null);
  } finally {
    leaveB();
    leaveA();
  }
  expect(hover("draft-17")).toBe(null);
});

test("the previews a page owns are its own: the next page of the same form does not take them over", () => {
  // A Form library sample's page printed: only that page owns the preview its Print opened.
  const sample = page("sample", "2551Q-preview-pid-nanos-seq");
  const leaveSample = registerFormBridge(sample);
  const stored = page("stored", "draft-17");
  const leaveStored = registerFormBridge(stored);
  try {
    // The stored return's page is on top, the sample's page still stands: the sample's preview is not the new page's.
    expect(hover("2551Q-preview-pid-nanos-seq")).toBe(null);
    expect(hover("draft-17")).toBe("stored");
    // The sample's page goes: still not.
    leaveSample();
    expect(hover("2551Q-preview-pid-nanos-seq")).toBe(null);
    expect(focusPreviewTarget("2551Q-preview-pid-nanos-seq", TARGET)).toBe(false);
    expect(hover("draft-17")).toBe("stored");
    expect(stored.clicks).toBe(0);
  } finally {
    leaveSample();
    leaveStored();
  }
});
