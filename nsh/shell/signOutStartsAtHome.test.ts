// Sign-out is a boundary: the next sign-in starts at Home with empty history, and nothing queued inside the
// ending session can put its frame back afterwards. Plain tests on the app state (no mounted frame), the
// navigation.test.ts pattern: a scratch database, the demo taxpayer, the real notice poll for the server end.
import { expect, test } from "nsh/test";
import { bir } from "../bir";
import { createDemoTaxpayer, DEMO } from "../bir/testing";
import { app, startServerEndedNoticeWatch } from "./app";
import { store } from "./store";

const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

test("after sign-out the next sign-in starts at Home with empty history", () => {
  try {
    app.go("filings");
    expect(app.route().view).toBe("filings");
    app.lockCloud();
    expect(app.route().view).toBe("home");
    expect(app.canBack()).toBe(false);
    expect(app.panel()).toBe(null);
    expect(app.overlay()).toBe(null);
  } finally {
    app.setCloudLocked(false);
  }
});

test("a navigation still waiting for its leave hooks when sign-out comes goes nowhere", async () => {
  const juana = createDemoTaxpayer();
  store.bump();
  app.selectTaxpayer(juana.tin_root, { quiet: true });
  let release!: () => void;
  const pending = new Promise<void>((done) => {
    release = done;
  });
  const detach = app.beforeLeave(() => pending);
  try {
    app.openReturn({ tin: DEMO.tin, code: "1601C", year: 2025, period: 3 });
    app.lockCloud();
    release();
    await pause(50);
    expect(app.route().view).toBe("home");
    expect(app.canBack()).toBe(false);
  } finally {
    detach();
    app.setCloudLocked(false);
  }
});

test("after the server ends the session the next sign-in starts at Home with empty history", async () => {
  app.go("filings");
  expect(app.route().view).toBe("filings");
  const door = bir as unknown as { cloud_account_server_ended_notice: () => number };
  const realNotice = door.cloud_account_server_ended_notice;
  door.cloud_account_server_ended_notice = () => 7;
  const stop = startServerEndedNoticeWatch(5);
  try {
    // The real notice path: the poll reads the changed generation and closes the account itself.
    for (let i = 0; i < 200 && app.route().view !== "home"; i++) await pause(10);
    expect(app.route().view).toBe("home");
    expect(app.canBack()).toBe(false);
    expect(app.panel()).toBe(null);
    expect(app.overlay()).toBe(null);
  } finally {
    stop();
    door.cloud_account_server_ended_notice = realNotice;
    app.setCloudLocked(false);
  }
});

test("a replace issued after sign-out leaves the route at Home", () => {
  try {
    app.go("filings");
    expect(app.route().view).toBe("filings");
    app.lockCloud();
    expect(app.route().view).toBe("home");
    app.replace("forms");
    expect(app.route().view).toBe("home");
    expect(app.canBack()).toBe(false);
  } finally {
    app.setCloudLocked(false);
  }
});
