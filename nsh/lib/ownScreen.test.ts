// The rule by itself, for what ownScreens.test.tsx cannot bring about in the app: two requests at once, a clock that is set, an error.
import { expect, test } from "nsh/test";
import { createOwnScreenRule, OWN_SCREEN_LIMIT_MS } from "./ownScreen";

type Answer = (photo: string) => void;

/** The rule on Android with a count of its locks, and a camera that answers when the test says so. */
function android() {
  let locks = 0;
  const rule = createOwnScreenRule({ android: () => true, lock: () => void locks++ });
  const opened: { answer: Answer; fail: (error: Error) => void }[] = [];
  const photo = () => rule.through(() => new Promise<string>((answer, fail) => opened.push({ answer, fail })), "none");
  return { rule, opened, photo, locks: () => locks };
}

test("a second request while one is open opens nothing, and the first keeps its way back", async () => {
  const { rule, opened, photo } = android();
  const first = photo();
  expect(await photo()).toBe("none");
  expect(opened.length).toBe(1);
  expect(rule.atLifecycle("background")).toBe(true);
  opened[0].answer("photo");
  expect(await first).toBe("photo");
  expect(rule.atLifecycle("active")).toBe(true);
  expect(rule.covers()).toBe(false);
  expect(rule.atLifecycle("background")).toBe(false);
});

test("a camera that fails to open uses the request up, and the page hears why", async () => {
  const { rule, opened, photo } = android();
  const asked = photo();
  expect(rule.atLifecycle("inactive")).toBe(true);
  expect(rule.atLifecycle("active")).toBe(true);
  expect(rule.covers()).toBe(true);
  opened[0].fail(new Error("the camera could not open"));
  let said = "";
  await asked.catch((error: Error) => void (said = error.message));
  expect(said).toBe("the camera could not open");
  expect(rule.covers()).toBe(false);
  expect(rule.atLifecycle("background")).toBe(false);
});

test("the way back ends at the limit also when no timer ran under the other app, and when the clock was set back", () => {
  const now = Date.now;
  const start = now();
  try {
    for (const [passed, open] of [
      [OWN_SCREEN_LIMIT_MS - 1000, true],
      [OWN_SCREEN_LIMIT_MS, false],
      [-1, false],
    ] as const) {
      Date.now = () => start;
      const { rule, photo } = android();
      void photo();
      rule.atLifecycle("background");
      Date.now = () => start + passed;
      expect(rule.atLifecycle("active")).toBe(open);
      expect(rule.covers()).toBe(open);
      rule.drop();
    }
  } finally {
    Date.now = now;
  }
});
