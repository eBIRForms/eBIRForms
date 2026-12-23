// Pictures for one pull request (never merged): Mail over a made-up account, in a real window. The files beside it name the look.
import { expect, open, test } from "nsh/test";
import type { App } from "nsh/test";
import { shoot } from "./shoot";

export interface Look {
  name: "wide" | "small" | "phone";
  width: number;
  height: number;
}
type Scheme = "light" | "dark";
type Params = Record<string, unknown>;

/** 10 in the morning of December 23, 2026 in the Philippines: the made-up letters then have the drawing's days. */
const MORNING = Date.UTC(2026, 11, 23, 2);

/** One window of Mail, once its page and its letters are drawn. */
async function mailAt(look: Look, colorScheme: Scheme, params: Params, first = "id:mail"): Promise<App> {
  const app = await open("../MailDemo.tsx", { width: look.width, height: look.height, platform: "macos", colorScheme, clock: { time: MORNING }, host: { params } });
  await app.waitFor(first, { timeout: 60_000 });
  await app.wait(900);
  return app;
}

/** One page: what it is called, the account, what is pressed before the picture. */
interface Page {
  name: string;
  params?: Params;
  first?: string;
  then?: (app: App) => Promise<void>;
  /** Light only: the page has no color of its own. */
  light?: true;
}

const press = (...ids: string[]) => async (app: App): Promise<void> => {
  for (const id of ids) {
    await app.waitFor(`id:${id}`, { timeout: 20_000 });
    await app.press(`id:${id}`);
    await app.wait(700);
  }
};

const WIDE: Page[] = [
  { name: "01-few" },
  { name: "02-one", params: { boxes: "one" } },
  { name: "03-firm", params: { boxes: "firm" } },
  { name: "04-test-letter", then: press("mail-row-test-1601c-nov") },
  { name: "05-original", params: { boxes: "one" }, then: press("mail-row-santos-1601c-nov", "mail-see-original") },
  { name: "06-waiting", params: { boxes: "firm" }, then: press("mail-waiting-strip") },
  { name: "07-not-verified", params: { boxes: "locks", start: "tp=000123479;view=mail" }, then: press("mail-switch-one") },
  { name: "08-first-day", params: { boxes: "firstDay" } },
  { name: "09-no-letters", params: { boxes: "one", letters: "none", waiting: false } },
  { name: "10-not-refreshed", params: { stale: true } },
  { name: "17-empty-not-refreshed", params: { boxes: "one", letters: "none", waiting: false, stale: true } },
  { name: "18-no-box-yet", params: { boxes: "waits" }, light: true },
  { name: "11-return-here", params: { boxes: "one", returns: true }, then: press("mail-row-santos-2551q-q3") },
  { name: "12-kinds", params: { boxes: "one", letters: "kinds" }, then: press("mail-row-no-time"), light: true },
  { name: "13-long-name", params: { long: true }, then: press("mail-row-santos-1601c-nov"), light: true },
  { name: "14-failed", params: { ready: false, stale: true }, light: true },
  { name: "15-original-offline", params: { opens: "offline" }, then: press("mail-row-santos-1601c-nov", "mail-see-original"), light: true },
  {
    name: "16-bell",
    params: { start: "view=filings" },
    first: "id:filings",
    light: true,
    then: async (app) => {
      await app.host.send("mail", { arrive: true });
      await app.wait(500);
      await press("tb-notifications")(app);
    },
  },
];

const PHONE: Page[] = [
  { name: "01-few" },
  { name: "02-one", params: { boxes: "one" } },
  { name: "03-firm", params: { boxes: "firm" } },
  { name: "04-letter", then: press("mail-row-santos-1601c-nov") },
  { name: "05-test-letter", then: press("mail-row-test-1601c-nov") },
  { name: "06-original", then: press("mail-row-santos-1601c-nov", "mail-words-original") },
  { name: "07-one-box", then: press("mail-card-000123453") },
  { name: "08-not-verified", params: { boxes: "locks" }, then: press("mail-card-000123479") },
  { name: "09-first-day", params: { boxes: "firstDay" } },
  { name: "10-no-letters", params: { boxes: "one", letters: "none", waiting: false } },
  { name: "11-not-refreshed", params: { stale: true } },
  { name: "17-empty-not-refreshed", params: { boxes: "one", letters: "none", waiting: false, stale: true } },
  { name: "18-no-box-yet", params: { boxes: "waits" }, light: true },
  {
    // The card of another TIN than the open taxpayer's, then the window is made wide.
    name: "19-made-wide",
    then: async (app) => {
      await press("mail-card-000123461")(app);
      await app.setViewport(1440, 900);
      await app.waitFor("id:mail-wide", { timeout: 20_000 });
      await app.wait(900);
    },
  },
  { name: "12-whose-mail", params: { boxes: "firm" }, then: press("mail-whose-open") },
  { name: "13-return-here", params: { boxes: "one", returns: true }, then: press("mail-row-santos-2551q-q3"), light: true },
  { name: "14-long-name", params: { long: true }, then: press("mail-card-000123453"), light: true },
  { name: "15-days", params: { boxes: "one", letters: "days", waiting: false }, light: true },
  {
    name: "16-search",
    light: true,
    then: async (app) => {
      await press("nb-search")(app);
      await app.type("id:mail-search", "reyes");
      await app.wait(500);
    },
  },
];

/** A small computer window: both columns, and nothing cut. */
const SMALL: Page[] = [
  { name: "01-few-long-name", params: { long: true }, light: true },
  { name: "02-one-original", params: { boxes: "one" }, then: press("mail-see-original"), light: true },
  { name: "03-not-verified", params: { boxes: "locks", start: "tp=000123479;view=mail" }, then: press("mail-switch-one"), light: true },
];

export function mail(look: Look): void {
  const pages = { wide: WIDE, small: SMALL, phone: PHONE }[look.name];
  for (const page of pages) {
    for (const scheme of page.light ? (["light"] as const) : (["light", "dark"] as const)) {
      test(`${look.name}, ${page.name}, ${scheme}`, async () => {
        const app = await mailAt(look, scheme, page.params ?? {}, page.first);
        await page.then?.(app);
        await shoot(app, `mail-${look.name}-${page.name}-${scheme}`);
        expect(app.shows(page.first ?? "id:mail")).toBe(true);
      }, 180_000);
    }
  }
}
