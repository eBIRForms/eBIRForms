import { describe, expect, test } from "nsh/test";
import { baseName, chromeScript, fitZoom, formIdentity, pageSummary, previewTitle, windowId } from "./titles";

describe("window title", () => {
  test("the title is the form number and period, never a taxpayer name or TIN", () => {
    expect(previewTitle("BIR Form 2551Q — Juana Santos", "Q1 2026")).toBe("BIR Form 2551Q · Q1 2026");
    expect(previewTitle("BIR Form 2551Q — Juana Santos 00012345300000", "Q1 2026")).toBe("BIR Form 2551Q · Q1 2026");
  });
  test("a title with no period is the form number only, still without a name", () => {
    expect(previewTitle("BIR Form 2551Q", "Q1 2026")).toBe("BIR Form 2551Q · Q1 2026");
    expect(previewTitle("BIR Form 2551Q — Juana Santos", null)).toBe("BIR Form 2551Q");
    expect(previewTitle("BIR Form 2551Q — Juana Santos", "")).toBe("BIR Form 2551Q");
  });
  test("every dash kind starts the stripped name suffix", () => {
    for (const dash of ["-", "‐", "‑", "‒", "–", "—", "―", "−", "﹘", "﹣", "－"]) {
      expect(previewTitle(`BIR Form 2551Q ${dash} Juana Santos`, null)).toBe("BIR Form 2551Q");
    }
  });
  test("a window id is the privacy-safe preview key only, never return identity", () => {
    expect(windowId("draft-17")).toBe("print:draft-17");
    expect(windowId("draft-17", null)).toBe("print:draft-17");
    const id = windowId("draft-17", "2551Q|00012345300000|2026|3|return");
    expect(id).toBe("print:draft-17");
    expect(id.includes("00012345300000")).toBe(false);
    expect(windowId("2551Q-preview-1 2")).toBe("print:2551Q-preview-1-2");
  });
});

describe("page summary", () => {
  test("the paper, the pages, and the scale when the sheet was scaled down", () => {
    expect(pageSummary({ paper: "A4", pages: 4, sheet: "Folio", zoom: 0.8782 })).toBe("A4 · 4 pages · Folio sheet at 88%");
    expect(pageSummary({ paper: "A4", pages: 1, sheet: "A4", zoom: 1 })).toBe("A4 · 1 page");
  });
});

describe("which return a route shows", () => {
  const target = { formCode: "2551Q", tin: "00012345300000", year: 2026, period: 3, mode: "return" };
  test("a form page is its code, taxpayer, year and period", () => {
    expect(formIdentity({ view: "form", params: { target } })).toBe("2551Q|00012345300000|2026|3|return");
  });
  test("an amendment's first save (another mode and key) is the same return", () => {
    const amend = { ...target, mode: "amend" };
    const saved = { ...target, mode: "return", key: 5 };
    expect(formIdentity({ view: "form", params: { target: amend } })).toBe(formIdentity({ view: "form", params: { target: saved } }));
  });
  test("a sample is not the return", () => {
    expect(formIdentity({ view: "form", params: { target: { ...target, mode: "sample" } } })).not.toBe(
      formIdentity({ view: "form", params: { target } }),
    );
  });
  test("another period, another return; no form page, no return", () => {
    expect(formIdentity({ view: "form", params: { target: { ...target, period: 2 } } })).not.toBe(
      formIdentity({ view: "form", params: { target } }),
    );
    expect(formIdentity({ view: "home", params: {} })).toBeNull();
    expect(formIdentity({ view: "form", params: {} })).toBeNull();
  });
});

describe("the page script", () => {
  test("it paints the desk, never the sheet, and sizes by mode", () => {
    const fit = chromeScript("fit", "#e2e2e7", false);
    expect(fit).toContain('"fit"');
    expect(fit).toContain("html{background:#e2e2e7 !important}");
    expect(fit).not.toContain(".sheet{background");
    expect(fit).toContain("window.innerWidth-48");
    const full = chromeScript(1, "#0e0e10", true);
    expect(full).toContain('typeof m==="number"');
    expect(full).toContain("rgba(0,0,0,.6)");
    // The first and last characters make one call (the page runs it as written).
    expect(fit.startsWith("(function(m,css){")).toBe(true);
    expect(fit.endsWith(");")).toBe(true);
  });
  test("Fit width's zoom is the sum the page runs: its width less 48, over the sheet's, between 0.3 and 2.5", () => {
    // An A4 sheet (595.28 pt, 793.71 CSS pixels) in a page 940 wide: 892 / 793.71.
    expect(Math.round(fitZoom(940, (595.28 * 4) / 3) * 10000)).toBe(11238);
    expect(fitZoom(100, 793.71)).toBe(0.3);
    expect(fitZoom(4000, 793.71)).toBe(2.5);
    // The script holds the same sum, with the same numbers.
    expect(chromeScript("fit", "#e2e2e7", false)).toContain("Math.max(0.3,Math.min(2.5,(window.innerWidth-48)/w))");
  });
});

describe("saved file name", () => {
  test("the last part of a path", () => {
    expect(baseName("/Users/x/Documents/BIR Form 2551Q.pdf")).toBe("BIR Form 2551Q.pdf");
    expect(baseName("C:\\Users\\x\\a.pdf")).toBe("a.pdf");
    expect(baseName("a.pdf")).toBe("a.pdf");
  });
});
