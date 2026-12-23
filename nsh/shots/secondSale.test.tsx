// A second sale on one day, with long names and a long title number (FormSecondSaleShot.tsx): the words of Queue's question stay in its
// dialog and the refusal stays under its box, wide and at phone width. Run: just nsh-shots secondSale.
import { expect, open, test, type App } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

/** Each of `ids` lies inside `frame`, side to side. */
function within(app: App, frame: { x: number; width: number }, ids: string[]) {
  for (const id of ids) {
    const at = app.layout(`id:${id}`)!;
    expect(at.x).toBeGreaterThanOrEqual(frame.x);
    expect(at.x + at.width).toBeLessThanOrEqual(frame.x + frame.width);
  }
}

for (const look of LOOKS) {
  const screen = { x: 0, width: look.width };

  test(`Queue's question with long names, ${look.name}`, async () => {
    const app = await open("../FormSecondSaleShot.tsx", { ...look, host: { params: { show: "question" } } });
    // A real window opens at the size its desktop gives it.
    await app.setViewport(look.width, look.height);
    await app.waitFor("id:fp-queue", { timeout: 20_000 });
    await app.press("id:fp-queue");
    await app.waitFor("id:queue-warn-0", { timeout: 20_000 });
    within(app, screen, ["queue-confirm", "queue-warn-0", "queue-continue", "queue-cancel"]);
    within(app, app.layout("id:queue-confirm")!, ["queue-warn-0", "queue-continue", "queue-cancel"]);
    await app.wait(600);
    await shoot(app, `queue-question-long-${look.name}`);
    await app.press("id:queue-cancel");
    await app.waitFor("id:queue-warn-0", { state: "gone" });
  }, 120_000);

  test(`the refusal with a long title number, ${look.name}`, async () => {
    const app = await open("../FormSecondSaleShot.tsx", look);
    await app.setViewport(look.width, look.height);
    await app.waitFor("id:fp-queue", { timeout: 20_000 });
    await app.press("id:fp-queue");
    await app.waitFor("text:Open that return", { timeout: 20_000 });
    const says = app.texts().find((t) => t.includes("has title number T-2026000123456789012 and the same buyer and seller."))!;
    const words = app.layout(`text:${says}`)!;
    expect(words.x + words.width).toBeLessThanOrEqual(look.width);
    within(app, screen, ["fp-other-2026-1"]);
    await app.wait(600);
    await shoot(app, `refusal-long-${look.name}`);
  }, 120_000);
}
