// Real-window shots of a part's header under the pointer: a closed part (the fill follows the card's four round corners)
// and an open one (round above, square below, where the rows go on), light and dark. `just nsh-shots partHover` saves
// ~/BuwizNsh/evidence/partHover/*.png; headless it takes none and still passes.
import { expect, open, test } from "nsh/test";
import { shoot } from "./shoot";

for (const colorScheme of ["light", "dark"] as const) {
  test(`part header hover ${colorScheme}`, async () => {
    const app = await open("../FormAnyShot.tsx", {
      width: 1280, height: 900, platform: "macos", colorScheme,
      host: { params: { formCode: "1601C", year: 2025, period: 3, mode: "return" } },
    });
    await app.setViewport(1280, 900);
    await app.waitFor("id:fp-check", { timeout: 60_000 });
    await app.waitFor("id:fp-part-1-toggle", { timeout: 30_000 });
    // Every part closed, then the second one open.
    if (app.shows("id:fp-item-0:0")) await app.press("id:fp-part-0-toggle");
    await app.wait(600);
    await app.hover("id:fp-part-2-toggle");
    await app.wait(500);
    await shoot(app, `part-closed-${colorScheme}`);
    await app.press("id:fp-part-1-toggle");
    await app.waitFor("id:fp-item-1:0", { timeout: 15_000 });
    await app.hover("id:fp-part-1-toggle");
    await app.wait(500);
    await shoot(app, `part-open-${colorScheme}`);
    expect(app.shows("id:fp-part-2-toggle")).toBe(true);
  }, 120_000);
}
