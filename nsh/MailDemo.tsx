// A test fixture, not a screen: the frame over a scratch database with a made-up account's mail, for screens/mail/Mail.test.tsx and the
// pictures of the page. Nothing here reaches a server: Mail's host functions, the account's list of TINs and its sign-in are stand-ins, and
// every name, TIN, address and letter is made up. What a test asks for goes in `open(entry, { host: { params } })`:
//   boxes     "few" (default): Santos Bakery (own, two branches), Reyes Hardware (shared with this account), a test TIN, and Lim Trading,
//                         which is not verified and has no box
//             "one"       Santos Bakery alone
//             "locks"     Santos Bakery, and four own TINs without a box: not verified, being checked, to be fixed (no tax profile here), refused
//             "waits"     two own TINs, not verified and being checked: no box at all
//             "firm"      24 TINs shared with this account; `tins` takes the first of them. Three have a tax profile on this device
//             "firstDay"  the same firm before a client lets it read: shared TINs, no box
//             "none"      no TIN and no tax profile at all
//   letters   what Santos Bakery's box holds: "some" (default); "none" (then no box has a letter); "kinds": one letter of each kind (KINDS);
//             "days": today, yesterday, this year, last year; "many": 120 new ones
//   waiting   false: no return waits for its letter
//   long      true: Santos Bakery has a name of 61 letters
//   stranger  true: a tax profile on this device whose TIN is not on the account (Quizon Photo Studio)
//   on        false: Mail is switched off
//   ready     false: the first letters are not here yet; "partly": only Reyes Hardware's are
//   stale     true: the last try for new letters failed
//   opens     "offline", "limit" or "gone": what opening a letter answers whose words are not on this device yet
//   returns   true: the return that Santos Bakery's 2551Q letter confirms is on this device, and one that a test letter (KINDS) was sent for
//   pin       true: the device has a PIN (1234), so that the app can be locked
//   start     the dev route (default "view=mail"; "theme=dark;tp=000123461;view=mail")
// What changes while the app runs, a test sends with `app.host.send("mail", change)`: see Change. What Mail asked the host for, the open
// taxpayer and the route stand in texts nobody sees: "call mark_mail_read(santos-1601c-nov)", "open 000123453-00000", "at mail {}".
// The letters' days count back from the clock: at 10 in the morning of December 23, 2026 in the Philippines they are the drawing's.
// It sits at the nsh root because a real-window run serves assets (fonts, icons) from the entry's folder down.
import { host, mount, signal, Text, untracked, View } from "nsh";
import "./theme/fonts";
import {
  bir, type AccountConfirmationRow, type MailBox, type MailLetter, type MailLetterText, type MailPeriod, type MailState, type MailWaiting, type ReturnRow,
  type TinStatusRow,
} from "./bir";
import { warmForms } from "./bir/testing";
import { refreshTins } from "./screens/taxpayer/tins";
import { app } from "./shell/app";
import { Shell } from "./shell/Shell";
import { MAIL_KEYS, MAIL_OFF, store } from "./shell/store";

type Opens = "ok" | "offline" | "limit" | "gone";

interface Params {
  boxes?: "few" | "one" | "locks" | "waits" | "firm" | "firstDay" | "none";
  tins?: number;
  letters?: "some" | "none" | "kinds" | "days" | "many";
  waiting?: false;
  long?: true;
  stranger?: true;
  on?: false;
  ready?: false | "partly";
  stale?: true;
  opens?: Opens;
  returns?: true;
  pin?: true;
  start?: string;
}

/** What a test changes while the app runs. */
interface Change {
  /** The server switches Mail off. */
  off?: true;
  /** The first letters are here. */
  ready?: true;
  stale?: boolean;
  opens?: Opens;
  /** The next try for new letters goes well: the first letters are here, nothing is stale. */
  heals?: true;
  /** A new letter for Reyes Hardware: "reyes-0619e-nov", the newest of all. */
  arrive?: true;
  /** The client with these nine digits takes the permission back: the box goes, and its letters. */
  gone?: string;
  /** Somebody else signs in: the taxpayer with these nine digits. */
  session?: string;
}

const p = host.params as Params;
// The host builds its forms on the first form call: here, not inside a test's two seconds.
if (p.returns) warmForms();

// ---------------------------------------------------------------- days and periods

const NOW = Math.floor(Date.now() / 1000);
const DAY = 24 * 3600;
const MANILA = 8 * 3600;

/** A time of the clock in Manila ("14:14"), so many days ago. */
function ago(days: number, clock: string): number {
  const [hour, minute] = clock.split(":").map(Number);
  return (Math.floor((NOW + MANILA) / DAY) - days) * DAY - MANILA + hour * 3600 + minute * 60;
}

const month = (year: number, m: number): MailPeriod => ({ kind: "month", year, month: m, quarter: null, day: null });
const quarter = (year: number, q: number): MailPeriod => ({ kind: "quarter", year, month: null, quarter: q, day: null });
const NOV = month(2026, 11);
const OCT = month(2026, 10);
const Q3 = quarter(2026, 3);

// ---------------------------------------------------------------- people

interface Person {
  /** The nine digits. */
  root: string;
  name: string;
  branches: Record<string, string>;
  access: "own" | "lent";
}

const HEAD = { "00000": "Head office" };
const person = (root: string, name: string, access: "own" | "lent" = "own", branches: Record<string, string> = HEAD): Person => ({ root, name, access, branches });

const SANTOS = person("000123453", p.long ? "Santos Bakery and Confectionery Supplies of Quezon City North" : "Santos Bakery", "own", { ...HEAD, "00003": "Cebu branch" });
const REYES = person("000123461", "Reyes Hardware", "lent");
const LIM = person("000123479", "Lim Trading");
const CRUZ = person("000123487", "Cruz Dental Clinic");
const OCAMPO = person("000123496", "Ocampo Bakeshop");
const QUIZON = person("000124391", "Quizon Photo Studio");
const TEST = person("000000000", "Test TIN");

const FIRM_ROOTS = [
  "000124108", "000124116", "000124124", "000124132", "000124149", "000124157", "000124165", "000124173", "000124181", "000124190", "000124204", "000124212",
  "000124220", "000124238", "000124245", "000124253", "000124261", "000124279", "000124287", "000124296", "000124309", "000124317", "000124325", "000124333",
];
const FIRM_NAMES = [
  "Abad Sari-Sari Store", "Aquino Printing", "Bautista Boat Supply", "Cruz Dental Clinic", "Dela Paz Catering", "Domingo Auto Parts", "Espino Garments",
  "Flores Flower Shop", "Garcia Rice Mill", "Hernandez Optical", "Ilagan Water Station", "Javier Furniture", "Lacson Pharmacy", "Manalo Hardware",
  "Navarro Tutorials", "Ocampo Bakeshop", "Pascual Trucking", "Quizon Photo Studio", "Ramos Poultry", "Salazar Travel", "Tan Electronics", "Uy Grocery",
  "Villanueva Law Office", "Yap Motor Repair",
];
const FIRM = FIRM_ROOTS.map((root, i) => person(root, FIRM_NAMES[i], "lent", i % 6 === 1 ? { ...HEAD, "00001": "Quezon City branch" } : HEAD)).slice(0, p.tins ?? 24);

const dashed = (root: string): string => `${root.slice(0, 3)}-${root.slice(3, 6)}-${root.slice(6)}`;
const addressOf = (root: string): string => `${root}@buwiz.com`;

const boxOf = (who: Person): MailBox => ({
  tin: dashed(who.root),
  name: who.name,
  address: addressOf(who.root),
  test: who === TEST,
  branches: Object.entries(who.branches).map(([code, label]) => ({ profile_id: `row-${who.root}-${code}`, code, name: who.name, label, access: who.access })),
});

// ---------------------------------------------------------------- the account's list of TINs

const ACCOUNT = "https://account.buwiz.example.test/tins";

const tinRow = (root: string, more: Partial<TinStatusRow> = {}): TinStatusRow => ({
  profile_id: `row-${root}-00000`, tin_root: root, branch: "00000", state: "activated", server_status: "approved", message: null, action_url: null, test_only: false,
  can_send: true, owned_elsewhere: false, shared: null, access_request: null, share: "none", ask_again_at: null, share_note: null, stale: false, fetched_at: NOW, ...more,
});
const verified = (who: Person): TinStatusRow[] => Object.keys(who.branches).map((branch) => tinRow(who.root, { branch, profile_id: `row-${who.root}-${branch}` }));
const shared = (who: Person): TinStatusRow[] =>
  verified(who).map((row) => ({ ...row, can_send: false, share: "view", shared: { role: "view", since: NOW - 30 * DAY } }));
const unverified = (who: Person): TinStatusRow =>
  tinRow(who.root, {
    state: "fix", server_status: "unverified", can_send: false, message: "Not verified. Verify it with its papers to send returns.", action_url: `${ACCOUNT}/${who.root}/verify`,
  });
const checked = (who: Person): TinStatusRow =>
  tinRow(who.root, { state: "pending", server_status: "pending", can_send: false, message: "Buwiz is verifying this TIN. It usually takes a day." });
const toFix = (who: Person): TinStatusRow =>
  tinRow(who.root, {
    state: "fix", server_status: "needs_fix", can_send: false, message: "The registered name does not match. Check it on your account.", action_url: `${ACCOUNT}/${who.root}/fix`,
  });
const refused = (who: Person): TinStatusRow =>
  tinRow(who.root, { state: "fix", server_status: "rejected", can_send: false, message: "Buwiz could not verify this TIN." });

// ---------------------------------------------------------------- letters

const TITLES: Record<string, string> = {
  "1601C": "Monthly Remittance Return of Income Taxes Withheld on Compensation",
  "0619E": "Monthly Remittance Form for Creditable Income Taxes Withheld (Expanded)",
  "2550Q": "Quarterly Value-Added Tax Return",
  "2551Q": "Quarterly Percentage Tax Return",
};

/** The period as a BIR file name has it. */
const filePeriod = (at: MailPeriod): string => (at.kind === "quarter" ? `12${at.year}Q${at.quarter}` : `${String(at.month).padStart(2, "0")}${at.year}`);

/** A letter the BIR sent; `got` is when it got the return. One that was read is on this device, a new one is not. */
function letter(id: string, who: Person, form: string, period: MailPeriod, got: number, more: Partial<MailLetter> & { branch?: string } = {}): MailLetter {
  const { branch = "00000", ...rest } = more;
  return {
    id, profile_id: `row-${who.root}-${branch}`, tin: `${dashed(who.root)}-${branch}`, file_name: `${who.root}${branch}-${form}v2018-${filePeriod(period)}.xml`,
    form, form_name: TITLES[form], period, amended: false, bir_received_at: got, received_at: got + 180, stored_at: got + 200, access: who.access,
    test: false, is_new: false, text_here: rest.is_new !== true, ...rest,
  };
}

const SOME = [
  letter("santos-0619e-nov", SANTOS, "0619E", NOV, ago(13, "14:20"), { is_new: true }),
  letter("santos-1601c-nov", SANTOS, "1601C", NOV, ago(13, "14:14"), { is_new: true }),
  letter("cebu-1601c-oct", SANTOS, "1601C", OCT, ago(43, "16:40"), { branch: "00003" }),
  letter("santos-0619e-oct", SANTOS, "0619E", OCT, ago(44, "10:11")),
  letter("santos-1601c-oct", SANTOS, "1601C", OCT, ago(44, "10:05")),
  letter("santos-2551q-q3", SANTOS, "2551Q", Q3, ago(60, "09:32")),
];
/** One of each kind: for an amended return, without the BIR's time, without a period, a test of the person's own, a test of Buwiz. */
const KINDS = [
  letter("own-test", SANTOS, "1601C", NOV, ago(1, "08:00"), { test: true, form: null, form_name: null, period: null, bir_received_at: null, file_name: null }),
  letter("buwiz-test", SANTOS, "1601C", NOV, ago(2, "08:00"), { test: true }),
  letter("amended", SANTOS, "1601C", NOV, ago(3, "14:14"), { amended: true, file_name: "00012345300000-1601Cv2018-112026V1.xml" }),
  letter("no-time", SANTOS, "0619E", NOV, ago(4, "11:20"), { bir_received_at: null }),
  letter("no-period", SANTOS, "2551Q", Q3, ago(5, "11:25"), { period: null, file_name: "00012345300000-2551Qv2018-000000.xml" }),
];
const DAYS = [
  letter("today", SANTOS, "0619E", NOV, ago(0, "09:05")),
  letter("yesterday", SANTOS, "1601C", NOV, ago(1, "15:30")),
  letter("this-year", SANTOS, "1601C", OCT, ago(13, "14:14")),
  letter("last-year", SANTOS, "1601C", month(2025, 11), ago(378, "10:00")),
];
const MANY = Array.from({ length: 120 }, (_, i) => letter(`many-${i + 1}`, SANTOS, "1601C", month(2026 - Math.floor(i / 12), 12 - (i % 12)), ago(i + 1, "09:00"), { is_new: true }));
const REYES_LETTERS = [
  letter("reyes-1601c-nov", REYES, "1601C", NOV, ago(14, "11:02"), { is_new: true }),
  letter("reyes-1601c-oct", REYES, "1601C", OCT, ago(43, "08:47")),
  letter("reyes-2550q-q3", REYES, "2550Q", Q3, ago(61, "15:18")),
];
const TEST_LETTERS = [letter("test-1601c-nov", TEST, "1601C", NOV, ago(0, "09:00"), { test: true, is_new: true })];
const ARRIVED = letter("reyes-0619e-nov", REYES, "0619E", NOV, ago(0, "09:45"), { is_new: true });

const wait = (who: Person, days: number, clock: string, branch = "00000"): MailWaiting => ({
  tin: `${dashed(who.root)}-${branch}`, form: "1601C", form_name: TITLES["1601C"], period: NOV, amended: false, sent_at: ago(days, clock), return_key: null,
});

/** The firm's letters, by the drawing's own rule: eight are new, and three TINs wait for one. */
function firmLetters(who: Person, i: number): MailLetter[] {
  const at = (days: number, x: number): number => ago(days, `${13 + ((i + x) % 5)}:${10 + ((i * 7 + x * 13) % 49)}`);
  const of = (what: string, form: string, period: MailPeriod, got: number, more: Partial<MailLetter> & { branch?: string } = {}): MailLetter =>
    letter(`firm-${i}-${what}`, who, form, period, got, more);
  return [
    ...(i % 9 === 4 ? [] : [of("1601c-nov", "1601C", NOV, at(20 - (i % 8), 0), { is_new: i % 4 === 1 })]),
    ...(i % 2 ? [of("0619e-nov", "0619E", NOV, at(19 - (i % 7), 1), { is_new: i % 8 === 1 })] : []),
    ...(i % 6 === 1 ? [of("branch", "1601C", NOV, at(18 - (i % 5), 2), { branch: "00001" })] : []),
    of("1601c-oct", "1601C", OCT, at(49 - (i % 6), 3)),
    of("q3", i % 3 ? "2551Q" : "2550Q", Q3, at(66 - (i % 7), 4)),
  ];
}

const FAILS: Record<Exclude<Opens, "ok">, string> = {
  offline: "This letter opens when you are online again.",
  limit: "This letter cannot be opened now. Try again in a few minutes.",
  gone: "This letter is no longer here.",
};

/** A letter's own words. The link in them is text; the test of the person's own is from a mail address that shows nowhere. */
function wordsOf(at: MailLetter): MailLetterText {
  const to = addressOf(at.tin.replace(/\D/g, "").slice(0, 9));
  const date = new Date(at.received_at * 1000).toISOString();
  if (at.test && at.form === null) return { from: "Mara <mara@example.com>", to, date, subject: "Hello", text: "Does this arrive?" };
  return {
    from: at.test ? "letters@buwiz.example.test" : "BIR <noreply@bir.example.test>",
    to,
    date,
    subject: "Tax Return Receipt Confirmation",
    text: [
      "This confirms receipt of your submission with the following details subject to validation by BIR:",
      "",
      `File name: ${at.file_name}`,
      "Date received by BIR: 10 December 2026",
      "Time received by BIR: 02:14 PM",
      "",
      "Payments can be made at https://www.bir.example.test/pay.",
    ].join("\n"),
  };
}

// ---------------------------------------------------------------- one account

interface World {
  /** The tax profiles on this device. */
  here: Person[];
  boxes: MailBox[];
  letters: MailLetter[];
  waiting: MailWaiting[];
  tins: TinStatusRow[];
}

const SANTOS_LETTERS = { some: SOME, none: [], kinds: KINDS, days: DAYS, many: MANY }[p.letters ?? "some"];
const CEBU_WAITS = wait(SANTOS, 1, "16:05", "00003");

function worldOf(): World {
  switch (p.boxes ?? "few") {
    case "one":
      return { here: [SANTOS], boxes: [boxOf(SANTOS)], letters: SANTOS_LETTERS, waiting: [CEBU_WAITS], tins: verified(SANTOS) };
    case "locks":
      return {
        here: [SANTOS, LIM, CRUZ, QUIZON], boxes: [boxOf(SANTOS)], letters: SANTOS_LETTERS, waiting: [CEBU_WAITS],
        tins: [...verified(SANTOS), unverified(LIM), checked(CRUZ), toFix(OCAMPO), refused(QUIZON)],
      };
    case "waits":
      return { here: [LIM, CRUZ], boxes: [], letters: [], waiting: [], tins: [unverified(LIM), checked(CRUZ)] };
    case "firm":
      return {
        here: FIRM.slice(0, 3), boxes: FIRM.map(boxOf), letters: FIRM.flatMap(firmLetters), tins: FIRM.flatMap(shared),
        waiting: FIRM.filter((_, i) => i % 9 === 4).map((who) => wait(who, 1, "15:00")),
      };
    case "firstDay":
      return { here: FIRM.slice(0, 1), boxes: [], letters: [], waiting: [], tins: FIRM.flatMap(shared) };
    case "none":
      return { here: [], boxes: [], letters: [], waiting: [], tins: [] };
    default:
      return {
        here: [SANTOS, REYES, LIM], boxes: [SANTOS, REYES, TEST].map(boxOf), letters: [...SANTOS_LETTERS, ...REYES_LETTERS, ...TEST_LETTERS], waiting: [CEBU_WAITS],
        tins: [...verified(SANTOS), ...shared(REYES), tinRow(TEST.root, { test_only: true }), unverified(LIM)],
      };
  }
}

let world = worldOf();
if (p.letters === "none") world = { ...world, letters: [] };
if (p.waiting === false) world = { ...world, waiting: [] };

// ---------------------------------------------------------------- the host

const now = { on: p.on !== false, ready: p.ready === undefined, stale: p.stale === true, opens: p.opens ?? ("ok" as Opens), heals: false, revision: 1 };
const read = new Set<string>();
const kept = new Set<string>();
/** What Mail asked the host for, in order. */
const calls = signal<string[]>([]);
const told = (line: string): void => calls.set([...untracked(calls), line]);

const isNew = (at: MailLetter): boolean => at.is_new && !read.has(at.id);
const textHere = (at: MailLetter): boolean => at.text_here || kept.has(at.id);
const lettersNow = (): MailLetter[] => (now.ready ? world.letters : p.ready === "partly" ? world.letters.filter((l) => l.tin.startsWith(dashed(REYES.root))) : []);

/** Mail's host functions, the TIN list and the sign-in they need, answered from here. */
function answerMail(): void {
  const answers: Partial<Record<keyof typeof bir, unknown>> = {
    mail_state: (): MailState =>
      now.on
        ? {
            on: true, ready: now.ready, new_count: lettersNow().filter(isNew).length, revision: now.revision, boxes: world.boxes,
            checked_at: now.ready ? NOW - 60 : null, stale: now.stale,
          }
        : MAIL_OFF,
    list_mail: () => lettersNow().map((l) => ({ ...l, is_new: isNew(l), text_here: textHere(l) })).sort((a, b) => (b.bir_received_at ?? b.received_at) - (a.bir_received_at ?? a.received_at)),
    mail_waiting: () => world.waiting,
    open_mail_letter: async (id: string): Promise<MailLetterText> => {
      told(`open_mail_letter(${id})`);
      const at = world.letters.find((l) => l.id === id);
      if (!at) throw new Error(FAILS.gone);
      if (now.opens !== "ok" && !textHere(at)) throw new Error(FAILS[now.opens]);
      kept.add(id);
      return wordsOf(at);
    },
    mark_mail_read: (ids: string[]): void => {
      told(`mark_mail_read(${ids.join()})`);
      for (const id of ids) read.add(id);
      now.revision += 1;
    },
    check_mail: async (): Promise<void> => {
      told("check_mail()");
      if (now.heals) Object.assign(now, { heals: false, ready: true, stale: false, revision: now.revision + 1 });
    },
    open_account_confirmation: (id: string): void => told(`open_account_confirmation(${id})`),
    account_tins: async () => ({ rows: world.tins, complete: true, stale: false, fetched_at: NOW, sync_changed: false, sync_error: null }),
    cloud_account_status: () => ({
      server_url: "http://localhost:3008", server_url_source: "build", account_url: "", signed_in: true, email: "owner@example.com", user_id: "owner-a", offline: false,
      practice: false, detail: "",
    }),
  };
  Object.assign(bir as unknown as Record<string, unknown>, answers);
}

/** The tax profiles on this device, and the confirmed returns. */
function fillDevice(): void {
  const there = new Set(bir.list_taxpayers().map((t) => t.tin_root));
  for (const who of [...world.here, ...(p.stranger ? [QUIZON] : [])]) {
    if (there.has(who.root)) continue;
    bir.create_taxpayer({
      tin_root: dashed(who.root), name: who.name, taxpayer_type: "Individual", head_office: { rdo_code: "039", registered_address: "Quezon City", zip_code: "1100" },
    });
    for (const [code, name] of Object.entries(who.branches)) if (code !== "00000") bir.create_branch(who.root, { branch_code: code, name });
  }
  if (p.returns) {
    const tin = `${SANTOS.root}00000`;
    bir.add_tax_year(tin, 2026, false);
    bir.set_yearly_forms(tin, 2026, ["1601C", "2551Q"]);
    const letterFor: Record<number, string> = { 2: "buwiz-test", 3: "santos-2551q-q3" };
    for (const nth of [2, 3]) bir.save_form_draft(tin, "2551Q", 2026, nth, "Draft", {});
    const confirmation = (nth: number): AccountConfirmationRow => ({
      id: letterFor[nth], tin, file_name: `${tin}-2551Qv2018-122026Q${nth}.xml`, form_type: "2551Qv2018", period: `122026Q${nth}`, bir_received_at: ago(60, "09:32"),
      received_at: ago(60, "09:35"), stored_at: ago(60, "09:35"), size_bytes: 1200, sent_through_share: false, match_state: "matched", receipt_id: nth, raw_fetched: true,
    });
    // Both are real saved returns; the lists show them as confirmed, as a sent one is.
    const ours = (r: ReturnRow): boolean => r.tin === tin && r.form_code === "2551Q" && r.period in letterFor;
    const real = bir.list_returns;
    const table = bir as unknown as Record<string, typeof bir.list_returns>;
    table.list_returns = (which) => {
      const confirmed = real("saved").filter(ours).map((r) => ({ ...r, status: "Confirmed", account_confirmation: confirmation(r.period) }));
      const others = real(which).filter((r) => !ours(r));
      return which === "saved" ? others : [...confirmed, ...others];
    };
  }
  if (p.pin && !bir.auth_state().setup_complete) {
    bir.setup_solo(SANTOS.root);
    bir.set_admin_pin("1234");
  }
}

/** What a test sends while the app runs. */
function change(to: Change): void {
  if (to.off) now.on = false;
  if (to.ready) now.ready = true;
  if (to.stale !== undefined) now.stale = to.stale;
  if (to.opens) now.opens = to.opens;
  if (to.heals) now.heals = true;
  if (to.arrive) world = { ...world, letters: [ARRIVED, ...world.letters] };
  if (to.gone) {
    const root = to.gone;
    const others = <T extends { tin: string }>(list: T[]): T[] => list.filter((x) => !x.tin.startsWith(dashed(root)));
    world = {
      ...world, boxes: others(world.boxes), letters: others(world.letters), waiting: others(world.waiting),
      tins: world.tins.map((row) => (row.tin_root === root ? { ...row, shared: null, share: "ended" } : row)),
    };
    void refreshTins(0);
  }
  now.revision += 1;
  store.forgetWhere(MAIL_KEYS);
  if (to.session) app.startSession({ kind: "taxpayer", root: to.session });
}

function Demo() {
  answerMail();
  fillDevice();
  host.on<Change | null>("mail", (to) => change(to ?? {}));
  // The first of the account's taxpayers is the open one, unless the route names another.
  const route = [world.here[0] && `tp=${world.here[0].root}`, p.start ?? "view=mail"].filter(Boolean).join(";");
  return (
    <View class="flex-1">
      <Shell start={route} polling={false} />
      <View class="absolute top-0 left-0" style={{ pointerEvents: "none", opacity: 0 }}>
        <Each of={calls()}>{(line) => <Text>{`call ${line()}`}</Text>}</Each>
        <Text testID="demo-open">{`open ${app.taxpayer()?.tin_root ?? "nobody"}-${app.branch()?.code ?? ""}`}</Text>
        <Text testID="demo-route">{`at ${app.view()} ${JSON.stringify(app.params())}`}</Text>
      </View>
    </View>
  );
}

mount(Demo);
