// PinCells (the sign-in code boxes and the PINs): the testID's node is the text input itself (the whole point of #608 —
// gpui-agent's `type` needs an input AT the id, hexuria/gpui-agent#135); the kit's edit rule (a whole code at once replaces,
// fewer digits append); the caret (steady with reduced motion, solid for 300 ms after an edit); the masked mode; disabled.
import { expect, open, test } from "nsh/test";
import { cellCorrectionSettles, cellEdit } from "./fields";

const ENTRY = "./pincells.fixture.tsx";

for (const size of [
  { name: "phone", options: {} },
  { name: "desktop", options: { width: 1440, height: 900, platform: "macos" as const } },
] as const) {
  test(`${size.name}: the testID's node is the text input itself`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    // The input carries the accessibility label. It is the node the testID names, not one inside it: nothing labelled
    // sits UNDER id:p (an input has no views in it). With OtpInput's composition the labelled input was a descendant
    // of the testID's root and this count was 1. The fixture mounts two sign-in codes (id:p and id:p-auto-code).
    expect(app.count("label:Sign-in code, 6 digits")).toBe(2);
    expect(app.count("id:p >> label:Sign-in code, 6 digits")).toBe(0);
    // Positive control: the driver reaches the input by the id.
    await app.type("id:p", "12");
    expect(app.value("id:p")).toBe("12");
  });

  test(`${size.name}: a whole code at once REPLACES the code (paste and autofill); fewer digits append`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    // Paste over empty boxes.
    await app.paste("id:p", { text: "987654" });
    expect(app.value("id:p")).toBe("987654");
    expect(app.texts()).toContain("Done: 987654");
    // A paste of a whole code over a partial one replaces, never joins: "12" + paste "987654" is "987654",
    // sent once — the kit's edit() (otp_input.rs), or a wrong "129876" goes out as one of five tries.
    await app.clear("id:p");
    await app.type("id:p", "12");
    await app.paste("id:p", { text: "987654" });
    expect(app.value("id:p")).toBe("987654");
    // Over a full box kept after a "No connection" error, a paste replaces too (before the fix it did NOTHING).
    await app.paste("id:p", { text: "135790" });
    expect(app.value("id:p")).toBe("135790");
    // The autofill's shape (one-time-code, separators): six digits at once replace as well.
    await app.clear("id:p");
    await app.type("id:p", "12");
    await app.paste("id:p", { text: "987-654" });
    expect(app.value("id:p")).toBe("987654");
    // Fewer digits than the length are appended to what the boxes hold.
    await app.clear("id:p");
    await app.type("id:p", "12");
    await app.paste("id:p", { text: "34" });
    expect(app.value("id:p")).toBe("1234");
  });

  test(`${size.name}: keys append digits up to the length and Backspace removes the last`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "123456");
    expect(app.value("id:p")).toBe("123456");
    expect(app.texts()).toContain("Done: 123456");
    await app.type("id:p", "7");
    expect(app.value("id:p")).toBe("123456");
    await app.keyboard.press("Backspace");
    expect(app.value("id:p")).toBe("12345");
  });

  test(`${size.name}: a fast key burst lands in order`, async () => {
    const apps = [] as Awaited<ReturnType<typeof open>>[];
    for (let i = 0; i < 6; i++) apps.push(await open(ENTRY, size.options));
    // The public driver's fastest burst is key presses back to back, with no test-side wait between them;
    // parallel copies keep the event loop busy enough to expose a key/selection ordering race.
    await Promise.all(apps.map(async (app) => {
      for (let round = 0; round < 6; round++) {
        // Clearing is itself a pressable control on a desktop and takes the keys; tap back into the code as the person does.
        await app.press("id:p");
        for (const key of "246810") await app.keyboard.press(key);
        expect(app.value("id:p")).toBe("246810");
        await app.press("id:clear-code");
      }
    }));
  });

  test(`${size.name}: a completed code submits once; rejected and repeated keys do not submit again`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "123456");
    expect(app.texts()).toContain("DoneCount: 1");
    await app.type("id:p", "7");
    expect(app.texts()).toContain("DoneCount: 1");
    await app.keyboard.press("6");
    expect(app.texts()).toContain("DoneCount: 1");
    await app.keyboard.press("Backspace");
    await app.keyboard.press("6");
    expect(app.texts()).toContain("DoneCount: 2");
  });

  test(`${size.name}: paste of exactly the just-cleared code is new input, even after the clear window`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "123456");
    expect(app.texts()).toContain("DoneCount: 1");
    await app.press("id:clear-code");
    await app.paste("id:p", { text: "123456" });
    expect(app.value("id:p")).toBe("123456");
    expect(app.texts()).toContain("DoneCount: 2");
    await app.press("id:clear-code");
    await app.wait(300);
    await app.paste("id:p", { text: "123456" });
    expect(app.value("id:p")).toBe("123456");
    expect(app.texts()).toContain("DoneCount: 3");
  });

  test(`${size.name}: a tap inside the code never moves the edit point or the drawn caret`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "1234");
    // The input covers all six cells, so its middle is a tap inside the code (about the third box).
    await app.press("id:p");
    expect(app.shows("id:p-cell-4 >> id:p-caret")).toBe(true);
    await app.keyboard.press("9");
    expect(app.value("id:p")).toBe("12349");
    expect(app.shows("id:p-cell-5 >> id:p-caret")).toBe(true);
  });

  test(`${size.name}: a single-digit paste leaves the end rule working`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "12345");
    await app.paste("id:p", { text: "6" });
    expect(app.value("id:p")).toBe("123456");
    expect(app.texts()).toContain("DoneCount: 1");
    await app.keyboard.press("Backspace");
    await app.keyboard.press("left");
    await app.keyboard.press("9");
    expect(app.value("id:p")).toBe("123459");
  });

  test(`${size.name}: an IME composition is not a code edit`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "12345");
    await app.compose("id:p", "９");
    expect(app.value("id:p")).toBe("12345");
    await app.compose("id:p", "");
    expect(app.value("id:p")).toBe("12345");
    await app.keyboard.press("9");
    expect(app.value("id:p")).toBe("123459");
  });

  test(`${size.name}: a forward Delete at the end leaves the end rule working: tab out and back, a digit appends`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "12345");
    // Forward Delete with the caret at the end changes nothing — macOS even reports it as "Backspace".
    // The focus report of the way back in is a real caret.
    await app.keyboard.press("delete");
    expect(app.value("id:p")).toBe("12345");
    await app.keyboard.press("tab");
    await app.keyboard.press("shift+tab");
    expect(app.texts()).toContain("Focus: code");
    await app.keyboard.press("9");
    expect(app.value("id:p")).toBe("123459");
  });

  test(`${size.name}: an arrow's report right after a no-change key is a real caret`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "12345");
    // A no-change key, then NO focus leave: the arrow's selection report is the user's own,
    // so the snap puts the caret back at the end and the digit appends.
    await app.keyboard.press("delete");
    await app.keyboard.press("left");
    await app.keyboard.press("9");
    expect(app.value("id:p")).toBe("123459");
  });

  test(`${size.name}: a shortcut letter leaves no edit armed: mod+A then a digit inserts at the caret`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "1234");
    // Upstream 0.8's headless keyboard carries the platform select-all: mod+A selects the code,
    // so the digit replaces it. It still arms no edit swallow: out and back in, the next digit appends.
    await app.keyboard.press("mod+a");
    await app.keyboard.press("9");
    expect(app.value("id:p")).toBe("9");
    await app.keyboard.press("tab");
    await app.keyboard.press("shift+tab");
    await app.keyboard.press("8");
    expect(app.value("id:p")).toBe("98");
  });

  test(`${size.name}: a code the app clears is the next edit's empty base`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "123456");
    await app.press("id:clear-code");
    expect(app.value("id:p")).toBe("");
    await app.type("id:p", "987654");
    expect(app.value("id:p")).toBe("987654");
    expect(app.texts()).toContain("Done: 987654");
    await app.type("id:p-mask", "1234");
    await app.press("id:clear-pin");
    expect(app.value("id:p-mask")).toBe("");
    await app.type("id:p-mask", "5678");
    expect(app.texts()).toContain("Pin: 5678");
  });

  test(`${size.name}: a code the app clears during onComplete is the next edit's empty base`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p-auto");
    await app.type("id:p-auto", "1234");
    expect(app.texts()).toContain("AutoPin: empty");
    await app.type("id:p-auto", "5678");
    expect(app.texts()).toContain("AutoPin: 5678");
  });

  test(`${size.name}: keys landing before a completion clear reaches the input start the next code once`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p-auto-code");
    await app.type("id:p-auto-code", "123456246810");
    expect(app.value("id:p-auto-code")).toBe("246810");
    expect(app.texts()).toContain("Done: 246810");
    expect(app.texts()).toContain("DoneCount: 2");
  });

  test(`${size.name}: Backspace inside a completion clear deletes nothing of the next code`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p-auto-code");
    const typing = app.type("id:p-auto-code", "123456");
    const backspace = app.keyboard.press("Backspace");
    await Promise.all([typing, backspace]);
    expect(app.value("id:p-auto-code")).toBe("");
    expect(app.texts()).toContain("AutoCode: empty");
    expect(app.texts()).toContain("DoneCount: 1");
  });

  test(`${size.name}: a one-digit paste inside a completion clear starts the next code`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p-auto-code");
    const typing = app.type("id:p-auto-code", "123456");
    const paste = app.paste("id:p-auto-code", { text: "2" });
    await Promise.all([typing, paste]);
    expect(app.value("id:p-auto-code")).toBe("2");
    expect(app.texts()).toContain("AutoCode: 2");
    expect(app.texts()).toContain("DoneCount: 1");
  });

  test(`${size.name}: a one-time-code autofill inside a completion clear replaces from empty once`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p-auto-code");
    await app.type("id:p-auto-code", "123456");
    await app.waitFor("text:DoneCount: 1");
    await app.paste("id:p-auto-code", { text: "246-810" });
    await app.waitFor("text:DoneCount: 2");
    expect(app.value("id:p-auto-code")).toBe("246810");
    expect(app.texts()).toContain("Done: 246810");
    expect(app.texts()).toContain("DoneCount: 2");
  });

  test(`${size.name}: the digits are 14 pt semibold tabular (the kit cells' look before #608)`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p");
    await app.type("id:p", "12");
    const style = app.spanStyle("id:p-cells >> text:1");
    expect(style.fontSize).toBe(14);
    expect(style.fontWeight).toBe(600);
  });

  test(`${size.name}: masked cells show bullets, not digits`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p-mask");
    await app.type("id:p-mask", "12");
    expect(app.texts()).not.toContain("1");
    expect(app.texts()).not.toContain("2");
    expect(app.texts().filter((t) => t === "\u{2022}").length).toBe(2);
    expect(app.texts()).toContain("Pin: 12");
  });

  test(`${size.name}: disabled takes no keys and no focus`, async () => {
    const app = await open(ENTRY, size.options);
    await app.waitFor("id:p-off");
    expect(app.enabled("id:p-off")).toBe(false);
    await app.press("id:p-off").catch(() => undefined);
    await app.keyboard.press("1");
    expect(app.texts()).toContain("Off: empty");
    expect(app.texts()).not.toContain("Focus: off");
  });
}

test("the caret is steady with reduced motion", async () => {
  const app = await open(ENTRY, { reducedMotion: true, clock: {} });
  await app.waitFor("id:p");
  await app.type("id:p", "1");
  // Never blinked: solid at every sample, well past a blink interval.
  for (let i = 0; i < 6; i++) {
    expect(app.viewStyle("id:p-cell-1 >> id:p-caret")?.opacity ?? 1).toBe(1);
    await app.wait(300);
  }
});

test("the caret is solid for 300 ms after an edit, then blinks", async () => {
  const app = await open(ENTRY, { clock: {} });
  await app.waitFor("id:p");
  await app.type("id:p", "1");
  expect(app.viewStyle("id:p-cell-1 >> id:p-caret")?.opacity ?? 1).toBe(1);
  await app.wait(200);
  expect(app.viewStyle("id:p-cell-1 >> id:p-caret")?.opacity ?? 1).toBe(1);
  // Past the hold and deep into the first hidden half (500 ms), the caret is off at some point.
  let sawOff = false;
  for (let i = 0; i < 12; i++) {
    await app.wait(150);
    if ((app.viewStyle("id:p-cell-1 >> id:p-caret")?.opacity ?? 1) === 0) sawOff = true;
  }
  expect(sawOff).toBe(true);
});

test("cellCorrectionSettles: Backspace before a rejected digit's correction is the correction, not a real deletion", () => {
  // "123456" + rejected "7", then Backspace before the 0-ms correction lands: the raw text is the
  // correction itself. Reading it as an edit would delete the real 6 and leave "12345".
  expect(cellCorrectionSettles("123456", "123456")).toBe(true);
  expect(cellCorrectionSettles("123456", "12345")).toBe(false);
  expect(cellCorrectionSettles(undefined, "123456")).toBe(false);
});

// The mid-code edit itself, on the pure function the input edits through: the input's caret-at-end snap keeps
// headless gestures from ever placing a caret inside the code (a click's caret on a real platform can win the
// race, the macOS reviewer's case), so the input level cannot drive it.
test("cellEdit: a full code edited after its first digit keeps the first digit", () => {
  // Typing "9" after the first digit of "123456": the diff carries the old tail in the inserted run.
  expect(cellEdit("123456", 5, "923456", 6)).toBe("192345");
  // A whole-code paste made with the caret mid-code still replaces: the diff of it carries the digit
  // after the caret, so without the paste's own flag it truncates to a wrong code the sign-in limiter counts.
  expect(cellEdit("12", 1, "6543212", 6, true)).toBe("654321");
  // The whole-code gestures still replace: a paste or autofill of the length over a partial or empty code.
  expect(cellEdit("12", 0, "987654", 6)).toBe("987654");
  expect(cellEdit("", 0, "987654", 6)).toBe("987654");
  expect(cellEdit("987654", 0, "135790", 6)).toBe("135790");
  // Fewer digits than the length append, inside or at the end.
  expect(cellEdit("12", 0, "34", 6)).toBe("1234");
});
