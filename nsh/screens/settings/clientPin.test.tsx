// The selected tax profile's Client PIN row: visibility, cancel, a wrong owner PIN, set/change/remove, phone and desktop.
import { type App, expect, open, test } from "nsh/test";
import { WIDE } from "./testing";

const ENTRY = "../../SettingsDemo.tsx";
const CLIENT = "Sample Trading Corp";

async function openProfile(size: Record<string, unknown>, clientpin: "on" | "off", extra: Record<string, unknown> = {}): Promise<App> {
  const app = await open(ENTRY, {
    ...size,
    host: { params: { readout: true, noise: true, start: "view=profile", solo: true, second: "nopin", signin: true, clientpin, ...extra } },
  });
  await app.waitFor("id:tp-page-profile", { timeout: 30000 });
  return app;
}

async function pickClient(app: App): Promise<void> {
  await app.press(app.shows("id:nb-search") ? "id:nb-search" : "id:sb-search");
  await app.waitFor("id:palette-input");
  await app.type("id:palette-input", CLIENT.toLowerCase());
  await app.press("id:palette-item-0");
  await app.waitFor("id:tp-page-profile");
  await app.waitFor("id:palette-input", { state: "gone" });
}

for (const [name, size] of [["phone", {}], ["desktop", WIDE]] as const) {
  test(`${name}: the row follows hand-off and never appears for the solo owner's own profile`, async () => {
    const off = await openProfile(size, "off");
    await pickClient(off);
    expect(off.shows("id:settings-client-pin")).toBe(false);

    const on = await openProfile(size, "on");
    expect(on.shows("id:settings-client-pin")).toBe(false);
    await pickClient(on);
    await on.waitFor("id:settings-client-pin");
    expect(on.texts()).toContain("Sample Trading Corp cannot use Client sign-in yet.");
    expect(on.shows("id:settings-pin")).toBe(false);
  }, 60_000);

  test(`${name}: cancel writes nothing, a wrong owner PIN writes nothing, then set and remove tell the truth`, async () => {
    const app = await openProfile(size, "on");
    await pickClient(app);
    await app.waitFor("id:settings-client-pin");
    await app.type("id:settings-client-pin-cells", "2468");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner");
    await app.press("id:settings-client-pin-cancel");
    await app.waitFor("id:settings-client-pin-owner", { state: "gone" });
    expect(app.texts().some((t) => t.startsWith("calls: set_client_pin"))).toBe(false);

    await app.type("id:settings-client-pin-cells", "2468");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner-cells");
    await app.type("id:settings-client-pin-owner-cells", "9999");
    await app.waitFor("text:Wrong PIN.");
    expect(app.texts()).toContain("Sample Trading Corp cannot use Client sign-in yet.");
    expect(app.texts().some((t) => t.includes("set_client_pin 000111225 write owner-miss"))).toBe(true);

    await app.type("id:settings-client-pin-cells", "2468");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner-cells");
    await app.type("id:settings-client-pin-owner-cells", "0817");
    await app.waitFor("text:Client PIN saved.");
    expect(app.texts()).toContain("Asked when Sample Trading Corp uses Client sign-in.");
    expect(app.value("id:settings-client-pin-cells")).toBe("");

    await app.press("id:settings-client-pin-remove");
    await app.waitFor("id:settings-client-pin-owner-cells");
    await app.type("id:settings-client-pin-owner-cells", "0817");
    await app.waitFor("text:Client PIN removed.");
    expect(app.texts()).toContain("Sample Trading Corp cannot use Client sign-in yet.");
  }, 90_000);
}
