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
  const at = new Date(1796947200 * 1000);
  const hour24 = at.getHours();
  const hour = hour24 % 12 || 12;
  const minute = String(at.getMinutes()).padStart(2, "0");
  const half = hour24 < 12 ? "AM" : "PM";
  const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  expect(copyDateTime(1796947200)).toBe(
    `${months[at.getMonth()]} ${at.getDate()}, ${at.getFullYear()} · ${hour}:${minute} ${half}`,
  );
});
