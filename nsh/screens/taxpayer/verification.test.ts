import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createVerifyDraft, requiredPaperKinds, type PaperKind } from "./verification";

const paper = (kind: PaperKind) => ({
  kind,
  filename: `${kind}.jpg`,
  contentType: "image/jpeg",
  size: 1200,
  dataBase64: "AAAA",
});

test("the verification kind decides the required papers", () => {
  expect(requiredPaperKinds("Individual", false)).toEqual(["tin_id", "selfie"]);
  expect(requiredPaperKinds("Individual", true)).toEqual(["form_2303", "government_id"]);
  expect(requiredPaperKinds("Corporation", true)).toEqual(["form_2303", "government_id", "authority"]);
  expect(requiredPaperKinds("Trust", true)).toEqual(["form_2303", "government_id", "authority"]);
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

test("a kind switch first deletes only the papers already uploaded through the phone", async () => {
  const draft = createVerifyDraft();
  draft.patch({ profileId: "row-1" });
  draft.setPaper({ ...paper("tin_id"), remote: true, dataBase64: undefined });
  draft.setPaper(paper("selfie"));
  const deletes: string[] = [];
  const fake = bir as unknown as Record<string, unknown>;
  const real = fake.delete_verification_paper;
  fake.delete_verification_paper = async (profileId: string, kind: string) => {
    deletes.push(`${profileId}:${kind}`);
  };
  try {
    await draft.removeRemotePapers();
  } finally {
    fake.delete_verification_paper = real;
  }
  expect(deletes).toEqual(["row-1:tin_id"]);
});
