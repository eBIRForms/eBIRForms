// A certificate (2307) is never filed with the BIR: its page tree has no
// queue or submit control (the host answer's never_filed, pinned in
// bir-app-api by the_open_answer_marks_2307_never_filed). A filed form
// keeps its Queue button.
import { expect, open, test } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };

test("desktop: the 2307 page tree has no queue, submit or print element", async () => {
  const app = await open("./FormPageAny.tsx", {
    ...DESKTOP,
    host: { params: { formCode: "2307", year: 0, period: 0, mode: "sample" } },
  });
  await app.waitFor("id:fp-check", { timeout: 15_000 });
  expect(app.count("id:fp-queue")).toBe(0);
  expect(app.count("id:fp-cancel-queue")).toBe(0);
  expect(app.texts().filter((t) => /submit/i.test(t))).toEqual([]);
  // Print hides until the certificate's frozen sheet lands (its own step):
  // with no sheet the button could only error.
  expect(app.count("id:fp-print")).toBe(0);
});

test("desktop: a filed form keeps its Queue and Print buttons", async () => {
  const app = await open("./FormPageAny.tsx", {
    ...DESKTOP,
    host: { params: { formCode: "0619F", year: 0, period: 0, mode: "sample" } },
  });
  await app.waitFor("id:fp-queue", { timeout: 15_000 });
  expect(app.count("id:fp-queue")).toBe(1);
  expect(app.count("id:fp-print")).toBe(1);
});
