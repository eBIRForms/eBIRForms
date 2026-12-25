// The previews the host has been told of, one per form code, as signals the preview window reads. One owner: only
// host.tsx writes what Rust says (`apply`, `remove`); the window only counts its page loads (`noteLoad`).
import { signal } from "nsh";
import type { PrintEvent } from "./native";

/** What a preview window shows: the current print input's privacy-safe render key and page shape. */
export interface Preview {
  key: string;
  /** The window's title: "BIR Form 2551Q · Q1 2026" (never the taxpayer). */
  title: string;
  /** The privacy-safe print-state key (`print-state-v1:<hash>`), never HTML, script or a file URL. */
  renderKey: string;
  /** How many print inputs it has shown. */
  revision: number;
  pages: number;
  paper: string;
  /** The paper's width in points (595.28 for A4). */
  paperWidth: number;
  sheet: string;
  zoom: number;
  /** How many times the native sheet finished loading. */
  loads: number;
}

const all = signal<Record<string, Preview>>({});

export const previews = {
  /** The preview of a form code, or undefined once its window closed. */
  get(key: string): Preview | undefined {
    return all()[key];
  },

  /** The form codes with a preview. */
  keys(): string[] {
    return Object.keys(all());
  },

  /** Takes in an "open" or "update" event: a new preview, or the newer input of the one that is open. */
  apply(event: PrintEvent, windowTitle?: string): void {
    all.update((now) => ({
      ...now,
      [event.key]: {
        key: event.key,
        title: windowTitle ?? now[event.key]?.title ?? event.title,
        renderKey: event.renderKey,
        revision: event.revision,
        pages: event.pages,
        paper: event.paper,
        paperWidth: event.paperWidth,
        sheet: event.sheet,
        zoom: event.zoom,
        loads: now[event.key]?.loads ?? 0,
      },
    }));
  },

  /** The preview's native sheet finished loading (its window calls this). */
  noteLoad(key: string): void {
    all.update((now) => (now[key] ? { ...now, [key]: { ...now[key], loads: now[key].loads + 1 } } : now));
  },

  /** Forgets a preview (its window closed). */
  remove(key: string): void {
    all.update((now) => {
      const { [key]: _gone, ...rest } = now;
      return rest;
    });
  },
};
