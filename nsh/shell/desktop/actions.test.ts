// Quitting for real (Quit, Cmd/Ctrl+Q, the tray's Quit, Install now): the frame's quit path runs every screen's beforeLeave hook first
// (an open form flushes its unsaved edits), and only then does the run end. A plain test: the end of the run is a stand-in.
import { expect, test } from "nsh/test";
import { app } from "../app";
import { quitApp, setSignOutHandler, shellChromeMemory, signOutFromMenu } from "./actions";

test("Quit waits for the screens' beforeLeave hooks, then ends the run", async () => {
  const order: string[] = [];
  const stop = app.beforeLeave(async () => {
    order.push("hook starts");
    await new Promise<void>((done) => setTimeout(done, 20));
    order.push("hook done");
  });
  await quitApp(() => order.push("run ends"));
  stop();
  expect(order).toEqual(["hook starts", "hook done", "run ends"]);
});

test("a hook that throws does not keep the app from quitting", async () => {
  const order: string[] = [];
  const stop = app.beforeLeave(() => {
    throw new Error("the form could not save");
  });
  await quitApp(() => order.push("run ends"));
  stop();
  expect(order).toEqual(["run ends"]);
});

test("with nothing to flush, Quit ends the run at once", async () => {
  const order: string[] = [];
  await quitApp(() => order.push("run ends"));
  expect(order).toEqual(["run ends"]);
});

test("a second menu Sign Out during the leave flush runs the flush and handler once", async () => {
  let hooks = 0;
  let handlers = 0;
  let release!: () => void;
  const gate = new Promise<void>((done) => {
    release = done;
  });
  const stop = app.beforeLeave(async () => {
    hooks++;
    await gate;
  });
  setSignOutHandler(() => {
    handlers++;
  });
  try {
    const first = signOutFromMenu();
    const second = signOutFromMenu();
    release();
    await Promise.all([first, second]);
    expect([hooks, handlers]).toEqual([1, 1]);
  } finally {
    release();
    setSignOutHandler(null);
    stop();
  }
});

test("the shell-chrome memory resets while first-run setup or a lock hides the frame", () => {
  expect(shellChromeMemory(false, false, true)).toEqual({ wasOpen: false, externallyClosed: false });
});

test("the shell-chrome memory catches only a close while the frame still shows", () => {
  expect(shellChromeMemory(true, true, false)).toEqual({ wasOpen: true, externallyClosed: false });
  expect(shellChromeMemory(false, true, true)).toEqual({ wasOpen: true, externallyClosed: true });
  expect(shellChromeMemory(false, true, false)).toEqual({ wasOpen: false, externallyClosed: false });
});
