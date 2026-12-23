// Mail at desktop size (1440 x 900, macOS: the list and the open letter) and at phone size (390 x 844, iOS: one card for each TIN), over a
// made-up account (MailDemo.tsx says who has which letters). The words, the days and the orders are model.test.ts's; here is what a person
// sees and presses, and what the host is asked for it.
import { expect, open, test } from "nsh/test";
import type { App } from "nsh/test";
import { bir } from "../../bir";

// The submission worker starts once per process, on the first database an engine thread opens: this file's own, not an app's.
bir.system_info();

const ENTRY = "../../MailDemo.tsx";
/** 10 in the morning of December 23, 2026 in the Philippines: the letters' days count back from here. */
const MORNING = Date.UTC(2026, 11, 23, 2);
const WIDE = { name: "desktop", width: 1440, height: 900, platform: "macos" as const };
const PHONE = { name: "phone", width: 390, height: 844, platform: "ios" as const };
type Look = { name: string; width: number; height: number; platform: "macos" | "ios" };
const LOOKS: Look[] = [WIDE, PHONE];

/** The app with this account, once `first` shows. */
async function start(look: Look, params: Record<string, unknown> = {}, first = "id:mail"): Promise<App> {
  const app = await open(ENTRY, { width: look.width, height: look.height, platform: look.platform, clock: { time: MORNING }, host: { params } });
  await app.waitFor(first, { timeout: 20000 });
  return app;
}

type Heard = NonNullable<ReturnType<App["accessibility"]>>;

const row = (id: string): string => `id:mail-row-${id}`;
const mark = (id: string): string => `id:mail-row-${id}-new`;
/** What one view says: its label, else the texts in it. */
const says = (app: App, sel: string): string => app.accessibility(sel)?.name ?? "";
/** How often Mail asked the host for this. */
const asked = (app: App, call: string): number => app.texts().filter((t) => t === `call ${call}`).length;
/** The taxpayer and branch that are open in the app. */
const openNow = (app: App): string => (app.texts().find((t) => t.startsWith("open ")) ?? "").slice(5);
/** The view and its params. */
const route = (app: App): string => (app.texts().find((t) => t.startsWith("at ")) ?? "").slice(3);
/** What a screen reader hears of everything that can be pressed inside a view, in order. */
function buttons(app: App, sel: string): string[] {
  const out: string[] = [];
  const walk = (node: Heard): void => {
    if (node.role === "button" || node.role === "link") out.push(node.name);
    node.children.forEach(walk);
  };
  const top = app.accessibility(sel);
  if (top) walk(top);
  return out;
}
/** The letters listed, from the top. */
const listed = (app: App): string[] => {
  const all = app.shows("id:mail-list") ? buttons(app, "id:mail-list") : buttons(app, "id:mail-letters");
  return all.filter((name) => /, \d{1,2}:\d\d [AP]M(, read)?$/.test(name));
};
/** Whether one view lies over the other. */
function overlap(app: App, a: string, b: string): boolean {
  const [x, y] = [app.layout(a)!, app.layout(b)!];
  return x.x < y.x + y.width && y.x < x.x + x.width && x.y < y.y + y.height && y.y < x.y + x.height;
}
/** The letter's own words, opened from the letter. */
async function original(app: App, look: Look): Promise<void> {
  await app.press(look === WIDE ? "id:mail-see-original" : "id:mail-words-original");
  await app.waitFor("id:mail-original");
}
/** Back to the list, where a letter lies over it. */
async function closeLetter(app: App, look: Look): Promise<void> {
  if (look === WIDE) return;
  await app.press("id:mail-close");
  await app.waitFor("id:mail-close", { state: "gone" });
}

const NEW = ["santos-0619e-nov", "santos-1601c-nov", "reyes-1601c-nov", "test-1601c-nov"];

// ---------------------------------------------------------------- both looks

for (const look of LOOKS) {
  const wide = look === WIDE;

  test(`${look.name}: with Mail switched off there is no way to it, and its page is Home`, async () => {
    const app = await start(look, { on: false }, "id:home");
    for (const gone of ["id:mail", "id:nav-mail", "id:tab-mail"]) expect(app.shows(gone)).toBe(false);
    expect(app.texts()).not.toContain("Mail");
  });

  test(`${look.name}: Mail that is switched off while its page is open gives way to Home`, async () => {
    const app = await start(look);
    await app.host.send("mail", { off: true });
    await app.waitFor("id:home");
    for (const gone of ["id:mail", "id:nav-mail", "id:tab-mail"]) expect(app.shows(gone)).toBe(false);
  });

  test(`${look.name}: a letter that is opened loses its mark in the list and is reported read once; with the last one the menu's mark goes`, async () => {
    const app = await start(look);
    const count = () => (wide ? (app.shows("id:nav-mail-new") ? says(app, "id:nav-mail-new") : "none") : says(app, "id:tab-mail"));
    const words = (n: number) => (wide ? (n ? `${n} new` : "none") : n ? `Mail, ${n} new` : "Mail");
    // On a computer the newest letter is open already.
    await app.waitUntil(() => count() === words(wide ? 3 : 4));
    for (const [i, id] of NEW.entries()) {
      if (!wide || i > 0) await app.press(row(id));
      await app.waitFor(mark(id), { state: "gone" });
      await app.waitUntil(() => count() === words(3 - i));
      expect(asked(app, `mark_mail_read(${id})`)).toBe(1);
      expect(says(app, row(id)).startsWith("New: ")).toBe(false);
      await closeLetter(app, look);
    }
    expect(app.shows(wide ? "id:nav-mail-new" : "id:tab-mail-new")).toBe(false);
  });

  test(`${look.name}: past 99 new letters the marks say "99+"; a hundred are listed, then "Older letters", and the last says how long they stay`, async () => {
    const app = await start(look, { boxes: "one", letters: "many", waiting: false });
    await app.waitUntil(() => (wide ? says(app, "id:nav-mail-new") === "99+ new" : says(app, "id:tab-mail") === "Mail, 99+ new"));
    if (!wide) expect(app.shows("id:mail-card-000123453 >> text:99+ new")).toBe(true);
    expect(listed(app).length).toBe(100);
    expect(app.shows("id:mail-kept")).toBe(false);
    await app.press("id:mail-older");
    await app.waitFor("id:mail-kept");
    expect(listed(app).length).toBe(120);
    expect(app.shows("id:mail-older")).toBe(false);
    expect(says(app, "id:mail-kept")).toBe("Letters stay here for 400 days.");
  });

  test(`${look.name}: a letter says what the BIR has, for whom, and when it got it`, async () => {
    const app = await start(look);
    await app.press(row("santos-1601c-nov"));
    await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 1601C for Nov 2026");
    expect(says(app, "id:mail-tag")).toBe("From the BIR, checked");
    expect(says(app, "id:mail-fact-for")).toBe("Santos Bakery");
    expect(says(app, "id:mail-fact-tin")).toBe("000-123-453-00000");
    expect(says(app, "id:mail-fact-branch")).toBe("Head office");
    expect(says(app, "id:mail-fact-when")).toBe(wide ? "Dec 10, 2026, 2:14 PM" : "Dec 10, 2:14 PM");
    expect(app.texts()).toContain(wide ? "BIR got it" : "Received");
    if (!wide) {
      for (const line of ["The BIR has your", "1601C", "November 2026", "Monthly Remittance Return of Income Taxes Withheld on Compensation"]) {
        expect(app.shows(`id:mail-heading >> text:${line}`)).toBe(true);
      }
    }
  });

  test(`${look.name}: an amended return says so; a letter without the BIR's time or a period is "A letter from the BIR" that came in, with no file name`, async () => {
    const app = await start(look, { boxes: "one", letters: "kinds" });
    expect(app.shows(`${row("amended")} >> text:${wide ? "1601C Nov 2026 · amended" : "Nov 2026 · amended"}`)).toBe(true);
    await app.press(row("amended"));
    await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your amended 1601C for Nov 2026");
    await closeLetter(app, look);
    for (const [id, when] of [["no-time", "Dec 19"], ["no-period", "Dec 18"]]) {
      expect(app.shows(`${row(id)} >> text:A letter from the BIR`)).toBe(true);
      await app.press(row(id));
      await app.waitUntil(() => says(app, "id:mail-heading") === "A letter from the BIR" && says(app, "id:mail-fact-when").startsWith(when));
      expect(app.texts()).toContain("Came in");
      expect(app.texts().some((t) => t.includes(".xml"))).toBe(false);
      await closeLetter(app, look);
    }
  });

  test(`${look.name}: a test letter says that it is one, leads to no return and shows no person's mail address`, async () => {
    const app = await start(look, { boxes: "one", letters: "kinds", returns: true });
    expect(app.shows(`${row("buwiz-test")} >> text:Head office · test letter`)).toBe(true);
    await app.press(row("buwiz-test"));
    await app.waitUntil(() => says(app, "id:mail-heading") === "A test letter for 1601C, Nov 2026");
    expect(says(app, "id:mail-tag")).toBe("Test letter, not from the BIR");
    expect(app.shows("id:mail-go-return")).toBe(false);
    await closeLetter(app, look);
    // The person's own test message: from their own address, whatever that is.
    expect(app.shows(`${row("own-test")} >> text:A test letter`)).toBe(true);
    await app.press(row("own-test"));
    await app.waitUntil(() => says(app, "id:mail-heading") === "A test letter");
    await original(app, look);
    await app.waitFor("id:mail-original >> text:Your own address");
    expect(app.texts().some((t) => /mara/i.test(t))).toBe(false);
    expect(app.shows("id:mail-go-return")).toBe(false);
  });

  test(`${look.name}: a letter's own words come as text, and a link in them is nothing to press`, async () => {
    const app = await start(look, { boxes: "one" });
    await app.press(row("santos-1601c-oct"));
    await original(app, look);
    await app.waitFor("id:mail-original-text");
    expect(says(app, "id:mail-original-text")).toContain("Payments can be made at https://www.bir.example.test/pay.");
    expect(says(app, "id:mail-original-text")).toContain("Time received by BIR: 02:14 PM");
    expect(app.shows("id:mail-original >> text:000123453@buwiz.com")).toBe(true);
    expect(buttons(app, "id:mail-original")).toEqual([]);
  });

  test(`${look.name}: the way to the return is there when that return is on this device, and opens that very one; Back finds the letter again`, async () => {
    const app = await start(look, { boxes: "one", returns: true });
    await app.press(row("santos-1601c-oct"));
    await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 1601C for Oct 2026");
    expect(app.shows("id:mail-go-return")).toBe(false);
    await closeLetter(app, look);
    await app.press(row("santos-2551q-q3"));
    await app.waitFor("id:mail-go-return");
    await app.press("id:mail-go-return");
    await app.waitUntil(() => route(app).startsWith("form "), { timeout: 15000 });
    const at = JSON.parse(route(app).slice(5)) as { target: Record<string, unknown> };
    expect(at.target).toMatchObject({ tin: "00012345300000", formCode: "2551Q", year: 2026, period: 3 });
    await app.press(wide ? "id:tb-back" : "id:nb-back");
    await app.waitFor("id:mail", { timeout: 15000 });
    await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 2551Q for Q3 2026");
  }, 60000);

  test(`${look.name}: a sent return without its letter is said, with its day`, async () => {
    const app = await start(look);
    if (wide) {
      expect(says(app, "id:mail-waiting-strip")).toBe("1 return has no letter yet");
      await app.press("id:mail-waiting-strip");
      await app.waitFor("id:mail-waiting-row");
      expect(listed(app)).toEqual([]);
      expect(says(app, "id:mail-waiting-strip")).toBe("Back to the letters");
    }
    expect(app.shows(`id:mail-waiting-row >> text:${wide ? "Santos Bakery · Cebu branch" : "Santos Bakery"}`)).toBe(true);
    expect(app.shows(`id:mail-waiting-row >> text:${wide ? "1601C Nov 2026" : "1601C Nov 2026 · Cebu branch"}`)).toBe(true);
    expect(app.shows("id:mail-waiting-row >> text:Sent yesterday")).toBe(true);
    if (wide) {
      await app.press("id:mail-waiting-strip");
      await app.waitFor(row("santos-1601c-nov"));
      expect(app.shows("id:mail-waiting-row")).toBe(false);
    }
    const none = await start(look, { waiting: false });
    for (const gone of ["id:mail-waiting-strip", "id:mail-waiting", "id:mail-waiting-row"]) expect(none.shows(gone)).toBe(false);
  });

  test(`${look.name}: a box without letters says that they come by themselves; before the first ones are here it says that they are on their way`, async () => {
    const empty = await start(look, { boxes: "one", letters: "none", waiting: false });
    await empty.waitFor("id:mail-empty");
    expect(empty.texts()).toContain("No letters yet");
    expect(says(empty, "id:mail-empty-line")).toBe("They come here by themselves after you send a return.");

    const app = await start(look, { boxes: "one", ready: false, waiting: false });
    await app.waitFor("id:mail-getting");
    expect(app.texts()).toContain("Getting your letters");
    expect(app.shows("id:mail-empty")).toBe(false);
    await app.host.send("mail", { ready: true });
    await app.waitFor(row("santos-1601c-nov"));
    expect(app.shows("id:mail-getting")).toBe(false);
    // On a computer the newest one opens now; on a phone none does.
    if (wide) await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 0619E for Nov 2026");
    else expect(app.shows("id:mail-close")).toBe(false);
  });

  test(`${look.name}: a box whose letters are still on their way says so, though another box has its own`, async () => {
    const app = await start(look, { ready: "partly", waiting: false });
    await app.waitFor(row("reyes-1601c-nov"));
    await app.press(wide ? "id:mail-switch-one" : "id:mail-card-000123453");
    await app.waitFor("id:mail-getting");
    expect(app.shows("id:mail-empty")).toBe(false);
  });

  test(`${look.name}: the last try failed: a strip says so, the letters stay, and one that is here still opens`, async () => {
    const app = await start(look, { stale: true, opens: "offline" });
    expect(says(app, "id:mail-stale")).toBe("Mail could not be refreshed. These are the letters from last time.");
    expect(listed(app).length).toBe(10);
    await app.press(row("santos-1601c-oct"));
    await original(app, look);
    await app.waitFor("id:mail-original-text");
    await closeLetter(app, look);
    await app.host.send("mail", { stale: false });
    await app.waitFor("id:mail-stale", { state: "gone" });
  });

  test(`${look.name}: an empty box says too that mail could not be refreshed`, async () => {
    const app = await start(look, { boxes: "one", letters: "none", waiting: false, stale: true });
    await app.waitFor("id:mail-empty");
    expect(says(app, "id:mail-stale")).toBe("Mail could not be refreshed.");
  });

  test(`${look.name}: a TIN without a box says nothing of mail that could not be refreshed`, async () => {
    const app = await start(look, { boxes: "locks", stale: true, start: "tp=000123479;view=mail" });
    await app.waitFor("id:mail-stale");
    await app.press(wide ? "id:mail-switch-one" : "id:mail-card-000123479");
    await app.waitFor("id:mail-lock-line");
    expect(app.shows("id:mail-stale")).toBe(false);
  });

  test(`${look.name}: when the first letters could not be loaded, "Try again" gets them`, async () => {
    const app = await start(look, { ready: false, stale: true });
    await app.waitFor("id:mail-failed");
    expect(app.texts()).toContain("Your letters could not be loaded.");
    expect(app.shows("id:mail-stale")).toBe(false);
    await app.host.send("mail", { heals: true });
    await app.press("id:mail-try-again");
    await app.waitFor(row("santos-1601c-nov"));
    expect(app.shows("id:mail-failed")).toBe(false);
  });

  test(`${look.name}: a letter that cannot be opened now says why and stays new; once its words are here it is read`, async () => {
    for (const [opens, line] of [
      ["offline", "This letter opens when you are online again."],
      ["limit", "This letter cannot be opened now. Try again in a few minutes."],
      ["gone", "This letter is no longer here."],
    ]) {
      const app = await start(look, { boxes: "one", opens });
      await app.press(row("santos-1601c-nov"));
      await original(app, look);
      await app.waitFor("id:mail-original-failed");
      expect(says(app, "id:mail-original-failed")).toBe(line);
      expect(app.shows(mark("santos-1601c-nov"))).toBe(true);
      expect(asked(app, "mark_mail_read(santos-1601c-nov)")).toBe(0);
      if (opens === "gone") continue;
      await app.host.send("mail", { opens: "ok" });
      await app.press("id:mail-original-again");
      await app.waitFor("id:mail-original-text");
      await app.waitFor(mark("santos-1601c-nov"), { state: "gone" });
      expect(asked(app, "mark_mail_read(santos-1601c-nov)")).toBe(1);
    }
  }, 60000);

  test(`${look.name}: a permission that is taken back while the letter is open takes the letter and its box along, and nothing else`, async () => {
    const app = await start(look);
    await app.press(row("reyes-1601c-nov"));
    await app.waitUntil(() => says(app, "id:mail-fact-for") === "Reyes Hardware");
    await app.host.send("mail", { gone: "000123461" });
    if (wide) await app.waitFor("id:mail-pick");
    else await app.waitFor("id:mail-close", { state: "gone" });
    expect(listed(app).some((name) => name.includes("Reyes"))).toBe(false);
    expect(listed(app).filter((name) => name.includes("Santos")).length).toBe(6);
    expect(app.shows("id:mail-card-000123461")).toBe(false);
    if (!wide) expect(app.accessibility("id:mail-card-all")?.selected).toBe(true);
    expect(openNow(app)).toBe("000123453-00000");
  });

  test(`${look.name}: a locked app shows nothing of Mail; unlocked, the page is there again`, async () => {
    const app = await start(look, { pin: true }, "id:auth-card");
    const unlock = async () => {
      await app.type("id:auth-tin", "000123453");
      await app.type("id:auth-tp-pin", "1234");
      await app.waitFor("id:frame", { timeout: 20000 });
    };
    await unlock();
    await app.press(wide ? "id:nav-mail" : "id:tab-mail");
    await app.waitFor(row("reyes-1601c-nov"));
    if (wide) await app.keyboard.press("mod+l");
    else {
      await app.press("id:nb-avatar");
      await app.waitFor("id:nb-menu-lock");
      await app.press("id:nb-menu-lock");
    }
    await app.waitFor("id:auth-card");
    expect(app.shows("id:mail")).toBe(false);
    expect(app.texts().some((t) => /Reyes|1601C|letter/i.test(t) && !/^(call|open|at) /.test(t))).toBe(false);
    await unlock();
    await app.waitFor("id:mail");
    await app.waitFor(row("reyes-1601c-nov"));
  }, 60000);

  test(`${look.name}: somebody else who signs in sees no mail of this account`, async () => {
    const app = await start(look);
    await app.press(row("santos-1601c-nov"));
    await app.waitFor("id:mail-heading");
    await app.host.send("mail", { session: "000123461" });
    await app.waitFor("id:home");
    for (const gone of ["id:mail", "id:nav-mail", "id:tab-mail", "id:mail-close"]) expect(app.shows(gone)).toBe(false);
    expect(app.texts().some((t) => t.includes("Santos Bakery"))).toBe(false);
  });

  test(`${look.name}: with several TINs and no box at all, "All" says that there is none yet, not that letters will come`, async () => {
    const app = await start(look, { boxes: "waits" });
    await app.waitFor("id:mail-no-box");
    expect(says(app, "id:mail-no-box-line")).toBe("It opens when a TIN is verified.");
    expect(app.shows("id:mail-empty")).toBe(false);
  });

  test(`${look.name}: a firm on its first day hears how its clients let it read, and has nothing to press for it`, async () => {
    const app = await start(look, { boxes: "firstDay" });
    await app.waitFor("id:mail-no-box");
    expect(app.texts()).toContain("No mail box yet");
    await app.waitUntil(() => says(app, "id:mail-no-box-line").startsWith("Your clients can let you read their mail."));
    expect(says(app, "id:mail-no-box-line")).toBe("Your clients can let you read their mail. They switch it on at account.buwiz.com, under My TINs.");
    expect(buttons(app, "id:mail")).toEqual([]);
    const nobody = await start(look, { boxes: "none" });
    await nobody.waitFor("id:mail-no-box");
    expect(says(nobody, "id:mail-no-box-line")).toBe("It opens when a TIN is verified.");
  });

  test(`${look.name}: a name of 61 letters stands in full in the letter, and nothing lies over it`, async () => {
    const name = "Santos Bakery and Confectionery Supplies of Quezon City North";
    const app = await start(look, { long: true });
    await app.press(row("santos-1601c-nov"));
    await app.waitUntil(() => says(app, "id:mail-fact-for") === name);
    expect(app.layout("id:mail-fact-for")!.clipped).toBe(false);
    expect(overlap(app, "id:mail-fact-for", "id:mail-fact-tin")).toBe(false);
    if (wide) {
      await app.waitUntil(() => says(app, "id:mail-switch-one") === "Santos Bakery and Confectio…");
    } else {
      await closeLetter(app, look);
      await app.press("id:mail-card-000123453");
      await app.waitUntil(() => app.accessibility("id:mail-card-000123453")?.selected === true);
      expect(overlap(app, `id:mail-card-000123453 >> text:${name}`, "id:mail-copy-000123453")).toBe(false);
    }
  });

  test(`${look.name}: a new letter shows in the bell; its line opens Mail on that letter, and "Mark all read" there leaves it new here`, async () => {
    const app = await start(look, { start: "view=filings" }, "id:filings");
    const bell = async () => {
      if (wide) await app.press("id:tb-notifications");
      else {
        await app.press("id:nb-avatar");
        await app.waitFor("id:nb-menu-notifications");
        await app.press("id:nb-menu-notifications");
      }
      await app.waitFor("id:notifications-list");
    };
    const line = "id:notif-letter:reyes-0619e-nov";
    await app.host.send("mail", { arrive: true });
    await bell();
    await app.waitFor(line);
    expect(app.shows("id:notif-unread-letter:reyes-0619e-nov")).toBe(true);
    expect(app.shows(`${line} >> text:The BIR has your 0619E for Nov 2026`)).toBe(true);
    expect(app.shows(`${line} >> text:New letter · Reyes Hardware`)).toBe(true);
    await app.press("id:notif-mark-all");
    await app.waitFor("id:notif-unread-letter:reyes-0619e-nov", { state: "gone" });
    expect(asked(app, "mark_mail_read(reyes-0619e-nov)")).toBe(0);
    await app.press(line);
    await app.waitUntil(() => app.shows("id:mail-heading") && says(app, "id:mail-heading") === "The BIR has your 0619E for Nov 2026");
    expect(says(app, "id:mail-fact-for")).toBe("Reyes Hardware");
    await app.waitUntil(() => asked(app, "mark_mail_read(reyes-0619e-nov)") === 1);
    // Every TIN together, the letter on top.
    expect(listed(app)[0]).toBe("0619E Nov 2026, Reyes Hardware, Today, 9:45 AM, read");
    expect(openNow(app)).toBe("000123453-00000");
  });
}

// ---------------------------------------------------------------- the computer

test("desktop: search knows Mail, and opens it", async () => {
  const app = await start(WIDE, { start: "view=home" }, "id:home");
  await app.keyboard.press("mod+k");
  await app.waitFor("id:palette-input");
  await app.type("id:palette-input", "mail");
  await app.waitFor("id:palette-list >> text:Mail");
  await app.press("id:palette-list >> text:Mail");
  await app.waitFor("id:mail");
});

test("desktop: the newest letter opens by itself, never a test letter", async () => {
  const app = await start(WIDE);
  expect(listed(app)[0]).toBe("New: 1601C Nov 2026 · test letter, Test TIN, Today, 9:00 AM");
  await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 0619E for Nov 2026");
  expect(app.accessibility(row("santos-0619e-nov"))?.selected).toBe(true);
  expect(app.shows(mark("test-1601c-nov"))).toBe(true);
});

test("desktop: one TIN has no switch; its branches are there at once, and one of them is the app's branch too", async () => {
  const app = await start(WIDE, { boxes: "one" });
  await app.waitFor("id:mail-branch-all");
  expect(app.shows("id:mail-switch")).toBe(false);
  expect(app.shows("id:mail-find")).toBe(false);
  expect(says(app, "id:mail-branch-00003")).toBe("Cebu branch");
  expect(listed(app).length).toBe(6);
  // One TIN: a row says what it is, then its branch.
  expect(app.shows(`${row("cebu-1601c-oct")} >> text:1601C Oct 2026`)).toBe(true);
  expect(app.shows(`${row("cebu-1601c-oct")} >> text:Cebu branch`)).toBe(true);
  await app.press("id:mail-branch-00003");
  await app.waitUntil(() => listed(app).length === 1);
  expect(app.shows(row("cebu-1601c-oct"))).toBe(true);
  expect(openNow(app)).toBe("000123453-00003");
  await app.press("id:mail-branch-all");
  await app.waitUntil(() => listed(app).length === 6);
  expect(openNow(app)).toBe("000123453-00003");
});

test("desktop: \"All taxpayers\" or the open one, each with its new letters", async () => {
  const app = await start(WIDE);
  await app.waitUntil(() => says(app, "id:mail-switch-all") === "All taxpayers 3");
  expect(says(app, "id:mail-switch-one")).toBe("Santos Bakery 1");
  expect(listed(app).length).toBe(10);
  // All together: a row says whose it is, then what.
  expect(app.shows(`${row("cebu-1601c-oct")} >> text:Santos Bakery · Cebu branch`)).toBe(true);
  await app.press("id:mail-switch-one");
  await app.waitUntil(() => listed(app).length === 6);
  expect(app.accessibility("id:mail-switch-one")?.checked).toBe("true");
  await app.press("id:mail-switch-all");
  await app.waitUntil(() => listed(app).length === 10);
});

test("desktop: an open taxpayer that is not on the account has no half of the switch", async () => {
  const app = await start(WIDE, { stranger: true, start: "tp=000124391;view=mail" });
  await app.waitFor(row("santos-1601c-nov"));
  expect(openNow(app)).toBe("000124391-00000");
  expect(app.shows("id:mail-switch")).toBe(false);
  expect(listed(app).length).toBe(10);
});

test("desktop: another taxpayer or branch in the title bar takes Mail along", async () => {
  const app = await start(WIDE);
  await app.press("id:context-pill");
  await app.waitFor("id:panel-profile");
  await app.press("id:panel-tp-000123461");
  await app.waitUntil(() => listed(app).length === 3);
  expect(says(app, "id:mail-switch-one")).toBe("Reyes Hardware 1");
  expect(app.accessibility("id:mail-switch-one")?.checked).toBe("true");
  await app.press("id:panel-tp-000123453");
  await app.waitUntil(() => listed(app).length === 6);
  await app.press("id:panel-branch-00003");
  await app.waitUntil(() => listed(app).length === 1);
  expect(app.accessibility("id:mail-branch-00003")?.selected).toBe(true);
});

test("desktop: a window that was narrow on another TIN's card names that TIN once it is wide, or shows them all", async () => {
  const app = await start({ name: "narrow window", width: 420, height: 900, platform: "macos" });
  await app.press("id:mail-card-000123461");
  await app.waitUntil(() => listed(app).length === 3);
  await app.setViewport(1440, 900);
  await app.waitFor("id:mail-wide");
  const chosen = app.accessibility("id:mail-switch-one")?.checked === "true";
  const whose = says(app, "id:mail-switch-one");
  if (listed(app).length === 3) expect(chosen && whose.startsWith("Reyes Hardware")).toBe(true);
  else expect(!chosen && listed(app).length === 10).toBe(true);
});

test("desktop: \"Find a TIN\" is there from the seventh TIN on, and takes a name or the number with and without hyphens", async () => {
  const six = await start(WIDE, { boxes: "firm", tins: 6 });
  await six.waitFor("id:mail-list");
  expect(six.shows("id:mail-find")).toBe(false);
  const app = await start(WIDE, { boxes: "firm", tins: 7 });
  await app.waitFor("id:mail-find");
  const all = listed(app).length;
  for (const words of ["aquino", "000-124-116", "000124116"]) {
    await app.type("id:mail-find", words);
    await app.waitUntil(() => listed(app).length === 5);
    expect(listed(app).every((name) => name.includes("Aquino Printing"))).toBe(true);
    await app.clear("id:mail-find");
    await app.waitUntil(() => listed(app).length === all);
  }
  await app.type("id:mail-find", "nobody");
  await app.waitFor("id:mail-no-match");
  expect(app.texts()).toContain("No taxpayer like that");
});

test("desktop: many TINs: the switch, the field, and three returns without a letter behind the strip", async () => {
  const app = await start(WIDE, { boxes: "firm" });
  await app.waitUntil(() => says(app, "id:mail-switch-all") === "All taxpayers 8");
  expect(says(app, "id:mail-waiting-strip")).toBe("3 returns have no letter yet");
  await app.press("id:mail-waiting-strip");
  await app.waitFor("id:mail-waiting-row");
  expect(app.count("id:mail-waiting-row")).toBe(3);
  await app.press("id:mail-waiting-strip");
  await app.waitFor("id:mail-kept");
  expect(app.count("id:mail-waiting-row")).toBe(0);
});

test("desktop: \"See the original\" opens and closes it, and \"Print or save\" prints this letter", async () => {
  const app = await start(WIDE, { boxes: "one" });
  await app.waitFor("id:mail-see-original");
  expect(says(app, "id:mail-see-original")).toBe("See the original");
  await app.press("id:mail-see-original");
  await app.waitFor("id:mail-original-text");
  expect(says(app, "id:mail-see-original")).toBe("Hide the original");
  await app.press("id:mail-see-original");
  await app.waitFor("id:mail-original", { state: "gone" });
  await app.press("id:mail-print");
  await app.waitUntil(() => asked(app, "open_account_confirmation(santos-0619e-nov)") === 1);
});

test("desktop: a TIN without a box says why, and what to do where there is something to do", async () => {
  for (const [root, line, button] of [
    ["000123479", "It opens when this TIN is verified.", "Verify this TIN"],
    ["000123487", "Buwiz is verifying this TIN. It usually takes a day.", null],
    ["000124391", "Buwiz could not verify this TIN.", null],
  ] as const) {
    const app = await start(WIDE, { boxes: "locks", start: `tp=${root};view=mail` });
    await app.waitFor("id:mail-switch-one");
    await app.press("id:mail-switch-one");
    await app.waitFor("id:mail-lock");
    expect(app.texts()).toContain("No mail box yet");
    expect(app.texts()).toContain("Nothing to read");
    expect(says(app, "id:mail-lock-line")).toBe(line);
    expect(app.shows("id:mail-verify")).toBe(button !== null);
    if (button === null) continue;
    expect(says(app, "id:mail-verify")).toBe(button);
    await app.press("id:mail-verify");
    await app.waitUntil(() => route(app).startsWith("profile "));
    expect(openNow(app)).toBe(`${root}-00000`);
  }
}, 60000);

test("desktop: in a narrow desktop window both columns can still be read", async () => {
  for (const width of [860, 700]) {
    const app = await start({ name: "small", width, height: 800, platform: "macos" }, { long: true });
    await app.waitFor("id:mail-letter");
    const [list, letter] = [app.layout("id:mail-list-pane")!, app.layout("id:mail-letter")!];
    expect(list.width).toBeGreaterThanOrEqual(230);
    expect(letter.width).toBeGreaterThanOrEqual(260);
    expect(list.x + list.width).toBeLessThanOrEqual(letter.x);
    for (const part of ["id:mail-fact-for", "id:mail-fact-when", "id:mail-see-original", "id:mail-print", "id:mail-switch"]) {
      const box = app.layout(part)!;
      expect(box.clipped).toBe(false);
      expect(box.x + box.width).toBeLessThanOrEqual(width);
    }
  }
});

test("desktop: the keys alone: down the list, a letter opened with Enter, and Escape closes it", async () => {
  const app = await start(WIDE, { boxes: "one" });
  await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 0619E for Nov 2026");
  await app.press(row("santos-1601c-nov"));
  await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 1601C for Nov 2026");
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() => says(app, "id:mail-heading") === "The BIR has your 1601C for Oct 2026");
  expect(says(app, "id:mail-fact-branch")).toBe("Cebu branch");
  await app.keyboard.press("escape");
  await app.waitFor("id:mail-pick");
  expect(app.texts()).toContain("Pick a letter");
});

// ---------------------------------------------------------------- the phone

/** The cards' places from the left, as the strip holds them. */
const cardOrder = (app: App, ...roots: string[]): string[] =>
  roots.map((root) => ({ root, x: app.layout(`id:mail-card-${root}`)!.x })).sort((a, b) => a.x - b.x).map((c) => c.root);

test("phone: one TIN is one card over the whole width, without \"All mail\"", async () => {
  const app = await start(PHONE, { boxes: "one" });
  await app.waitFor("id:mail-card-000123453");
  expect(app.shows("id:mail-card-all")).toBe(false);
  expect(app.layout("id:mail-card-000123453")!.width).toBe(362);
  expect(says(app, "id:mail-card-000123453")).toBe("Santos Bakery, 000123453@buwiz.com, 2 new");
  expect(app.shows("role:button[Santos Bakery]")).toBe(false);
  expect(app.shows("id:mail-branches")).toBe(true);
});

test("phone: \"All mail\" is first, then the TINs with new letters, the others, and those without a box; reading a letter moves no card", async () => {
  const app = await start(PHONE);
  const roots = ["all", "000123453", "000123461", "000000000", "000123479"];
  expect(cardOrder(app, ...roots)).toEqual(roots);
  expect(says(app, "id:mail-card-all")).toBe("All mail, 3 mail boxes, 4 new");
  expect(says(app, "id:mail-card-000123479")).toBe("Lim Trading, Not verified yet");
  for (const id of ["santos-0619e-nov", "santos-1601c-nov"]) {
    await app.press(row(id));
    await app.waitFor(mark(id), { state: "gone" });
    await closeLetter(app, PHONE);
  }
  expect(says(app, "id:mail-card-000123453")).toBe("Santos Bakery, 000123453@buwiz.com");
  expect(cardOrder(app, ...roots)).toEqual(roots);
  // The next visit puts them in order again.
  await app.press("id:tab-home");
  await app.waitFor("id:home");
  await app.press("id:tab-mail");
  await app.waitFor("id:mail");
  expect(cardOrder(app, ...roots)).toEqual(["all", "000123461", "000000000", "000123453", "000123479"]);
});

test("phone: a swipe shows the next box from its top, with its branches; the open taxpayer stays", async () => {
  const app = await start(PHONE);
  const top = app.layout("id:mail-letters")!.y;
  await app.scroll("id:mail-scroll", 200);
  await app.waitUntil(() => app.layout("id:mail-letters")!.y < top);
  await app.scroll("id:mail-strip", 344);
  await app.waitUntil(() => app.accessibility("id:mail-card-000123453")?.selected === true);
  await app.waitUntil(() => listed(app).length === 6);
  await app.waitUntil(() => app.layout("id:mail-letters")!.y === top);
  expect(app.shows("id:mail-branches")).toBe(true);
  expect(openNow(app)).toBe("000123453-00000");
  // A branch here is a look only: the app's own branch stays.
  await app.press("id:mail-branch-00003");
  await app.waitUntil(() => listed(app).length === 1);
  expect(openNow(app)).toBe("000123453-00000");
  await app.scroll("id:mail-strip", 344);
  await app.waitUntil(() => app.accessibility("id:mail-card-000123461")?.selected === true);
  await app.waitUntil(() => listed(app).length === 3);
  expect(app.shows("id:mail-branches")).toBe(false);
  expect(openNow(app)).toBe("000123453-00000");
});

test("tablet: another taxpayer in the tax profile sheet brings that TIN's card to the front", async () => {
  const app = await start({ name: "tablet", width: 1032, height: 1376, platform: "ios" });
  expect(app.shows("id:mail-cards")).toBe(true);
  await app.press("id:nb-taxpayer");
  await app.waitFor("id:panel-tp-000123461");
  await app.press("id:panel-tp-000123461");
  await app.waitUntil(() => app.accessibility("id:mail-card-000123461")?.selected === true);
  expect(listed(app).length).toBe(3);
});

test("phone: up to eight TINs have dots; from nine on a button says which one shows and opens the list of them all", async () => {
  const eight = await start(PHONE, { boxes: "firm", tins: 8 });
  await eight.waitFor("id:mail-card-all");
  expect(eight.shows("id:mail-whose-open")).toBe(false);
  expect(eight.shows("role:button[Abad Sari-Sari Store]")).toBe(true);
  await eight.press("role:button[Abad Sari-Sari Store]");
  await eight.waitUntil(() => eight.accessibility("id:mail-card-000124108")?.selected === true);

  const app = await start(PHONE, { boxes: "firm", tins: 9 });
  await app.waitFor("id:mail-whose-open");
  expect(app.shows("id:mail-whose-open >> text:All 9 TINs")).toBe(true);
  // Aquino and Domingo have new letters, so Abad is third.
  await app.press("id:mail-card-000124108");
  await app.waitFor("id:mail-whose-open >> text:3 of 9");
  await app.press("id:mail-whose-open");
  await app.waitFor("id:mail-whose-find");
  expect(app.texts()).toContain("Whose mail?");
  await app.type("id:mail-whose-find", "nobody");
  await app.waitFor("id:mail-whose-none");
  await app.clear("id:mail-whose-find");
  await app.type("id:mail-whose-find", "000-124-181");
  await app.waitUntil(() => !app.shows("id:mail-whose-000124108"));
  await app.press("id:mail-whose-000124181");
  await app.waitFor("id:mail-whose-find", { state: "gone" });
  await app.waitFor("id:mail-whose-open >> text:9 of 9");
  expect(listed(app).every((name) => name.includes("Garcia Rice Mill"))).toBe(true);
  // Its card came to the front.
  await app.waitUntil(() => app.layout("id:mail-card-000124181")!.x >= 0 && app.layout("id:mail-card-000124181")!.x < 60);
});

test("phone: a card gives its address; \"All mail\" and a TIN without a box have none to give", async () => {
  const app = await start(PHONE);
  await app.press("id:mail-card-000123453");
  await app.waitUntil(() => app.accessibility("id:mail-card-000123453")?.selected === true);
  await app.press("id:mail-copy-000123453");
  await app.waitFor("text:Copied 000123453@buwiz.com");
  expect(app.clipboard()).toBe("000123453@buwiz.com");
  for (const none of ["id:mail-copy-all", "id:mail-copy-undefined", "id:mail-copy-000123479"]) expect(app.shows(none)).toBe(false);
});

test("phone: a TIN without a box says why, and what to do where there is something to do", async () => {
  const app = await start(PHONE, { boxes: "locks" });
  for (const [root, line, button] of [
    ["000123487", "Buwiz is verifying this TIN. It usually takes a day.", null],
    ["000124391", "Buwiz could not verify this TIN.", null],
    ["000123496", "The registered name does not match. Check it on your account.", "Fix it"],
    ["000123479", "It opens when this TIN is verified.", "Verify this TIN"],
  ] as const) {
    await app.press(`id:mail-card-${root}`);
    await app.waitUntil(() => app.shows("id:mail-lock-line") && says(app, "id:mail-lock-line") === line);
    expect(app.shows("id:mail-verify")).toBe(button !== null);
    if (button !== null) expect(says(app, "id:mail-verify")).toBe(button);
    // A TIN without a tax profile on this device is fixed on the account's own page.
    if (root === "000123496") {
      await app.press("id:mail-verify");
      expect(app.openedUrls()).toEqual(["https://account.buwiz.example.test/tins/000123496/fix"]);
    }
  }
  await app.press("id:mail-verify");
  await app.waitUntil(() => route(app).startsWith("profile "));
  expect(openNow(app)).toBe("000123479-00000");
});

test("phone: the header's search looks through the letters by name, TIN, form and month; closing it brings them all back", async () => {
  const app = await start(PHONE);
  await app.press("id:nb-search");
  await app.waitFor("id:mail-search");
  for (const [words, found] of [["reyes", 3], ["000-123-461", 3], ["000123461", 3], ["0619e", 2], ["november 2026", 4], ["cebu 1601c", 1]] as const) {
    await app.type("id:mail-search", words);
    await app.waitUntil(() => listed(app).length === found);
    await app.clear("id:mail-search");
    await app.waitUntil(() => listed(app).length === 10);
  }
  await app.type("id:mail-search", "nothing like it");
  await app.waitFor("id:mail-no-match");
  expect(app.texts()).toContain("Nothing found");
  expect(app.shows("id:palette-input")).toBe(false);
  await app.press("id:nb-search");
  await app.waitFor("id:mail-search", { state: "gone" });
  expect(listed(app).length).toBe(10);
});

test("phone: a letter goes on to the next one of the list; the last has none, and closing leaves the list where it was", async () => {
  const app = await start(PHONE, { boxes: "one" });
  await app.scroll("id:mail-scroll", 150);
  await app.press(row("santos-1601c-oct"));
  await app.waitFor("id:mail-short");
  const place = app.layout("id:mail-letters")!.y;
  expect(says(app, "id:mail-heading")).toBe("The BIR has your 1601C for Oct 2026");
  await original(app, PHONE);
  expect(app.shows("id:mail-short")).toBe(false);
  await app.press("id:mail-words-short");
  await app.waitFor("id:mail-short");
  await original(app, PHONE);
  // The next letter begins with its short words again.
  await app.press("id:mail-next");
  await app.waitUntil(() => app.shows("id:mail-short") && says(app, "id:mail-heading") === "The BIR has your 2551Q for Q3 2026");
  expect(app.enabled("id:mail-next")).toBe(false);
  await closeLetter(app, PHONE);
  expect(app.layout("id:mail-letters")!.y).toBe(place);
});

test("phone: the system's Back and a pull at its head close a letter too", async () => {
  const app = await start(PHONE, { boxes: "one" });
  await app.press(row("santos-1601c-oct"));
  await app.waitFor("id:mail-short");
  await app.back();
  await app.waitFor("id:mail-close", { state: "gone" });
  expect(app.shows("id:mail")).toBe(true);
  await app.press(row("santos-1601c-oct"));
  await app.waitFor("id:mail-short");
  await app.clock!.runFor(600);
  await app.drag("id:mail-words", { x: 0, y: 400 });
  await app.waitFor("id:mail-close", { state: "gone" });
  expect(app.shows("id:mail")).toBe(true);
});

test("phone: \"Share\" hands the letter's plain text to the system, and says nothing when the person closes the sheet", async () => {
  for (const action of ["shared", "dismissed"]) {
    const app = await start(PHONE, { boxes: "one" });
    await app.fake("nsh-extra/share", "answer", [{ action }]);
    await app.press(row("santos-1601c-oct"));
    await app.waitFor("id:mail-share");
    expect(app.shows("id:mail-copy-letter")).toBe(false);
    await original(app, PHONE);
    await app.waitFor("id:mail-original-text");
    const text = says(app, "id:mail-original-text");
    await app.press("id:mail-share");
    const shares = (await app.fake("nsh-extra/share", "shares", [])) as unknown as Record<string, unknown>[];
    expect(shares.length).toBe(1);
    expect(shares[0]).toMatchObject({ title: "Tax Return Receipt Confirmation", text, anchored: true });
    expect(app.texts().some((t) => t.includes("could not be shared"))).toBe(false);
  }
});

test("phone: where the system has no share sheet the button copies the letter's plain text", async () => {
  const app = await start(PHONE, { boxes: "one" });
  await app.press(row("santos-1601c-oct"));
  await app.waitFor("id:mail-copy-letter");
  expect(app.shows("id:mail-share")).toBe(false);
  await original(app, PHONE);
  await app.waitFor("id:mail-original-text");
  const text = says(app, "id:mail-original-text");
  await app.press("id:mail-copy-letter");
  await app.waitFor("text:Copied the letter");
  expect(app.clipboard()).toBe(text);
});

test("phone: the letters stand under their days: today, yesterday, this year's without a year, last year's with it", async () => {
  const app = await start(PHONE, { boxes: "one", letters: "days", waiting: false });
  await app.waitFor(row("today"));
  const days = app.texts().filter((t) => /^(Today|Yesterday|[A-Z][a-z]+ \d{1,2}(, \d{4})?)$/.test(t));
  expect(days).toEqual(["Today", "Yesterday", "December 10", "December 10, 2025"]);
  expect(app.shows(`${row("today")} >> text:9:05 AM`)).toBe(true);
});
