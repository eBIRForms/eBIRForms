// An unreadable recovery notice still becomes a banner that names the folder and keeps sending blocked.
import { expect, open, test } from "nsh/test";
import { writeRecoveryNotice } from "../bir/testing";

const ENTRY = "../ShellDemo.tsx";

test("desktop: an unreadable recovery notice still shows where the copy is", async () => {
  const database = `.nsh/recovery-unreadable-${Math.random().toString(36).slice(2)}/bir_data.db`;
  writeRecoveryNotice(database, "", true);
  const app = await open(ENTRY, { width: 1440, height: 900, platform: "macos" as const, host: { params: { database } } });
  await app.waitFor("id:database-recovery-banner");
  expect(app.texts().some((text) => text.includes("A database copy exists in"))).toBe(true);
  expect(app.texts().some((text) => text.includes(".nsh/recovery-unreadable-"))).toBe(true);
});
