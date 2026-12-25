// The BIR's confirmation of an original can come after the return was amended. It is shown with that original, not with the amendment.
import { expect, open, test } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const at = (confirmed: boolean) => ({ width: 1440, height: 900, platform: "macos" as const, host: { params: { confirmed } } });

test("the filed original says that the BIR confirmed it, and opens that email", async () => {
  const app = await open("./FormPageOriginal.tsx", at(true));
  await app.waitFor("text:The BIR confirmed this version.", { timeout: 15_000 });
  await app.press("id:fp-open-confirmation");
  await app.waitFor("text:email: read email-1, open email-1", { timeout: 10_000 });
});

test("a filed original without a confirmation says nothing of one", async () => {
  const app = await open("./FormPageOriginal.tsx", at(false));
  await app.waitFor("text:/^This is the version filed on Apr 10, 2025/", { timeout: 15_000 });
  expect(app.count("id:fp-original-confirmed")).toBe(0);
  expect(app.count("id:fp-open-confirmation")).toBe(0);
});
