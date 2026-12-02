// Real-window screenshots of the remaining gate and lock screens: the Buwiz account gate (and a refusal), client sign-in
// with a wrong-PIN error, and Open without signing in. Light and dark, wide and narrow.
// `just nsh-shots auth` saves ~/BuwizNsh/evidence/auth/*.png. Headless (plain nsh test) it takes no pictures and passes.
import { open, test } from "nsh/test";
import { AUTH_LOOKS, shoot } from "./shoot";

const ENTRY = "../AuthDemo.tsx";

for (const look of AUTH_LOOKS) {
  const size = { width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme };
  const at = (params: Record<string, unknown>) => open(ENTRY, { ...size, host: { params } });
  const name = (step: string) => `auth-${look.name}-${step}`;

  test(`account gate, ${look.name}`, async () => {
    const app = await at({ gate: true, email: "offline" });
    await app.waitFor("id:gate-start");
    await app.wait(400);
    await shoot(app, name("gate"));
    await app.press("id:gate-start-continue");
    await app.waitFor("id:gate-email-page");
    await app.type("id:gate-email", "juana@example.com");
    await app.press("id:gate-continue");
    await app.waitFor("text:No connection. Check your internet and try again.");
    await app.wait(300);
    await shoot(app, name("gate-refused"));
  }, 120_000);

  test(`sign-in, ${look.name}`, async () => {
    const app = await at({ demo: true, second: true, mode: "helpdesk", adminPin: "1234", pins: { "000123453": "4321" } });
    await app.waitFor("id:auth-card");
    await app.wait(400);
    await shoot(app, name("signin"));
    await app.type("id:auth-tin", "000123453");
    await app.type("id:auth-tp-pin", "0000");
    await app.waitFor("text:Wrong TIN or PIN. Try again.");
    await app.wait(300);
    await shoot(app, name("signin-error"));
  }, 120_000);

  test(`open without signing in, ${look.name}`, async () => {
    const app = await at({ demo: true, mode: "solo", lock: true });
    await app.waitFor("id:auth-open");
    await app.wait(400);
    await shoot(app, name("signin-no-code"));
  }, 120_000);
}
