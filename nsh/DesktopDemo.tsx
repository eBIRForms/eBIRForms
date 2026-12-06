// A test fixture, not a screen: the frame with the desktop host (application menu, tray, hide-to-tray, hotkey, updater) over the demo
// taxpayer, for shell/desktop/desktop.test.tsx and shots/desktop.test.tsx. What a test asks for goes in open(entry, { host: { params } }):
//   demo     default true: the demo taxpayer (Juana Santos) with the current tax year; false: an empty database (no taxpayer)
//   locked   true: the account gate is in front (the filing menus go)
//   start    the dev route ("form=1601C/2025/3")
//   poll     true: run the frame's polls (the update status is read every second)
//   updater  "found", "current", "external" or "unconfigured": fake updater answers; absent: the real updater.
//   hotkey   a combo stored as the global hotkey before the host starts ("control+alt+shift+9")
//   system   "fake": GlobalShortcut is a fake that takes every chord (the "r-chords" readout lists what is registered; a test presses one
//            with host.send("run", { id: "chord:ctrl+alt+shift+9" }) and changes the stored combo with { id: "hotkey:control+alt+B" });
//            absent: the real GlobalShortcut (in a window of a real platform the system answers)
//   solo     true: "Just me" is chosen for the demo taxpayer, so the admin sees Settings > Computer (start "section=computer")
//   refuse   a chord the fake GlobalShortcut does not take, as the system does for one another app holds ("ctrl+alt+b")
//   signOut  true: the Buwiz account's sign-out answers signed out at once (no network) and the gate then stays closed; the readout
//            "r-settings-search" shows Settings' search text
//   quit     "fake": the end of the run is a stand-in that counts (readout "quits=N"; the door is not shut down), so a test sees a quit
//   sending  a number: that many returns are still sending (DesktopHost's `sending` stand-in), for the warning before a quit
//   ownerRoom true: fake an unlocked account room with an owner PIN; clientHandoff true offers Client sign-in;
//            second true adds Sample Trading Corp, adminPin sets the solo owner's PIN
// The close button's remembered choice and the keys come from NSH Storage ("desktop.close"): open(entry, { storage: { ... } }) seeds them.
// What a hidden window cannot show (the Dock icon, the tray's menu, the quits) is also written to NSH Storage as "fixture.desktop" on each
// change (host.post would need a capability the app does not declare): a test reads app.storage().
// Over the frame, a strip of 8-point buttons (off the window's rounded corner, where a click misses the window) runs the installed menu's items (id "run:File > New Return…") and the tray's ("tray:Show
// eBIRForms"), because a test cannot click the system's menu bar; the readouts say what the menu did. While the window is hidden nothing
// on it can be pressed or read: a test sends host.send("run", { id }) and reads app.window("main").state(); { id: "reopen" } shows the
// window as NSH's reopen does (the app opened again from the Finder: no action of the app's runs). It sits at the nsh root because a
// real-window run serves assets from the entry's folder down.
import { effect, host, mount, signal, Storage, Text, untracked, View } from "nsh";
import { Button } from "nsh/base";
import { currentWindow } from "nsh/desktop";
import "./theme/fonts";
import { bir } from "./bir";
import { createDemoTaxpayer, warmForms } from "./bir/testing";
import { nav } from "./screens/settings/nav";
import { app, quitSteps } from "./shell/app";
import { store } from "./shell/store";
import { closePrefs, DesktopHost, dockIconShown, flatten, hotkeyStatus, installedMenu, installedTray, printMenu, type UpdaterApi } from "./shell/desktop";
import { Shell } from "./shell/Shell";

// A start route that opens a form builds every form's schema in the frame's first render (the host does it lazily, once per process): more than the
// 2 s a headless run gives one JS call on a slow machine, where a bundle's load has 10 s.
if (/form=/.test(String((host.params as { start?: string } | null)?.start ?? ""))) warmForms();

interface Params {
  demo?: boolean;
  locked?: boolean;
  start?: string;
  poll?: boolean;
  updater?: "found" | "current" | "external" | "unconfigured";
  hotkey?: string;
  system?: "fake";
  solo?: boolean;
  refuse?: string;
  signOut?: boolean;
  quit?: "fake";
  sending?: number;
  ownerRoom?: boolean;
  ownerPinSet?: boolean;
  ownerPin?: string;
  clientHandoff?: boolean;
  second?: boolean;
  adminPin?: string;
}

/** How many times the run would have ended (param quit: "fake"). */
const quits = signal(0);

/** How many times the application menu was installed afresh (readout "installs=N"): a menu revision the poll picks up re-installs it. */
const menuInstalls = signal(0);

/** What the fake updater was asked, in order. */
const asked = signal<string[]>([]);
/** The chords the fake GlobalShortcut holds, with what pressing them runs. */
const chords = signal<Record<string, () => void>>({});

/** The chords the fake GlobalShortcut refuses (another app holds them). */
const refusing = new Set<string>();

/** A GlobalShortcut that takes every chord but the ones another app holds. */
const fakeShortcuts = {
  register: async (shortcut: string, onPress: () => void) => {
    if (refusing.has(shortcut)) return false;
    chords.update((held) => ({ ...held, [shortcut]: onPress }));
    return true;
  },
  unregister: (shortcut: string) =>
    chords.update((held) => {
      const { [shortcut]: _gone, ...rest } = held;
      return rest;
    }),
};

function fakeUpdater(mode: NonNullable<Params["updater"]>): UpdaterApi {
  const note = (what: string) => asked.update((list) => [...list, what]);
  return {
    configured: () => mode !== "unconfigured",
    check: async () => {
      note("check");
      return mode === "found" || mode === "external" ? { version: "0.3.0", external: mode === "external" } : null;
    },
    download: async () => note("download"),
    install: async () => note("install"),
  };
}

/** What the system's menu bar and tray would offer now: the installed menu's items and the tray's, by id. */
function runnable() {
  return [
    ...flatten(installedMenu()).flatMap((l) => (l.select ? [{ id: "run:" + l.path, select: l.select }] : [])),
    ...flatten(installedTray()).flatMap((l) => (l.select ? [{ id: "tray:" + l.path, select: l.select }] : [])),
  ];
}

function Runner() {
  const items = runnable;
  return (
    <View testID="runner" class="absolute bottom-3 left-16 flex-row flex-wrap" style={{ width: 400 }}>
      <Each of={items()} key={(i) => i.id}>
        {(i) => <Button testID={i().id} class="size-2 bg-primary" onPress={() => i().select()} />}
      </Each>
    </View>
  );
}

function Demo() {
  const p = host.params as Params;
  if (p.demo !== false) {
    const taxpayer = createDemoTaxpayer();
    const head = taxpayer.branches[0];
    if (bir.list_tax_years(head.tin).length === 0) {
      const year = new Date().getFullYear();
      bir.add_tax_year(head.tin, year, false);
      bir.set_yearly_forms(head.tin, year, ["1601C", "2551Q"]);
    }
  }
  if (p.second && !bir.list_taxpayers().some((t) => t.tin_root === "000111225")) {
    bir.create_taxpayer({ tin_root: "000-111-225", name: "Sample Trading Corp", taxpayer_type: "Corporation", head_office: { rdo_code: "039", registered_address: "Quezon City", zip_code: "1100" } });
  }
  if (p.solo && bir.auth_state().mode === null) bir.setup_solo(createDemoTaxpayer().tin_root);
  if (p.solo && p.adminPin) bir.set_admin_pin(p.adminPin);
  if (p.refuse) refusing.add(p.refuse);
  if (p.hotkey) bir.set_global_hotkey(p.hotkey);
  if (p.locked) {
    // The account lock follows the host gate now: the fixture locks the host, rather than forcing the shell's mirror.
    const h = bir as unknown as Record<string, unknown>;
    h.cloud_account_gate = () => ({ unlocked: false, offline: false, server_url: "http://localhost:3008", email: null, detail: "" });
    h.migration_state = () => ({ kind: "none", copy_saved: false, detail: "" });
    app.setCloudLocked(true);
  }
  if (p.clientHandoff === true) {
    (bir as unknown as Record<string, unknown>).client_handoff_state = () => ({ enabled: true });
  }
  if (p.ownerRoom === true) {
    const h = bir as unknown as Record<string, unknown>;
    const expected = p.ownerPin ?? "1234";
    const owner = {
      room_open: true,
      store_lost: false,
      has_pin: p.ownerPinSet === true,
      has_credential: p.ownerPinSet === true,
      set_at: null,
      unlocked: true,
      failures: 0,
      wait_secs: 0,
    };
    h.owner_lock_state = () => ({ ...owner });
    h.verify_owner_pin = async (pin: string) => {
      if (pin !== expected) return false;
      owner.unlocked = true;
      return true;
    };
    h.lock_now = () => {
      if (!owner.has_pin) return false;
      owner.unlocked = false;
      return true;
    };
    h.owner_biometric_state = async () => ({ kind: "none", enabled: false });
  }
  if (p.quit === "fake") {
    quitSteps.ends = () => true;
    quitSteps.shutdown = () => {};
    quitSteps.end = () => quits.update((n) => n + 1);
  }
  if (p.signOut) {
    const h = bir as unknown as Record<string, unknown>;
    let signedOut = false;
    h.cloud_account_sign_out = async () => {
      signedOut = true;
      return { server_url: "http://localhost:3008", server_url_source: "build", account_url: "", signed_in: false, email: null, user_id: null, offline: false, detail: "" };
    };
    const realGate = bir.cloud_account_gate;
    h.cloud_account_gate = () => (signedOut ? { unlocked: false, offline: false, server_url: "http://localhost:3008", email: null, detail: "" } : realGate());
  }
  const win = currentWindow();
  effect(() => {
    const state = { dock: dockIconShown(), tray: printMenu(installedTray()), quits: quits() };
    untracked(() => void Storage.setItem("fixture.desktop", JSON.stringify(state)).catch(() => {}));
  });
  // Counts every install of the application menu: the menu is rebuilt into a fresh array each time, so one run of the menu effect is one count.
  effect(() => {
    void installedMenu();
    untracked(() => menuInstalls.update((n) => n + 1));
  });
  // A hidden window shows nothing a test can press: the test sends "run" to choose an item while the window is hidden, as the tray
  // (the system's) is chosen from outside the window. (await app.host.send("run", { id: "tray:Show eBIRForms" }))
  host.on("run", (payload) => {
    const id = String((payload as { id?: unknown } | null)?.id ?? "");
    if (id.startsWith("chord:")) chords()[id.slice(6)]?.();
    else if (id.startsWith("hotkey:")) store.write("set_global_hotkey", id.slice(7));
    // NSH's own reopen (the Finder, Spotlight, Launchpad): the window shows natively, none of the app's actions runs.
    else if (id === "reopen") win.show();
    // A menu revision with no state change of the shell's own (what a sign-in or a session notice does host-side): the poll must pick it up.
    else if (id === "chrome") bir.shell_set_chrome(true);
    else
      runnable()
        .find((item) => item.id === id)
        ?.select();
  });
  return (
    <View class="flex-1">
      <Shell start={p.start} polling={p.poll === true} />
      <DesktopHost
        updater={p.updater ? fakeUpdater(p.updater) : undefined}
        shortcuts={p.system === "fake" ? fakeShortcuts : undefined}
        sending={p.sending !== undefined ? () => p.sending ?? 0 : undefined}
      />
      <View class="absolute top-12 right-0 items-end">
        <Text testID="r-view">{"view=" + app.view()}</Text>
        <Text testID="r-overlay">{"overlay=" + (app.overlay() ?? "none")}</Text>
        <Text testID="r-panel">{"panel=" + (app.panel() ?? "none")}</Text>
        <Text testID="r-sidebar">{"sidebar=" + (app.sidebarOpen() ? "open" : "closed")}</Text>
        <Text testID="r-theme">{"theme=" + app.themePref()}</Text>
        <Text testID="r-visible">{"visible=" + String(win.state()?.visible)}</Text>
        <Text testID="r-hotkey">{"hotkey=" + hotkeyStatus()}</Text>
        <Text testID="r-chords">{"chords=" + Object.keys(chords()).join(",")}</Text>
        <Text testID="r-update">{"update=" + (app.updateStatus()?.phase ?? "none")}</Text>
        <Text testID="r-asked">{"asked=" + asked().join(",")}</Text>
        <Text testID="r-menu">{"menu=" + flatten(installedMenu()).length}</Text>
        <Text testID="r-installs">{"installs=" + menuInstalls()}</Text>
        <Text testID="r-settings-search">{"settings search=" + nav.query()}</Text>
        <Text testID="r-gate">{"gate=" + (app.cloudLocked() ? "closed" : "open")}</Text>
        <Text testID="r-quits">{"quits=" + quits()}</Text>
        <Text testID="r-dock">{"dock=" + (dockIconShown() ? "shown" : "gone")}</Text>
        <Text testID="r-close">{"close=" + closePrefs().close}</Text>
      </View>
      <Runner />
    </View>
  );
}

mount(Demo);
