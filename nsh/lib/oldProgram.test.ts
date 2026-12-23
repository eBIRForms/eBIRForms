import { expect, test } from "nsh/test";
import type { LegacyImportReport } from "../bir";
import { importedSentence, oldProgramWords } from "./oldProgram";

const report = (over: Partial<LegacyImportReport>) =>
  ({ taxpayers_created: 0, taxpayers_updated: 0, returns_imported: 0, ...over }) as LegacyImportReport;

test("Android's words for the old program carry no name of a government program", () => {
  const sentences = [report({ taxpayers_created: 1, returns_imported: 3 }), report({ taxpayers_updated: 2 }), report({})]
    .map((r) => importedSentence(r, "android"));
  expect(sentences).toEqual([
    "Imported 1 taxpayer and 3 filed returns from the old program.",
    "Filled in details for 2 taxpayers from the old program.",
    "Nothing new: everything in that folder is already here.",
  ]);
  for (const text of [...Object.values(oldProgramWords("android")), ...sentences]) expect(/ebirforms|electronic bir/i.test(text)).toBe(false);
});

test("every other system names the old program", () => {
  for (const os of ["windows", "macos", "linux", "ios"]) {
    expect(oldProgramWords(os).importTitle).toBe("Import from BIR eBIRForms");
    expect(oldProgramWords(os).filedTitle).toBe("Filed in BIR eBIRForms");
    expect(importedSentence(report({ returns_imported: 1 }), os)).toBe("Imported 1 filed return from eBIRForms.");
  }
});
