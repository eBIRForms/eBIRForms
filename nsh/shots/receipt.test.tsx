// The page of a sent return asks which return a BIR confirmation is for, where it fits two (FormReceiptShot.tsx). Wide and phone width.
// Run: just nsh-shots receipt.
import { expect, open, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

for (const look of LOOKS) {
  test(`receipt question, ${look.name}`, async () => {
    const app = await open("../FormReceiptShot.tsx", look);
    // A real window opens at the size its desktop gives it.
    await app.setViewport(look.width, look.height);
    await app.waitFor("id:fp-receipt-question", { timeout: 20_000 });
    expect(app.texts()).toContain("Which return did the BIR confirm?");
    const card = app.layout("id:fp-receipt-question")!;
    // The long name too: it takes a second line at phone width, so the amount and the time stay in the card.
    for (const choice of ["fp-receipt-for-2", "fp-receipt-says-2", "fp-receipt-for-1", "fp-receipt-says-1", "fp-receipt-unknown"]) {
      const at = app.layout(`id:${choice}`)!;
      expect(at.x).toBeGreaterThanOrEqual(card.x);
      expect(at.x + at.width).toBeLessThanOrEqual(card.x + card.width);
    }
    await app.wait(600);
    await shoot(app, `receipt-${look.name}`);
    // "I don't know" puts the question away and answers nothing.
    await app.press("id:fp-receipt-unknown");
    await app.waitFor("id:fp-receipt-question", { state: "gone" });
    expect(app.texts().some((t) => t.startsWith("Nothing was changed."))).toBe(true);
  }, 120_000);
}
