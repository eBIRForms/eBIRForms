import { expect, test } from "nsh/test";
import { copyDateTime, copySentence } from "./copy";

test("copy words: off, on, waiting with a current copy, and waiting from off use My TINs' own sentences", () => {
  expect(copySentence({ state: "off" })).toBe(
    "No copy goes anywhere. Turn it on and every confirmation the BIR mails for this TIN is copied to an address of yours, with the BIR's mail attached as it arrived.",
  );
  expect(copySentence({ state: "on", hint: "r***@example.com" })).toBe(
    "Copies go to r***@example.com. The attached mail is the BIR's own, as it arrived.",
  );
  const effectiveAt = 1796947200;
  const when = copyDateTime(effectiveAt);
  expect(copySentence({ state: "waiting", hint: "n***@example.com", effective_at: effectiveAt, current_hint: "r***@example.com" })).toBe(
    `Copies go to n***@example.com from ${when}. Until then they go to r***@example.com.`,
  );
  expect(copySentence({ state: "waiting", hint: "n***@example.com", effective_at: effectiveAt, current_hint: null })).toBe(
    `Copies go to n***@example.com from ${when}. A new change before then starts the 24 hours again.`,
  );
  expect(copySentence(null)).toBeNull();
});

test("the copy's waiting time is the local date and time in My TINs' format", () => {
  // Checked against the platform's own formatter, so it holds in any zone the
  // harness runs in: same instant, same pieces, My TINs' `·` between them.
  const at = (unix: number) => {
    const parts = new Intl.DateTimeFormat("en-US", {
      month: "short",
      day: "numeric",
      year: "numeric",
      hour: "numeric",
      minute: "2-digit",
      hour12: true,
    }).formatToParts(new Date(unix * 1000));
    const piece = (type: string) => parts.find((p) => p.type === type)?.value ?? "";
    return `${piece("month")} ${piece("day")}, ${piece("year")} · ${piece("hour")}:${piece("minute")} ${piece("dayPeriod")}`;
  };
  // Midnight, noon, a single-digit hour and a double-digit one.
  for (const unix of [1796947200, 1796990400, 1796975100, 1797010500]) {
    expect(copyDateTime(unix)).toBe(at(unix));
  }
  // The pieces Intl does not prove: the month is the short English one and
  // the minutes are zero-padded.
  expect(copyDateTime(1797010500)).toMatch(/^[A-Z][a-z]{2} \d{1,2}, \d{4} · \d{1,2}:\d{2} [AP]M$/);
});

test("a copy state the app does not know words nothing", () => {
  expect(
    copySentence({ state: "paused" as never, hint: "x" } as never),
  ).toBeNull();
});
