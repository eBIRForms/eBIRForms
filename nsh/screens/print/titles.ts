// What the preview window says and does with the form page, in pure functions (no UI): its id and title, which return it
// belongs to, and the script the toolbar runs in the sheet's page (the desk color and the zoom).
import type { FormTarget } from "../form/FormPage";

/** What a device with no second window says (a phone). */
export const UNAVAILABLE = "Print preview is not available on this device.";

/**
 * The window id of a preview: the preview key only. Rust already makes that key a draft id or random id,
 * so adding the return here would copy its TIN into the window id for no benefit.
 */
export function windowId(key: string, _identity?: string | null): string {
  return `print:${key.replace(/[^A-Za-z0-9]+/g, "-")}`;
}

/**
 * The window title: the form number and the period only ("BIR Form 2551Q · Q1 2026"). A host title from an older
 * host function may still carry "— Juana Santos"; that suffix is dropped here too, so the window title, the print
 * UI and anything they log never carry a taxpayer's name or TIN. The name stays inside the printed sheet itself.
 */
export function previewTitle(hostTitle: string, period?: string | null): string {
  const form = hostTitle.replace(/\s+[-\u2010-\u2015\u2212\uFE58\uFE63\uFF0D]\s+.*$/u, "");
  return period ? `${form} · ${period}` : form;
}

/** What the toolbar says: "A4 · 4 pages · Folio sheet at 88%". */
export function pageSummary(info: { paper: string; pages: number; sheet: string; zoom: number }): string {
  const pages = `${info.pages} ${info.pages === 1 ? "page" : "pages"}`;
  const scaled = info.zoom < 0.995 ? ` · ${info.sheet} sheet at ${Math.round(info.zoom * 100)}%` : "";
  return `${info.paper} · ${pages}${scaled}`;
}

/** The part of a route this module reads (the frame's `Route`). */
export interface RouteLike {
  view: string;
  params: Record<string, unknown>;
}

/**
 * Which return a route shows, as far as a preview cares: code, taxpayer, year, period and whether it is a Form library
 * sample. Null when the route is not a form page. Moving to another return (or leaving the form) ends the preview;
 * saving an amendment for the first time (the same return, another mode and key) does not.
 */
export function formIdentity(route: RouteLike): string | null {
  if (route.view !== "form") return null;
  const target = route.params.target as FormTarget | undefined;
  if (!target || typeof target !== "object") return null;
  return [target.formCode, target.tin, target.year, target.period, target.mode === "sample" ? "sample" : "return"].join("|");
}

/** Fit width in the sheet's page: the page's width less this much (24 each side), within these factors of the sheet. */
const FIT_GUTTER = 48;
const FIT_MIN = 0.3;
const FIT_MAX = 2.5;

/**
 * The zoom factor Fit width gives a sheet `sheetWidth` wide in a page `pageWidth` wide (both in CSS pixels). It is the
 * sum `chromeScript("fit")` runs in the page, with the same numbers, so the toolbar says the zoom the page shows and
 * steps from it.
 */
export function fitZoom(pageWidth: number, sheetWidth: number): number {
  return Math.max(FIT_MIN, Math.min(FIT_MAX, (pageWidth - FIT_GUTTER) / sheetWidth));
}

/**
 * The script that paints the page's desk (the grey behind the sheets) in `desk` and sizes the sheets: a number is the
 * zoom factor (1 is the sheet's size), "fit" what `fitZoom` gives the page's width and its first sheet's. The
 * sheets themselves stay white; their shadow is lighter on a light desk.
 */
export function chromeScript(zoom: "fit" | number, desk: string, dark: boolean): string {
  const shadow = dark ? "0 6px 22px rgba(0,0,0,.6)" : "0 1px 3px rgba(0,0,0,.2),0 6px 18px rgba(0,0,0,.16)";
  const css = `html{background:${desk} !important}.sheet{box-shadow:${shadow} !important}`;
  return (
    '(function(m,css){var d=document.documentElement;var s=document.getElementById("preview-chrome");' +
    'if(!s){s=document.createElement("style");s.id="preview-chrome";document.head.appendChild(s);}' +
    's.textContent=css;d.style.zoom="1";var sh=document.querySelector(".sheet");' +
    `if(m==="fit"&&sh){var w=sh.getBoundingClientRect().width;if(w>0){d.style.zoom=String(Math.max(${FIT_MIN},Math.min(${FIT_MAX},(window.innerWidth-${FIT_GUTTER})/w)));}}` +
    'else if(typeof m==="number"){d.style.zoom=String(m);}' +
    'return "chrome";})(' +
    JSON.stringify(zoom) +
    "," +
    JSON.stringify(css) +
    ");"
  );
}

/** The file name of a path, for "Saved Juana.pdf". */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}
