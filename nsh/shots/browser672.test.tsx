// Real-window proof for #672: the Gmail browser-open failure is visible in plain words with Try again and Cancel, and no link.
import { expect, open, test } from "nsh/test";
import { shoot } from "./shoot";

test("672 browser-not-open message", async () => {
  const app = await open("../SettingsDemo.tsx", {
    width: 1440,
    height: 900,
    platform: "macos",
    colorScheme: "light",
    host: { params: { google: "browser-fail", solo: true, start: "section=account" } },
  });
  await app.waitFor("id:settings-google-connect", { timeout: 30000 });
  await app.press("id:settings-google-connect");
  await app.waitFor("text:The browser did not open for the Google sign-in");
  await app.waitFor("id:settings-google-message-try-again");
  await app.waitFor("id:settings-google-message-cancel");
  await app.scroll("id:settings-scroll", 900).catch(() => {});
  // Let the five-second toast finish so the picture shows the persistent message and its two buttons, not the toast.
  await app.wait(5600);
  await app.scroll("id:settings-scroll", 900).catch(() => {});
  await app.wait(300);
  await shoot(app, "672-browser-not-open");
  expect(app.texts().some((t) => t.includes("https://") || t.includes("state=") || t.includes("code_challenge="))).toBe(false);
}, 90_000);
