// Real-window proof for issue #241: what the app shows when its named database is unreadable.
// The database file is prepared outside this test; the test only opens the app and records the window.
import { open, test } from "nsh/test";
import { shoot } from "./shoot";

test("Windows unreadable-database recovery proof", async () => {
  const app = await open("../App.tsx", { width: 1280, height: 800, platform: "windows", colorScheme: "light" });
  await app.waitFor("text:/The old database could not be opened\\./");
  await shoot(app, "database-recovery-windows");
}, 120_000);
