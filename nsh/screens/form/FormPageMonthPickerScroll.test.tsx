// The month picker's calendar trigger in a scrolled form leaves no floating label behind.
import { expect, open, test } from "nsh/test";

test("desktop: scrolling the form leaves no Year Ended tooltip floating", async () => {
  const app = await open("./FormPageAny.tsx", {
    width: 1366,
    height: 768,
    platform: "windows",
    host: { params: { formCode: "2551Q", year: 2025, period: 1 } },
  });
  await app.waitFor("id:frm2551Qv2018:rtnMonth#period-calendar");
  await app.hover("id:frm2551Qv2018:rtnMonth#period-calendar");
  await app.wait(700);
  for (let i = 0; i < 8; i++) await app.scroll("id:form-scroll", 1500).catch(() => {});
  await app.wait(500);
  expect(app.texts()).not.toContain("Pick the month for Year Ended (MM/YYYY)");
}, 30_000);
