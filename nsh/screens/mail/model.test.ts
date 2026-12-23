// Mail's words and lists: periods, Philippine days, whose box, which letters show. Pure, no app and no host. Every name and TIN is made up.
import { expect, test } from "nsh/test";
import type { MailLetter, MailPeriod, MailState, MailWaiting, ReturnRow, Taxpayer, TinStatusRow } from "../../bir";
import {
  badge, bellLetters, boxCount, boxesOf, clip, clockTime, confirms, dayGroups, dayHeading, firstToOpen, fromOf, fullTime, letterWords, nearTime, newByBox, newFirst,
  nextAfter, noBoxLine, periodLong, periodShort, phoneLine, returnsByLetter, rowLabel, rowsOf, sentDay, shortDay, shownRows, waitingOf, waitingWords, whoOf, wideLines,
} from "./model";

/** A moment by the clock in Manila. */
const ph = (y: number, m: number, d: number, h = 0, min = 0): number => Date.UTC(y, m - 1, d, h - 8, min) / 1000;
/** December 12, 2026, 10:00 in the morning in Manila. */
const NOW = new Date(ph(2026, 12, 12, 10) * 1000);

const period = (kind: MailPeriod["kind"], year: number, more: Partial<MailPeriod> = {}): MailPeriod => ({ kind, year, month: null, quarter: null, day: null, ...more });
const NOV = period("month", 2026, { month: 11 });

let count = 0;
const letter = (more: Partial<MailLetter> = {}): MailLetter => ({
  id: `letter-${++count}`, profile_id: "row-1", tin: "000-123-453-00000", file_name: null, form: "1601C", form_name: "Monthly return", period: NOV, amended: false,
  bir_received_at: ph(2026, 12, 10, 14, 14), received_at: ph(2026, 12, 10, 14, 20), stored_at: ph(2026, 12, 10, 14, 20), access: "own", test: false, is_new: true,
  text_here: false, ...more,
});

const branch = (code: string, label: string, access: "own" | "lent" = "own") => ({ profile_id: `row-${code}`, code, name: label, label, access });
const STATE: MailState = {
  on: true, ready: true, new_count: 0, revision: 1, checked_at: null, stale: false,
  boxes: [
    { tin: "000-123-453", name: "Santos Bakery", address: "000123453@buwiz.com", test: false, branches: [branch("00000", "Head office"), branch("00003", "Santos Bakery Cebu")] },
    { tin: "000-222-111", name: "Reyes Hardware", address: "000222111@buwiz.com", test: false, branches: [branch("00000", "Head office", "lent")] },
  ],
};
const taxpayer = (root: string, name: string, branches: { code: string; name: string }[]): Taxpayer =>
  ({ tin_root: root, name, branches: branches.map((b) => ({ ...b, is_head_office: b.code === "00000" })) }) as unknown as Taxpayer;
const tinRow = (root: string, more: Partial<TinStatusRow> = {}): TinStatusRow => ({
  profile_id: "row", tin_root: root, branch: "00000", state: "fix", server_status: "unverified", message: null, action_url: null, test_only: false, can_send: false,
  owned_elsewhere: false, shared: null, access_request: null, share: "none", ask_again_at: null, share_note: null, stale: false, fetched_at: 0, ...more,
});

test("a period reads short in lists and long on the phone's letter", () => {
  const words = (p: MailPeriod | null) => [periodShort(p), periodLong(p)];
  expect(words(NOV)).toEqual(["Nov 2026", "November 2026"]);
  expect(words(period("quarter", 2026, { quarter: 3 }))).toEqual(["Q3 2026", "3rd quarter 2026"]);
  expect(words(period("year", 2025))).toEqual(["2025", "2025"]);
  expect(words(period("day", 2026, { month: 6, day: 15 }))).toEqual(["Jun 15, 2026", "June 15, 2026"]);
  expect(words(null)).toEqual([null, null]);
  // A part that is missing is no period, never "undefined 2026".
  expect(words(period("month", 2026))).toEqual([null, null]);
  expect(words(period("quarter", 2026))).toEqual([null, null]);
  expect(words(period("day", 2026, { month: 6 }))).toEqual([null, null]);
});

test("days and times are Philippine time, with the year when it is another one", () => {
  // Midnight in Manila is four in the afternoon of the day before in UTC.
  expect(shortDay(Date.UTC(2026, 11, 9, 16, 0) / 1000, NOW)).toBe("Dec 10");
  expect(shortDay(Date.UTC(2026, 11, 9, 15, 59) / 1000, NOW)).toBe("Dec 9");
  expect(shortDay(ph(2025, 12, 10), NOW)).toBe("Dec 10, 2025");
  expect([clockTime(ph(2026, 12, 10, 14, 14)), clockTime(ph(2026, 12, 10, 0, 5)), clockTime(ph(2026, 12, 10, 12, 0))]).toEqual(["2:14 PM", "12:05 AM", "12:00 PM"]);
  expect(fullTime(ph(2026, 12, 10, 14, 14))).toBe("Dec 10, 2026, 2:14 PM");
  expect([ph(2026, 12, 12, 0), ph(2026, 12, 11, 23, 59), ph(2026, 12, 10), ph(2025, 12, 10)].map((t) => dayHeading(t, NOW))).toEqual([
    "Today", "Yesterday", "December 10", "December 10, 2025",
  ]);
  expect([nearTime(ph(2026, 12, 12, 9), NOW), nearTime(ph(2026, 12, 10, 14, 14), NOW)]).toEqual(["Today, 9:00 AM", "Dec 10, 2:14 PM"]);
  expect([sentDay(ph(2026, 12, 12, 8), NOW), sentDay(ph(2026, 12, 11), NOW), sentDay(ph(2026, 12, 10), NOW), sentDay(null, NOW)]).toEqual([
    "Sent today", "Sent yesterday", "Sent Dec 10", "Sent",
  ]);
});

test("a box and its branches carry the device's own names first, then the account's", () => {
  const boxes = boxesOf(STATE, [taxpayer("000123453", "Santos Bakery Shop", [{ code: "00000", name: "Main" }, { code: "00003", name: "Cebu branch" }])], []);
  expect(boxes.map((b) => b.name)).toEqual(["Santos Bakery Shop", "Reyes Hardware"]);
  expect(boxes[0].branches).toEqual([{ code: "00000", name: "Head office" }, { code: "00003", name: "Cebu branch" }]);
  // A branch named as the taxpayer says nothing: the account's label stands.
  const same = boxesOf(STATE, [taxpayer("000123453", "Santos Bakery", [{ code: "00003", name: "Santos Bakery" }])], []);
  expect(same[0].branches[1].name).toBe("Santos Bakery Cebu");
  expect(boxCount(boxes)).toBe("2 mail boxes");
  expect(boxCount(boxes.slice(0, 1))).toBe("1 mail box");
});

test("a TIN without a box: a lock while it is not verified, nothing for a shared TIN or a test TIN", () => {
  const rows = [
    tinRow("000333001"),
    tinRow("000333002", { server_status: "pending", message: "Buwiz is checking this TIN." }),
    tinRow("000333003", { server_status: "needs_fix", message: "The photo is not clear.", action_url: "https://account.buwiz.com/tins/fix" }),
    tinRow("000333004", { server_status: "rejected", message: "This TIN could not be verified." }),
    tinRow("000333005", { shared: { role: "file", since: null }, share: "full" }),
    tinRow("000333006", { test_only: true }),
    tinRow("000333007", { owned_elsewhere: true, share: "can_ask" }),
    tinRow("000333008", { server_status: "approved" }),
    tinRow("000333009", { server_status: null, profile_id: null, state: "not_activated" }),
    // Its box is there: no lock beside it.
    tinRow("000123453"),
  ];
  const locks = boxesOf(STATE, [], rows).filter((b) => b.lock);
  expect(locks.map((b) => [b.tin, b.lock!.line, b.lock!.action])).toEqual([
    ["000-333-001", "It opens when this TIN is verified.", "verify"],
    ["000-333-002", "Buwiz is checking this TIN.", null],
    ["000-333-003", "The photo is not clear.", "fix"],
    ["000-333-004", "This TIN could not be verified.", null],
    ["000-333-009", "It opens when this TIN is verified.", "verify"],
  ]);
  // Without the account's list nobody knows which TIN is not verified and which one is shared.
  expect(boxesOf(STATE, [taxpayer("000333001", "Lim Trading", [])], []).some((b) => b.lock)).toBe(false);
  expect(noBoxLine([rows[4]])).toContain("Your clients can let you read their mail");
  expect(noBoxLine([])).toBe("It opens when a TIN is verified.");
});

test("the cards: new letters first, then the others, a TIN without a box last", () => {
  const boxes = boxesOf(STATE, [], [tinRow("000333001")]);
  expect(newFirst(boxes, new Map())).toEqual(["000123453", "000222111", "000333001"]);
  expect(newFirst(boxes, new Map([["000222111", 2]]))).toEqual(["000222111", "000123453", "000333001"]);
});

test("the newest letter stands first, by the BIR's time, also inside one day", () => {
  const boxes = boxesOf(STATE, [], []);
  const early = letter({ bir_received_at: ph(2026, 12, 10, 9), received_at: ph(2026, 12, 10, 18) });
  const late = letter({ bir_received_at: ph(2026, 12, 10, 14) });
  const plain = letter({ bir_received_at: null, received_at: ph(2026, 12, 11, 7) });
  const rows = rowsOf([early, late, plain], boxes);
  expect(rows.map((r) => r.id)).toEqual([plain.id, late.id, early.id]);
  expect(dayGroups(rows, NOW).map((g) => [g.heading, g.rows.length])).toEqual([["Yesterday", 1], ["December 10", 2]]);
});

test("Mail says that the BIR has a return only where the BIR's own lines are", () => {
  const sure = letter();
  expect(confirms(sure)).toBe(true);
  expect(letterWords(sure)).toMatchObject({ tag: "From the BIR, checked", heading: "The BIR has your 1601C for Nov 2026", over: "The BIR has your", form: "1601C", period: "November 2026", came: false, at: sure.bir_received_at });
  for (const less of [letter({ form: null }), letter({ period: null }), letter({ bir_received_at: null })]) {
    expect(confirms(less)).toBe(false);
    expect(letterWords(less)).toMatchObject({ tag: "From the BIR, checked", heading: "A letter from the BIR", form: null, period: null, came: true, at: less.received_at });
    expect(rowsOf([less], [])[0].title).toBe("A letter from the BIR");
  }
});

test("an amended return says so in the list and in the letter", () => {
  const amended = letter({ amended: true });
  expect(rowsOf([amended], [])[0].title).toBe("1601C Nov 2026 · amended");
  expect(letterWords(amended).heading).toBe("The BIR has your amended 1601C for Nov 2026");
});

test("a test letter is marked everywhere and never shows who sent it", () => {
  const bare = letter({ test: true, form: null, form_name: null, period: null, bir_received_at: null });
  expect(letterWords(bare)).toMatchObject({ tag: "Test letter, not from the BIR", heading: "A test letter", came: true });
  const named = letter({ test: true });
  expect(letterWords(named).heading).toBe("A test letter for 1601C, Nov 2026");
  const [row] = rowsOf([named], []);
  expect(wideLines(row, null).small).toBe("1601C Nov 2026 · test letter");
  expect(phoneLine(row, false)).toBe("Head office · test letter");
  const text = { from: "someone@example.com", to: "000123453@buwiz.com", date: null, subject: null, text: "" };
  expect(fromOf(named, text)).toBe("Buwiz");
  expect(fromOf(bare, text)).toBe("Your own address");
  expect(fromOf(letter(), { ...text, from: "ebirforms-noreply@bir.gov.ph" })).toBe("ebirforms-noreply@bir.gov.ph");
});

test("the computer's two lines: whose letter on all taxpayers, what it is on one", () => {
  const boxes = boxesOf(STATE, [], []);
  const [cebu, hardware] = rowsOf([letter({ tin: "000-123-453-00003", bir_received_at: ph(2026, 12, 11) }), letter({ tin: "000-222-111-00000", bir_received_at: ph(2026, 12, 10, 11, 2) })], boxes);
  expect(wideLines(cebu, null)).toEqual({ bold: "Santos Bakery · Santos Bakery Cebu", small: "1601C Nov 2026" });
  expect(wideLines(cebu, boxes[0])).toEqual({ bold: "1601C Nov 2026", small: "Santos Bakery Cebu" });
  // One branch only: the time says more than "Head office".
  expect(wideLines(hardware, boxes[1])).toEqual({ bold: "1601C Nov 2026", small: "11:02 AM" });
  expect([whoOf(hardware), phoneLine(hardware, true), phoneLine(hardware, false)]).toEqual(["Reyes Hardware", "Reyes Hardware", "Head office"]);
  expect(rowLabel({ ...hardware }, NOW)).toBe("New: 1601C Nov 2026, Reyes Hardware, Dec 10, 11:02 AM");
  expect(rowLabel(rowsOf([letter({ is_new: false })], boxes)[0], NOW)).toBe("1601C Nov 2026, Santos Bakery, Dec 10, 2:14 PM, read");
});

test("a letter for a branch nobody has names the branch by its code", () => {
  const [row] = rowsOf([letter({ tin: "000-123-453-00007" })], boxesOf(STATE, [], []));
  expect(whoOf(row)).toBe("Santos Bakery · Branch 00007");
});

test("the search: every typed word, the TIN with and without dashes, the long period", () => {
  const boxes = boxesOf(STATE, [], []);
  const rows = rowsOf([letter(), letter({ tin: "000-222-111-00000", form: "2550Q", period: period("quarter", 2026, { quarter: 3 }) })], boxes);
  const found = (query: string, ownerOnly = false) => shownRows(rows, { root: null, branch: null, query, ownerOnly }).map((r) => r.form);
  expect(found("").length).toBe(2);
  expect(found("november 2026")).toEqual(["1601C"]);
  expect(found("hardware 2550q")).toEqual(["2550Q"]);
  expect(found("000-222")).toEqual(["2550Q"]);
  expect(found("000222111")).toEqual(["2550Q"]);
  expect(found("nobody")).toEqual([]);
  // The computer's field finds a taxpayer, not a form.
  expect(found("2550q", true)).toEqual([]);
  expect(shownRows(rows, { root: "000123453", branch: "00003", query: "" })).toEqual([]);
});

test("counts, the letter that opens by itself, and the next one", () => {
  const list = [
    letter({ test: true, bir_received_at: null, received_at: ph(2026, 12, 12, 9) }),
    letter({ bir_received_at: ph(2026, 12, 11) }),
    letter({ tin: "000-222-111-00000", is_new: false, bir_received_at: ph(2026, 12, 10) }),
  ];
  const rows = rowsOf(list, boxesOf(STATE, [], []));
  expect([...newByBox(rows)]).toEqual([["000123453", 2]]);
  expect(firstToOpen(rows)).toBe(list[1].id);
  expect(firstToOpen(rows.slice(0, 1))).toBe(null);
  expect([nextAfter(rows, list[0].id), nextAfter(rows, list[2].id), nextAfter(rows, "gone")]).toEqual([list[1].id, null, null]);
  expect([badge(0), badge(7), badge(99), badge(100)]).toEqual(["", "7", "99", "99+"]);
});

test("the bell: every new letter, but not the one a return on this device tells of", () => {
  const [old, told, early, late] = [
    letter({ is_new: false }), letter({ bir_received_at: ph(2026, 12, 11) }), letter({ bir_received_at: ph(2026, 12, 9) }), letter({ bir_received_at: ph(2026, 12, 12) }),
  ];
  const here = returnsByLetter([{ id: 7, account_confirmation: null }, { id: 8, account_confirmation: { id: told.id } }] as unknown as ReturnRow[]);
  expect(bellLetters([old, told, early, late], boxesOf(STATE, [], []), here).map((r) => r.id)).toEqual([late.id, early.id]);
});

test("a return without a letter: the last sent first, in the letters' words", () => {
  const boxes = boxesOf(STATE, [], []);
  const wait = (more: Partial<MailWaiting>): MailWaiting => ({ tin: "000-123-453-00000", form: "1601C", form_name: "Monthly return", period: NOV, amended: false, sent_at: ph(2026, 12, 10), return_key: null, ...more });
  const rows = waitingOf([wait({}), wait({ tin: "000-123-453-00003", form: "2551Q", form_name: "Quarterly percentage tax return", period: period("quarter", 2026, { quarter: 3 }), amended: true, sent_at: ph(2026, 12, 11) })], boxes);
  expect(rows.map((r) => [r.form, r.period, whoOf(r)])).toEqual([["2551Q", "Q3 2026 · amended", "Santos Bakery · Santos Bakery Cebu"], ["1601C", "Nov 2026", "Santos Bakery"]]);
  expect([waitingWords(1), waitingWords(3)]).toEqual(["1 return has no letter yet", "3 returns have no letter yet"]);
  expect(new Set(rows.map((r) => r.key)).size).toBe(2);
  expect(shownRows(rows, { root: null, branch: null, query: "percentage" }).map((r) => r.form)).toEqual(["2551Q"]);
});

test("a long name is cut for a place that holds one line", () => {
  expect(clip("Santos Bakery", 24)).toBe("Santos Bakery");
  expect(clip("Santos Bakery and Pastry Supplies Trading", 24)).toBe("Santos Bakery and Pastr…");
});
