// The durable damaged-database recovery banner on the frame: copy, warning, Open folder, and dismissal.
import { expect, open, test } from "nsh/test";

const ENTRY = "../ShellDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };

test("desktop: the recovery banner stays until dismissed", async () => {
  const copy = "C:\\proof\\bir_data.db.corrupt-1.bak";
  const app = await open(ENTRY, { ...WIDE, host: { params: { recoveryNotice: copy } } });
  await app.waitFor("id:database-recovery-banner");
  expect(app.texts()).toContain("The old database could not be opened");
  expect(app.texts().some((text) => text.includes(copy))).toBe(true);
  expect(app.texts()).toContain("returns filed before this happened are not shown here; check the copy or your receipts before filing anything again.");
  expect(app.shows("id:database-recovery-open-folder")).toBe(true);

  await app.press("id:database-recovery-dismiss");
  await app.waitFor("id:database-recovery-banner", { state: "gone" });
});
