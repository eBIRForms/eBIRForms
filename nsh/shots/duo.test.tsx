// Pictures of pages at the size the window opens with (nsh.json, set by the workflow of this branch). Never merged.
import { open, test, type App } from "nsh/test";
import look from "./duo.json";
import { shoot } from "./shoot";

const at = (entry: string, params: Record<string, unknown>) =>
  open(entry, { width: look.width, height: look.height, platform: "macos", colorScheme: "light", host: { params } });

function page(name: string, entry: string, params: Record<string, unknown>, ready: string, then?: (app: App) => Promise<void>) {
  test(name, async () => {
    const app = await at(entry, params);
    await app.waitFor(ready, { timeout: 60_000 });
    await app.setViewport(look.width, look.height).catch((error) => console.log("viewport:", String(error)));
    await app.wait(1000);
    await shoot(app, "duo-" + look.name + "-" + name);
    console.log("PAGE", look.name, name, "tabs:", app.shows("id:tab-bar"), "sidebar:", app.shows("id:sidebar"), "root:", JSON.stringify(app.layout(ready)));
    if (then) await then(app);
  }, 240_000);
}
const snap = (app: App, name: string) => shoot(app, "duo-" + look.name + "-" + name);

page("1-sign-in", "../AuthDemo.tsx", { gate: true }, "id:gate-start", async (app) => {
  await app.press("id:gate-start-continue");
  await app.waitFor("id:gate-email-page");
  await app.wait(500);
  await snap(app, "1-sign-in-email");
});
page("2-home", "../HomeDemo.tsx", { drafts: 2, filed: 1, queued: true, undated: true, second: true, branch: true }, "id:home-dashboard", async (app) => {
  await app.scroll("id:main-scroll", 600).catch(() => {});
  await app.wait(400);
  await snap(app, "2-home-scrolled");
});
page("3-library", "../ShellDemo.tsx", { start: "view=library" }, "id:library-grid");
page("4-form", "../ShellDemo.tsx", { start: "form=2551Q/2026/3" }, "id:fp-pill", async (app) => {
  await app.press("id:fp-pill-open");
  await app.wait(900);
  await snap(app, "4-form-parts");
});
page("5-tax-profile", "../TaxpayerDemo.tsx", { start: "view=profile", branch: true, setup: true }, "id:tp-page-profile", async (app) => {
  await app.scroll("id:main-scroll", 700).catch(() => {});
  await app.wait(400);
  await snap(app, "5-tax-profile-scrolled");
});
page("6-settings", "../ShellDemo.tsx", { start: "view=settings" }, "id:settings-nav-account", async (app) => {
  await app.press("id:settings-nav-account");
  await app.waitFor("id:settings-security", { timeout: 30_000 });
  await app.wait(600);
  await snap(app, "6-settings-account");
});
