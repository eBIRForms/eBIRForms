import { expect, test } from "nsh/test";
import { app } from "./app";
import { closePressed, hideToTray, quitApp } from "./desktop/actions";

test("close, hide and quit each call lockOwnerNow, not only the decision table", async () => {
  const locks: string[] = [];
  const oldLock = app.lockOwnerNow;
  const oldQuit = app.quit;
  try {
    (app as unknown as { lockOwnerNow: () => boolean }).lockOwnerNow = () => {
      locks.push("lock");
      return true;
    };
    (app as unknown as { quit: () => Promise<void> }).quit = async () => {};
    closePressed("linux");
    hideToTray();
    await quitApp();
    expect(locks).toEqual(["lock", "lock", "lock"]);
  } finally {
    (app as unknown as { lockOwnerNow: () => boolean }).lockOwnerNow = oldLock;
    (app as unknown as { quit: () => Promise<void> }).quit = oldQuit;
  }
});
