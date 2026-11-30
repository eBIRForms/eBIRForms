// The print preview's click-to-focus pulse on the form page, seen: a click on one field of a multi-field row
// glows just that control's frame (Item 9's ZIP beside its address, Item 12's Yes/No group beside 12A's specify),
// a click on a one-control row glows the whole row. The border fades over 5 seconds, so every shot is taken
// inside the first second of the pulse, while it is still strong. Desktop widths only — the Form guide is a
// desktop thing. `just nsh-shots ffpulse` saves ~/BuwizNsh/evidence/ffpulse/*.png; headless it takes none and still passes.
import { open, test } from "nsh/test";
import type { App } from "nsh/test";
import { shoot } from "./shoot";

const LOOKS = [
  { name: "wide-light", width: 1440, height: 900, platform: "macos" as const, colorScheme: "light" as const },
  { name: "wide-dark", width: 1440, height: 900, platform: "macos" as const, colorScheme: "dark" as const },
];

const ANY = "../FormAnyShot.tsx";

async function openClick(params: Record<string, unknown>, look: (typeof LOOKS)[number]): Promise<App> {
  const app = await open(ANY, {
    width: look.width,
    height: look.height,
    platform: look.platform,
    colorScheme: look.colorScheme,
    host: { params: { formCode: "2551Q", year: 2025, openParts: "all", ...params } },
  });
  await app.waitFor("id:fp-check", { timeout: 60_000 });
  await app.waitFor("text:Opening…", { state: "gone", timeout: 60_000 });
  return app;
}

/** The pulse's border is strongest the moment it mounts — the fixture's click fires inside ready(), so the
 *  fade is already running when a poll first sees the overlay, and every added millisecond only dims it
 *  (ease-out cubic over 5 s: half strength in the first second). The shot goes at once. */
async function shootPulse(app: App, overlay: string, name: string) {
  await app.waitFor(overlay, { timeout: 20_000 });
  await shoot(app, name);
}

test("2551Q: a ZIP click pulses just the ZIP box of Item 9's row", async () => {
  for (const look of LOOKS) {
    const app = await openClick({ period: 4, previewClick: { cell: "p1c35", key: "frm2551Qv2018:zipCode" } }, look);
    await shootPulse(app, "id:fp-fieldhighlight-frm2551Qv2018:zipCode", `ffpulse-zip-${look.name}`);
  }
}, 300_000);

test("2551Q: an Item 12 Yes/No click pulses just the radio group", async () => {
  for (const look of LOOKS) {
    const app = await openClick({ period: 3, previewClick: { cell: "p1c43", key: "frm2551Qv2018:taxTreaty_1" } }, look);
    await shootPulse(app, "id:fp-fieldhighlight-radio:1:6", `ffpulse-radio-${look.name}`);
  }
}, 300_000);

test("2551Q: a 12A specify click once Yes draws the box pulses just the specify control", async () => {
  for (const look of LOOKS) {
    const app = await openClick(
      { period: 2, picks: ["frm2551Qv2018:taxTreaty_1"], previewClick: { cell: "p1c42", key: "derived:line:tax_relief_specify" } },
      look,
    );
    await shootPulse(app, "id:fp-fieldhighlight-frm2551Qv2018:txtTaxReliefSpecify", `ffpulse-specify-${look.name}`);
  }
}, 300_000);

test("2551Q: a money click on a single-control row pulses the whole row", async () => {
  for (const look of LOOKS) {
    const app = await openClick({ period: 1, previewClick: { cell: "p1c55", key: "frm2551Qv2018:txt15" } }, look);
    await shootPulse(app, "id:fp-highlight-2:1", `ffpulse-row-${look.name}`);
  }
}, 300_000);
