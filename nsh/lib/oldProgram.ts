// The words for the BIR's old Windows program, whose folder Settings can import. Android names it by what it is; every other system by
// its name. Pure: the page passes `platform.os`.
import type { LegacyImportReport } from "../bir";

export interface OldProgramWords {
  /** The import's row in Settings. */
  importTitle: string;
  importHint: string;
  /** The group on Filings with the returns the import brought in. */
  filedTitle: string;
  notItsFolder: string;
  nothingFound: string;
  /** Where the toast after an import says the data came from. */
  source: string;
}

const READ_ONLY = "It only reads: the folder is left as it is, and nothing is sent to BIR.";
const NO_CONTENT = "has no taxpayer profiles and no filed returns.";

const NAMED: OldProgramWords = {
  importTitle: "Import from BIR eBIRForms",
  importHint: `Brings in taxpayer details and filed returns from the old eBIRForms program's folder. ${READ_ONLY}`,
  filedTitle: "Filed in BIR eBIRForms",
  notItsFolder:
    "This is not an eBIRForms folder. Choose the folder the old program is installed in (C:\\eBIRForms), or the profile or IAF_RDO_Copy folder inside it.",
  nothingFound: `Nothing to import here: this eBIRForms folder ${NO_CONTENT}`,
  source: "eBIRForms",
};

const ANDROID: OldProgramWords = {
  importTitle: "Import from an old Windows program",
  importHint: `Brings in taxpayer details and filed returns from an old Windows tax program's folder. ${READ_ONLY}`,
  filedTitle: "Filed in an old Windows program",
  notItsFolder:
    "This is not the old program's folder. Choose the folder it was installed in, or the profile or IAF_RDO_Copy folder inside it.",
  nothingFound: `Nothing to import here: this folder ${NO_CONTENT}`,
  source: "the old program",
};

export const oldProgramWords = (os: string): OldProgramWords => (os === "android" ? ANDROID : NAMED);

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** The toast after an import. */
export function importedSentence(r: LegacyImportReport, os: string): string {
  const { source } = oldProgramWords(os);
  const added: string[] = [];
  if (r.taxpayers_created > 0) added.push(plural(r.taxpayers_created, "taxpayer", "taxpayers"));
  if (r.returns_imported > 0) added.push(plural(r.returns_imported, "filed return", "filed returns"));
  if (added.length > 0) return `Imported ${added.join(" and ")} from ${source}.`;
  if (r.taxpayers_updated > 0) return `Filled in details for ${plural(r.taxpayers_updated, "taxpayer", "taxpayers")} from ${source}.`;
  return "Nothing new: everything in that folder is already here.";
}
