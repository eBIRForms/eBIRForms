// 2000's schedules with Add row, and the line under a schedule whose return holds more rows than the page shows (FormDstRowsShot.tsx).
// Run: just nsh-shots dstRows.
import { expect, open, test, type App } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

const PAID = "fp-table-frm2000:sched2:txtPaymentDate0";
const HELD = "fp-held-rows-frm2000:sched2:txtPaymentDate0";

async function shows(app: App, id: string) {
  await app.waitFor("id:form-scroll", { timeout: 30_000 });
  for (let i = 0; i < 40 && !app.shows(`id:${id}`); i++) await app.scroll("id:form-scroll", 300).catch(() => {});
  await app.waitFor(`id:${id}`, { timeout: 20_000 });
}

for (const look of LOOKS) {
  test(`three rows and Add row, ${look.name}`, async () => {
    const app = await open("../FormDstRowsShot.tsx", look);
    await app.setViewport(look.width, look.height);
    await shows(app, `${PAID}-add`);
    expect(app.shows(`id:${HELD}`)).toBe(false);
    await app.wait(600);
    await shoot(app, `dst-add-row-${look.name}`);
  }, 120_000);

  test(`17 rows: the schedule says 3 more are held, ${look.name}`, async () => {
    const app = await open("../FormDstRowsShot.tsx", { ...look, host: { params: { rows: 17 } } });
    await app.setViewport(look.width, look.height);
    await shows(app, HELD);
    expect(app.texts()).toContain("This return holds 3 more rows than the page shows. They count in the total.");
    expect(app.shows(`id:${PAID}-add`)).toBe(false);
    const line = app.layout(`id:${HELD}`)!;
    expect(line.x).toBeGreaterThanOrEqual(0);
    expect(line.x + line.width).toBeLessThanOrEqual(look.width);
    await app.wait(600);
    await shoot(app, `dst-held-rows-${look.name}`);
  }, 120_000);
}
