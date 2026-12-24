// A test fixture, not a screen: the form page for the demo taxpayer, the form named by the test
// (open(..., { host: { params: { formCode, year, period, mode } } })). Toasts are listed as texts (testID fx-toasts), and the
// ids of dismissed ones too, so a test reads what the page said.
import { cleanup, host, keymap, mount, signal, Text, View } from "nsh";
import { bir } from "../../bir";
import "../../theme/fonts";
import { createDemoTaxpayer, DEMO, installFakeTins, type FakeActivateKind, type FakeTinsKind } from "../../bir/testing";
import { app, store } from "../../shell";
import { boot, startServerEndedNoticeWatch } from "../../shell/app";
import { bumpRoomGeneration } from "./session";
import { scaleText } from "../../ui/textScale.fixture";
import { FormPage, type FormTarget } from "./FormPage";
import { boxFrames, pollBoxFrames, watchBoxFrames } from "./layoutProbe";

interface Params {
  formCode?: string;
  year?: number;
  period?: number;
  mode?: FormTarget["mode"];
  /** Typed into the page once it opened (key -> text), as the filer would. */
  edits?: Record<string, string>;
  /** Ordered host edits and radio picks for a page-level regression that needs a populated return. */
  setup?: ({ pick: string } | { edits: Record<string, string> } | { confirmRemoval: true })[];
  /** A row a step lands on once the page opened ("part:item"), as the sections list's jumpTo does. */
  stepRow?: string;
  /** The parity world first (nsh/verify/parity/seed.test.tsx): tax year 2026 with 1601C and 2551Q, and four saved
   * drafts in this order: 2551Q Q3, 1601C Sep, 1601C Oct, 2551Q Q1 (each opened and saved, as the old app saved them). */
  seed?: boolean;
  /** Settings > Compact form sections on (the app pref compactFormNav). */
  compact?: boolean;
  /** Parts to open once the page opened (the rest stay folded, as a fresh return leaves them); "all" opens every part. */
  openParts?: number[] | "all";
  /** A form key whose host-held value the fixture republishes as `probe <value>`. */
  probeKey?: string;
  /** A print-preview click to play once the page is ready and set up: the cell id and writer key, resolved and
   *  focused through the session exactly as a SheetCanvas press does it (screens/print tests cover the canvas side). */
  previewClick?: { cell: string; key: string };
  /** Once the probe reads this, flush the page now without moving the keys (a quit/navigation flush). */
  flushWhenProbe?: string;
  /** Wait this long after the probe first matches before flushing (typing can finish first). */
  flushDelayMs?: number;
  /** The TIN the page runs on (default the demo taxpayer's); tests pass a legacy 12-digit row through this. */
  tin?: string;
  /** Only the leave tests turn on the blur/probe-sample readouts; every other page stays exactly as it was. */
  observeLeave?: boolean;
  /** The account's TIN list faked for the queue gate (D2); the calls are published as `tinscalls ...` lines. */
  tins?: FakeTinsKind;
  /** What Queue asks about before it goes on (the host says at most a line per unset fact and one about a second sale). */
  queueWarns?: string[];
  /** The text that many times bigger, as a device's larger text setting (ui/textScale.fixture.ts). */
  textScale?: number;
  /** After this many account_tins reads the fake throws. */
  tinsErrorAfter?: number;
  /** After this many reads the fake's sign-in becomes owner B. */
  tinsOwnerFlipAfter?: number;
  /** The fake's account_tins answer is delayed this long (a slow read a test can act during). */
  tinsDelayMs?: number;
  /** Reopen the same return the moment the first account_tins(0) read starts (a guaranteed overlap, not a guessed one). */
  reopenOnTinsRead?: boolean;
  /** Open the filed original of the same form/period/tin the moment the first account_tins(0) read starts. */
  swapFiledOriginalOnTinsRead?: boolean;
  /** Open ANOTHER return (another period of the same form: 1601C does not open in the scratch world) the moment the first account_tins(0) read starts. */
  swapTargetOnTinsRead?: boolean;
  /** Pick this radio the moment the first account_tins(0) read starts (a choose-path edit during the read, guaranteed overlap). */
  pickOnTinsRead?: string;
  /** Type these edits the moment the first account_tins(0) read starts. */
  typeOnTinsRead?: Record<string, string>;
  /** The refusal activate_tin throws. */
  activate?: FakeActivateKind;
  /** Year facts set for the demo taxpayer before the page opens (e.g. the EOPT tier a queue needs answered). */
  facts?: Record<string, string>;
  /** Fake the server-ending generations inside this fixture and run the shell's notice watch; cmd+shift+f12 first raises ending, then ended. */
  serverEndingSave?: boolean;
  /** The fixture watcher's tick (long enough for the test to type across the armed notice). */
  serverNoticeMs?: number;
  /** Arm the ending generation on the first notice key but hold the watcher until the second, so a test can finish typing across the armed notice deterministically. */
  serverNoticeHold?: boolean;
  /** Make the form session's pre-close save never answer, as a wedged ready/idle save would. */
  serverEndingSaveHang?: boolean;
  /** The save suspends mid-flight (at its reopening idle wait) until the acknowledgement releases it: the cap-fire race. */
  serverEndingSaveHold?: boolean;
  /** The watch's save cap in ms (the production default is 2500; tests shorten it). */
  serverCapMs?: number;
}

async function seedParity(tin: string) {
  if (!bir.list_tax_years(tin).includes(2026)) {
    bir.add_tax_year(tin, 2026, false);
    bir.set_yearly_forms(tin, 2026, ["1601C", "2551Q"]);
  }
  for (const [code, period] of [["2551Q", 3], ["1601C", 9], ["1601C", 10], ["2551Q", 1]] as const) {
    const opened = await bir.screen_form_open(tin, code, 2026, period);
    bir.screen_form_save(code, opened.draft);
  }
}

const toasts = signal<string[]>([]);
const sessionFields = signal("");
const probeValue = signal("");
const probeSamples = signal(0);
const blurKeys = signal<string[]>([]);
const readKeys = signal<string[]>([]);
const saveCalls = signal(0);
const saveResults = signal<string[]>([]);
const readCalls = signal(0);
const serverEndingReadout = signal(0);
const serverEndedReadout = signal(0);
const serverSaveAck = signal(0);
const serverRoomProbe = signal("");
let fixtureSaveGate: (() => void) | undefined;
let fixtureServerEnding = 0;
let fixtureServerEnded = 0;
let count = 0;

const tinsCalls = signal<string[]>([]);

function Fixture() {
  watchBoxFrames(true);
  createDemoTaxpayer();
  const p = (host.params || {}) as Params;
  if (p.textScale) scaleText(p.textScale);
  if (p.tins) installFakeTins(bir as unknown as Record<string, unknown>, p.tins, p.activate, (line) => tinsCalls.set([...tinsCalls(), line]), { errorAfter: p.tinsErrorAfter, ownerFlipAfter: p.tinsOwnerFlipAfter, delayMs: p.tinsDelayMs });
  const tin = typeof p.tin === "string" ? p.tin : DEMO.tin;
  if (p.queueWarns) {
    const warns = p.queueWarns;
    (bir as unknown as Record<string, unknown>).screen_form_queue_check = () => ({ blocks: [], warns });
  }
  if (p.facts) {
    const year = p.year ?? 2025;
    if (!bir.list_tax_years(tin).includes(year)) bir.add_tax_year(tin, year, false);
    bir.set_year_facts(tin, year, p.facts as never);
  }
  let probeTimer: ReturnType<typeof setInterval> | undefined;
  cleanup(() => {
    if (probeTimer !== undefined) clearInterval(probeTimer);
  });
  if (p.serverEndingSave) {
    const fake = bir as unknown as Record<string, unknown>;
    fake.cloud_account_server_ending_notice = () => fixtureServerEnding;
    fake.cloud_account_server_ended_notice = () => fixtureServerEnded;
    fake.cloud_account_gate = () => ({ unlocked: fixtureServerEnded === 0, offline: false, server_url: "", email: null, detail: "" });
    fake.cloud_account_server_ending_save_done = (_watcher: string, generation: number) => {
      // A skipped pre-close save cannot hide behind the page's memory: read the room through the host on this same
      // engine once the save turn is over. The probe must finish before the fixture publishes the acknowledgement,
      // because that acknowledgement releases the server-ended close in the real host. The read is asynchronous so
      // the host's sync acknowledgement call is never re-entered.
      setTimeout(() => {
        void bir.screen_form_open(tin, p.formCode ?? "2551Q", p.year ?? 2025, p.period ?? 1)
          .then((host) => serverRoomProbe.set(p.probeKey ? (host.values[p.probeKey] ?? "") : ""))
          .catch((error) => serverRoomProbe.set(`error ${error instanceof Error ? error.message : String(error)}`))
          .finally(() => {
            serverSaveAck.set(generation);
            // What the host's close does once the acknowledgement releases it: a new room generation. A save still
            // in flight from before it must write nothing when it resolves — release the fixture's gate now and see.
            if (p.serverEndingSaveHold) {
              const release = fixtureSaveGate;
              fixtureSaveGate = undefined;
              release?.();
            }
          });
      }, 0);
      return null;
    };
    void boot(undefined, { firstRun: false });
    // The watch starts when the fixture arms the end, not when the page mounts: otherwise the test races the
    // arbitrary phase of a poll that has been ticking through navigation, focus and clearing.
    let stopNoticeWatch: (() => void) | undefined;
    cleanup(() => stopNoticeWatch?.());
    keymap.bind("cmd+shift+f12", () => {
      // With the hold the watch starts FIRST: it seeds the notice as it is (a remount must not save as if an
      // ending happened), so the end can only be a change the poll meets afterwards. The second key arms that end,
      // the third posts the ended generation.
      if (p.serverNoticeHold && stopNoticeWatch === undefined) {
        stopNoticeWatch = startServerEndedNoticeWatch(p.serverNoticeMs ?? 1000, p.serverCapMs);
      } else if (fixtureServerEnding === 0) {
        // Without the hold one key does both: the watch starts first so its seed is the un-armed notice,
        // then the end is armed — a change the first poll meets, never a state it was born into.
        if (!p.serverNoticeHold) stopNoticeWatch = startServerEndedNoticeWatch(p.serverNoticeMs ?? 1000, p.serverCapMs);
        fixtureServerEnding = 1;
      } else fixtureServerEnded = 1;
      serverEndingReadout.set(fixtureServerEnding);
      serverEndedReadout.set(fixtureServerEnded);
    }, { when: "always" });
  }
  if (p.compact) app.setPref("compactFormNav", true);
  const seeded = signal(!p.seed);
  if (p.seed) void seedParity(tin).then(() => seeded.set(true));
  return (
    <View class="flex-1 bg-background">
      <If when={seeded()}>
        <FormPage
          tin={tin}
          formCode={p.formCode ?? "2551Q"}
          year={p.year ?? 2025}
          period={p.period ?? 1}
          mode={p.mode ?? "return"}
          toast={(message) => {
            toasts.set([...toasts(), message]);
            return `fx-${++count}`;
          }}
          dismissToast={(id) => toasts.set([...toasts(), `dismissed ${id}`])}
          onSession={(s) => {
            if (p.observeLeave) {
              const realBlur = s.blur.bind(s);
              s.blur = (key) => {
                blurKeys.set([...blurKeys(), key]);
                realBlur(key);
              };
              const realSavePending = s.savePendingNow.bind(s);
              s.savePendingNow = async () => {
                saveCalls.set(saveCalls() + 1);
                const ok = await realSavePending();
                saveResults.set([...saveResults(), ok ? "ok" : "failed"]);
                return ok;
              };
              const realReadFocused = s.readFocusedNow.bind(s);
              s.readFocusedNow = () => {
                readCalls.set(readCalls() + 1);
                realReadFocused();
              };
              const realRegisterRead = s.registerRead.bind(s);
              s.registerRead = (key, read) => {
                realRegisterRead(
                  key,
                  read
                    ? () => {
                        readKeys.set([...readKeys(), key]);
                        read();
                      }
                    : read,
                );
              };
            }
            if (p.serverEndingSaveHang) {
              s.savePendingNow = () => {
                saveCalls.set(saveCalls() + 1);
                return new Promise<boolean>(() => {});
              };
            }
            if (p.serverEndingSaveHold) {
              // The real savePendingNow, genuinely suspended at its reopening idle wait when the notice arrives:
              // the cap fires first, the acknowledgement (the close it releases) bumps the room generation, and the
              // late-resolving save must then write nothing. reopening is private; the fixture reaches it as the
              // unmount race in production does — there is no public seam to force a slow save, nor should there be.
              const heldSave = s.savePendingNow.bind(s);
              s.savePendingNow = async () => {
                (s as unknown as { reopening: boolean }).reopening = true;
                return heldSave();
              };
              s.idle = () => new Promise<void>((resolve) => {
                // The reopen the save waits on finishes only after the close: the release clears reopening first,
                // so without the room generation the late save would write for real from here.
                fixtureSaveGate = () => {
                  (s as unknown as { reopening: boolean }).reopening = false;
                  resolve();
                };
              });
            }
            if (p.reopenOnTinsRead || p.swapFiledOriginalOnTinsRead || p.swapTargetOnTinsRead || p.pickOnTinsRead || p.typeOnTinsRead) {
              let done = false;
              const timer = setInterval(() => {
                if (done) { clearInterval(timer); return; }
                if (tinsCalls().some((line) => line.startsWith("account_tins(0)"))) {
                  done = true;
                  clearInterval(timer);
                  if (p.pickOnTinsRead) { try { s.pickRadio(p.pickOnTinsRead); tinsCalls.set([...tinsCalls(), `pick-fired value=${s.valueOf(p.pickOnTinsRead) ?? "none"}`]); } catch (e) { tinsCalls.set([...tinsCalls(), `pick-error ${e}`]); } }
                  for (const [k, v] of Object.entries(p.typeOnTinsRead || {})) { s.edit(k, v); tinsCalls.set([...tinsCalls(), `edit-fired value=${s.valueOf(k) ?? "none"}`]); }
                  if (p.swapFiledOriginalOnTinsRead) {
                    void s.open({ tin, formCode: p.formCode ?? "2551Q", year: p.year ?? 2025, period: p.period ?? 1, mode: "filed_original", snapshotId: 1 } as never);
                  } else if (p.swapTargetOnTinsRead) {
                    void s.open({ tin, formCode: p.formCode ?? "2551Q", year: p.year ?? 2025, period: 2 } as never).then((err) => tinsCalls.set([...tinsCalls(), err ? `swap-target-error ${err}` : "swap-target-opened"]));
                  } else if (p.reopenOnTinsRead) {
                    void s.open({ tin, formCode: p.formCode ?? "2551Q", year: p.year ?? 2025, period: p.period ?? 1 } as never, true);
                  }
                }
              }, 100);
            }
            void s.ready().then(async () => {
              sessionFields.set(String(s.fieldCount()));
              const openAll = p.openParts === "all" ? s.schema!.parts.map((_x, i) => i) : p.openParts || [];
              for (const pi of openAll) if (!s.part(pi)().open) s.togglePart(pi);
              for (const step of p.setup || []) {
                if ("pick" in step) s.pickRadio(step.pick);
                else if ("confirmRemoval" in step) s.confirmRemoval();
                else for (const [k, v] of Object.entries(step.edits)) s.edit(k, v);
                await s.idle();
              }
              for (const [k, v] of Object.entries(p.edits || {})) s.edit(k, v);
              if (p.stepRow) s.jumpTo(Number(p.stepRow.split(":")[0]), p.stepRow);
              if (p.previewClick) {
                const target = s.resolvePreviewCell(p.previewClick.cell, p.previewClick.key);
                if (target) s.focusPreviewTarget(target);
              }
              let flushed = false;
              probeTimer = setInterval(() => {
              if (p.probeKey) {
                if (p.observeLeave) probeSamples.set(probeSamples() + 1);
                const value = s.valueOf(p.probeKey!) || "";
                probeValue.set(value);
                if (!flushed && value === p.flushWhenProbe) {
                  flushed = true;
                  setTimeout(() => void s.flushNow(), p.flushDelayMs ?? 0);
                }
              }
              pollBoxFrames();
            }, 100);
            })
          }}
        />
      </If>
      <View testID="fx-toasts" class="absolute top-0 left-0" style={{ pointerEvents: "none", opacity: 0 }}>
        <Text>{`saved returns ${store.savedReturns().length}`}</Text>
        <Text testID="fx-session-fields">{`session fields ${sessionFields()}`}</Text>
        <Text>{`probe ${probeValue()}`}</Text>
        <If when={p.observeLeave === true}>
          <Text>{`probe-samples ${probeSamples()}`}</Text>
          <Text>{`blurs ${blurKeys().join(",")}`}</Text>
          <Text>{`reads ${readKeys().join(",")}`}</Text>
          <Text>{`savecalls ${saveCalls()}`}</Text>
          <Text>{`saveresults ${saveResults().join(",")}`}</Text>
          <Text>{`readcalls ${readCalls()}`}</Text>
          <Text>{`serverending ${serverEndingReadout()}`}</Text>
          <Text>{`serverended ${serverEndedReadout()}`}</Text>
          <Text>{`saveack ${serverSaveAck()}`}</Text>
          <Text>{`roomprobe ${serverRoomProbe()}`}</Text>
          <Text>{`cloudlocked ${app.cloudLocked()}`}</Text>
        </If>
        <Text testID="fx-box-xs">{`boxx ${JSON.stringify(boxFrames())}`}</Text>
        <Each of={toasts()}>{(t) => <Text>{t()}</Text>}</Each>
        <Each of={tinsCalls()}>{(t) => <Text>{`tins ${t()}`}</Text>}</Each>
      </View>
    </View>
  );
}

mount(Fixture);
