// The preview key is privacy-safe, so it is no longer the bare form code: the form page registers the key
// its print call returned, and only that key resolves through the page's bridge.
import { expect, test } from "nsh/test";
import { focusPreviewTarget, noteFormPreviewKey, registerFormBridge, resolvePreviewCell } from "./focusBridge";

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
