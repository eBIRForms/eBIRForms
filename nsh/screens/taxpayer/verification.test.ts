import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createVerifyDraft, handoffPaperKinds, paperAddHint, requiredPaperKinds, type PaperKind } from "./verification";

const paper = (kind: PaperKind) => ({
  kind,
  filename: `${kind}.jpg`,
  contentType: "image/jpeg",
  size: 1200,
  dataBase64: "AAAA",
});

test("the empty paper tile says click with a pointer and tap on touch", () => {
  expect(paperAddHint(false)).toBe("Click to add");
  expect(paperAddHint(true)).toBe("Tap to add");
});

test("the verification kind decides the required papers", () => {
  expect(requiredPaperKinds("Individual", false)).toEqual(["tin_id", "selfie"]);
  expect(requiredPaperKinds("Individual", true)).toEqual(["form_2303", "government_id"]);
  expect(requiredPaperKinds("Corporation", true)).toEqual(["form_2303", "government_id", "authority"]);
  expect(requiredPaperKinds("Trust", true)).toEqual(["form_2303", "government_id", "authority"]);
});

test("a phone hand-off accepts missing required papers and the tile it was opened from", () => {
  expect(handoffPaperKinds(["tin_id", "selfie"], [], "tin_id")).toEqual(["tin_id", "selfie"]);
  expect(handoffPaperKinds(["tin_id", "selfie"], ["tin_id"], "tin_id")).toEqual(["tin_id", "selfie"]);
  expect(handoffPaperKinds(["tin_id", "selfie"], ["tin_id", "selfie"], "national_id")).toEqual(["national_id"]);
  expect(handoffPaperKinds(["tin_id", "selfie"], [], "national_id")).toEqual(["national_id", "tin_id", "selfie"]);
});

test("a partial draft names the missing paper and the paper to remove", () => {
  const draft = createVerifyDraft();
  draft.setPaper(paper("tin_id"));
  expect(draft.missing("Individual", false)).toEqual(["selfie"]);
  expect(draft.missingHelper("Individual", false)).toBe(
    "Add your selfie to verify, or remove the TIN ID photo to create without verifying.",
  );
  expect(draft.allRequired("Individual", false)).toBe(false);
  expect(draft.partial("Individual", false)).toBe(true);
});

test("replacing a phone-uploaded paper keeps the server draft removable", () => {
  const draft = createVerifyDraft();
  draft.setPaper({ ...paper("tin_id"), remote: true, dataBase64: undefined });
  draft.setPaper(paper("tin_id"));
  expect(draft.paper("tin_id")?.remote).toBe(true);
  expect(draft.paper("tin_id")?.dataBase64).toBe("AAAA");
});

test("clearing the papers starts over while keeping the profile and hand-off rows", () => {
  const draft = createVerifyDraft();
  draft.setPaper(paper("tin_id"));
  draft.patch({ profileId: "row-1" });
  draft.clear();
  expect(draft.state().papers).toEqual({});
  expect(draft.state().profileId).toBe("row-1");
  draft.setPaper(paper("tin_id"));
  draft.hardReset();
  expect(draft.state().profileId).toBe(null);
  expect(draft.state().handoff).toBe(null);
});

test("a kind switch replaces the account row and keeps the replacement id", async () => {
  const draft = createVerifyDraft();
  draft.patch({ profileId: "row-1" });
  draft.setPaper({ ...paper("tin_id"), remote: true, dataBase64: undefined });
  const calls: unknown[] = [];
  const fake = bir as unknown as Record<string, unknown>;
  const real = fake.replace_verification_profile;
  fake.replace_verification_profile = async (tin: string, input: unknown) => {
    calls.push([tin, input]);
    return { deleted: true, profile_id: "row-2", needs_website: false, my_tins_url: null, error: null };
  };
  try {
    const replacement = await draft.replaceRemoteProfile("12345678800000", true, "E2E VERIFY TAXPAYER");
    expect(replacement?.profile_id).toBe("row-2");
  } finally {
    fake.replace_verification_profile = real;
  }
  expect(draft.state().profileId).toBe("row-2");
  expect(draft.state().handoff).toBe(null);
  expect(calls).toEqual([
    [
      "12345678800000",
      { profile_id: "row-1", business: true, registered_name: "E2E VERIFY TAXPAYER", papers: [] },
    ],
  ]);
});
