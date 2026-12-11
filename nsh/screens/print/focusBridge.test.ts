// The preview key is privacy-safe, so it is no longer the bare form code: the form page owns the key of the stored
// return it holds and the keys its print calls returned, and only those resolve through the page's bridge.
import { expect, test } from "nsh/test";
import { focusPreviewTarget, noteFormPreviewKey, registerFormBridge, resolvePreviewCell, storedPreviewKey, type PreviewFormBridge, type PreviewTarget } from "./focusBridge";

test("a privacy-safe preview key registered by the form resolves through its bridge", () => {
  registerFormBridge({
    formCode: "2551Q",
    resolveCell: () => ({ groupId: "g", mode: "single", rowId: "1:1" }),
    focusTarget: () => true,
  });
  try {
    noteFormPreviewKey("2551Q", "draft-17");
    noteFormPreviewKey("2551Q", "2551Q-preview-pid-nanos-seq");
    expect(resolvePreviewCell("draft-17", "c", "k")).not.toBe(null);
    expect(resolvePreviewCell("2551Q-preview-pid-nanos-seq", "c", "k")).not.toBe(null);
    expect(resolvePreviewCell("draft-18", "c", "k")).toBe(null);
    expect(resolvePreviewCell("1601C-draft-17", "c", "k")).toBe(null);
    expect(focusPreviewTarget("draft-17", { groupId: "g", mode: "single", rowId: "1:1" })).toBe(true);
  } finally {
    registerFormBridge(null);
  }
});

test("a new form page does not inherit the previous page's preview keys", () => {
  noteFormPreviewKey("2551Q", "draft-17");
  registerFormBridge(null);
  registerFormBridge({
    formCode: "2551Q",
    resolveCell: () => ({ groupId: "g", mode: "single", rowId: "1:1" }),
    focusTarget: () => true,
  });
  try {
    expect(resolvePreviewCell("draft-17", "c", "k")).toBe(null);
  } finally {
    registerFormBridge(null);
  }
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

test("the page of a stored return owns its preview from the moment it opens: left and made again, it needs no second Print", () => {
  const target: PreviewTarget = { groupId: "g", mode: "single", rowId: "1:1" };
  const page = (storedKey: string | null): PreviewFormBridge => ({
    formCode: "2551Q",
    storedKey: () => storedKey,
    resolveCell: () => target,
    focusTarget: () => true,
  });
  try {
    registerFormBridge(page("draft-17"));
    expect(resolvePreviewCell("draft-17", "c", "k")).not.toBe(null);
    expect(focusPreviewTarget("draft-17", target)).toBe(true);
    // Another return's preview is not this page's.
    expect(resolvePreviewCell("draft-18", "c", "k")).toBe(null);
    expect(focusPreviewTarget("draft-18", target)).toBe(false);
    // The page goes while its preview stays open, then is made again: hover and click work at once.
    registerFormBridge(null);
    expect(resolvePreviewCell("draft-17", "c", "k")).toBe(null);
    registerFormBridge(page("draft-17"));
    expect(resolvePreviewCell("draft-17", "c", "k")).not.toBe(null);
    expect(focusPreviewTarget("draft-17", target)).toBe(true);
    // The next page holds another return of the same form: the first one's preview is not its own.
    registerFormBridge(null);
    registerFormBridge(page("draft-18"));
    expect(resolvePreviewCell("draft-17", "c", "k")).toBe(null);
    // A page with no stored return owns only the previews its own Print opened.
    registerFormBridge(null);
    registerFormBridge(page(null));
    expect(resolvePreviewCell("draft-17", "c", "k")).toBe(null);
    noteFormPreviewKey("2551Q", "2551Q-preview-pid-nanos-seq");
    expect(resolvePreviewCell("2551Q-preview-pid-nanos-seq", "c", "k")).not.toBe(null);
  } finally {
    registerFormBridge(null);
  }
});
