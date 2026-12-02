// The durable damaged-database recovery banner on the frame: copies, warning, Open folder, and dismissal.
import { expect, open, test } from "nsh/test";
import { writeRecoveryNotice } from "../bir/testing";

const ENTRY = "../ShellDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };

test("desktop: the recovery banner stays until dismissed", async () => {
  const copies = ["C:/proof/bir_data.db.corrupt-1.bak", "C:/proof/bir_data.db.corrupt-2.bak"];
  const database = `.nsh/recovery-${Math.random().toString(36).slice(2)}/bir_data.db`;
  writeRecoveryNotice(database, copies.join("\n"));
  const app = await open(ENTRY, { ...WIDE, host: { params: { database } } });
  await app.waitFor("id:database-recovery-banner");
  expect(app.texts()).toContain("The old database could not be opened");
  expect(app.texts().some((text) => text.includes(copies[0]))).toBe(true);
  expect(app.texts().some((text) => text.includes(copies[1]))).toBe(true);
  expect(app.texts()).toContain("returns filed before this happened are not shown here; check the copy or your receipts before filing anything again.");
  expect(app.shows("id:database-recovery-open-folder")).toBe(true);

  await app.press("id:database-recovery-dismiss");
  await app.waitFor("id:database-recovery-banner", { state: "gone" });
});
