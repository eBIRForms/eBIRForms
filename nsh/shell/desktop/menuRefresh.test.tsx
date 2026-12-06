// A menu revision the desktop poll picks up refreshes the menus: shell_set_chrome, a sign-in or a session notice bumps the host's
// revision with no state change of the shell's own, and the 250 ms poll's answer must re-install the menu. The poll's write of the
// refresh signal ran outside the reactive runtime once ("no reactive runtime": a timer is not a component), so the refresh was
// logged and retried forever and the menu never followed. The fixture counts the installs ("installs=N") and bumps the revision
// on demand (host.send "run" { id: "chrome" }), which changes nothing of the shell's own state: only the poll's refresh can
// install the menu again.
import { type App, expect, open, test } from "nsh/test";

const ENTRY = "../../DesktopDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };

const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

function installs(app: App): number {
  return Number(app.texts().find((t) => t.startsWith("installs="))?.slice(9) ?? 0);
}

test("a menu revision the poll picks up refreshes the menus", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: {} } });
  await app.waitFor("id:sidebar");
  await app.waitFor("text:/^installs=[1-9]/");

  // The frame's own opening installs the menu a few times; the count must stand still before the trigger, or the boot's noise
  // would pass for the poll's refresh.
  let before = installs(app);
  for (let i = 0; i < 20; i++) {
    await pause(500);
    const now = installs(app);
    if (now === before) break;
    before = now;
  }

  await app.host.send("run", { id: "chrome" });
  await app.waitUntil(() => installs(app) > before, { timeout: 5000 });
  expect(installs(app) > before).toBe(true);
});

test("control: with no revision pending the count stands still", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: {} } });
  await app.waitFor("id:sidebar");
  await app.waitFor("text:/^installs=[1-9]/");

  let before = installs(app);
  for (let i = 0; i < 20; i++) {
    await pause(500);
    const now = installs(app);
    if (now === before) break;
    before = now;
  }

  await pause(1500);
  expect(installs(app)).toBe(before);
});
