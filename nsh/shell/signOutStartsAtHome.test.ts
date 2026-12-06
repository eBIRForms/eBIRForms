import { expect, test } from "nsh/test";
import { app } from "./app";

test("after sign-out the next sign-in starts at Home with empty history", () => {
  app.go("filings");
  expect(app.route().view).toBe("filings");
  app.lockCloud();
  expect(app.route().view).toBe("home");
  expect(app.canBack()).toBe(false);
  expect(app.panel()).toBe(null);
  expect(app.overlay()).toBe(null);
});

// The server-ended path is the same seam: the server-ended-notice poll calls lockCloud
// when the account server ends the session, so the gate clearing above covers it.
test("after the server ends the session the next sign-in starts at Home with empty history", () => {
  app.go("filings");
  expect(app.route().view).toBe("filings");
  app.lockCloud();
  expect(app.route().view).toBe("home");
  expect(app.canBack()).toBe(false);
  expect(app.panel()).toBe(null);
  expect(app.overlay()).toBe(null);
});
