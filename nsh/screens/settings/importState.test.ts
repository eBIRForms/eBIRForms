import { expect, test } from "nsh/test";
import { importSentence } from "./importState";

test("restored with kept and skipped parts", () => {
  expect(importSentence({ restored: 12, kept_newer: 3, kept_further_along: 3, unmatched: 1 })).toBe(
    "Restored 12 items from the backup. 3 were left as they are because this device's version is further along or newer. 1 couldn't be matched or read and was skipped.",
  );
});

test("one restored item singular, zero parts left out", () => {
  expect(importSentence({ restored: 1 })).toBe("Restored 1 item from the backup.");
  expect(importSentence({ restored: 2, unmatched: 4 })).toBe(
    "Restored 2 items from the backup. 4 couldn't be matched or read and were skipped.",
  );
});

test("a mixed client import names the profile creation refusal", () => {
  expect(importSentence({ restored: 3, profiles_refused: 1, profiles_merged: 1 })).toBe(
    "Restored 3 items from the backup. A client cannot add a tax profile. Sign in as the owner or the help desk admin.",
  );
});

test("nothing restored, nothing skipped", () => {

  const fileUndated = importSentence({ kept_newer: 1, kept_file_undated: 1 });
  expect(fileUndated).toBe(
    "Nothing was restored. 1 was left as they are because the backup row has no readable date.",
  );
  expect(fileUndated).not.toContain("further along");

  expect(importSentence({ kept_newer: 5, kept_further_along: 5 })).toBe(
    "Nothing was restored. 5 were left as they are because this device's version is further along or newer.",
  );
  expect(importSentence({})).toBe(
    "Nothing was restored: this device already has the same or newer versions of everything in the backup.",
  );
});

test("truthful reasons are named separately", () => {
  expect(importSentence({ kept_newer: 3, kept_tie: 1, kept_further_along: 1, kept_device_mid_send: 1, kept_file_undated: 2, skipped_mid_send: 2, undated: 2, queued_as_draft: 1, restored: 1 })).toBe(
    "Restored 1 item from the backup. 1 return came in as a draft instead of queued. 1 was left as they are because this device's version is further along or newer. 1 was left untouched because this device is sending it. 2 were left as they are because the backup row has no readable date. 1 was left as they are because the backup was not newer. 2 were skipped because the backup copy was mid-send. 2 rows have no date, so newer cannot be proven from the backup.",
  );
});

test("unreadable parts are named", () => {
  expect(importSentence({ unmatched: 2, unreadable_parts: ["drafts.json", "year_facts.json"] })).toBe(
    "Nothing was restored. 2 couldn't be matched or read and were skipped. Could not read: drafts.json, year_facts.json.",
  );
});

test("profile details kept and filled are said in plain words", () => {
  expect(importSentence({ restored: 2, profile_details_kept: 3, profile_details_filled: 2 })).toBe(
    "Restored 2 items from the backup. 3 profile details on this device were kept; 2 were filled from the file.",
  );
  expect(importSentence({ restored: 1, profile_details_kept: 1 })).toBe(
    "Restored 1 item from the backup. 1 profile detail on this device was kept.",
  );
  expect(importSentence({ restored: 1, profile_details_filled: 1 })).toBe(
    "Restored 1 item from the backup. 1 profile detail was filled from the file.",
  );
});
