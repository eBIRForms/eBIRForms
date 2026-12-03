// sheetCap's arithmetic under the 0.8 kit: the inset is the keyboard's height with the bottom safe area included on
// every platform, and the kit lifts a bottom sheet above the keyboard itself, so the app's cap and pad are uniform —
// no Android-only compensations (they were written against the old modal, which shrank by the IME and reported no
// inset; #3154 and #3330 in the kit removed both). The headless harness never raises a software keyboard, so this is
// a pure-function test. A tall sheet with the keyboard up must never extend under the keyboard or off the top.
import { expect, test } from "nsh/test";
import { sheetBodyRoomOf, sheetBottomPad, sheetCap } from "./layers";
import { T_PX } from "./look";

/**
 * The sheet's top edge when it is as tall as the cap. The kit lifts the panel by the keyboard's height past the bottom
 * safe area (keyboard_lift); the panel pads its bottom by the safe area, so its content ends exactly at the keyboard's
 * top, and the cap measures from the lift.
 */
function sheetTop(windowHeight: number, safeBottom: number, keyboardHeight: number, cap: number): number {
  return windowHeight - Math.max(0, keyboardHeight - safeBottom) - cap;
}

test("a tall sheet with the keyboard up never extends under the keyboard or off the top", () => {
  // Android, 3-button navigation (411x914 dp, top inset 24): the keyboard inset is 336 + 48 = 384, the navigation bar
  // behind it included, as on iOS the home strip is. The uniform cap: 914 - 24 - (384 - 48) - 24 = 530, its top 24
  // clear of the status bar (the cap's own margin).
  const cap3 = sheetCap(914, 24, 48, 384);
  expect(cap3).toBe(914 - 24 - (384 - 48) - 24);
  expect(sheetTop(914, 48, 384, cap3)).toBe(48);
  expect(sheetTop(914, 48, 384, cap3)).toBeGreaterThanOrEqual(24);
  // Android, gesture navigation: the strip (16) behind the keyboard, the inset 352 — the same room, since only the
  // height past the safe area counts in either mode.
  const capG = sheetCap(914, 24, 16, 352);
  expect(capG).toBe(cap3);
  expect(sheetTop(914, 16, 352, capG)).toBe(48);
  // Keyboard down: no keyboard comes off in either mode.
  expect(sheetCap(914, 24, 48, 0)).toBe(914 - 24 - 24);
  // iOS (390x844, top inset 47, home strip 34, keyboard 300 over it): unchanged — 844 - 47 - (300 - 34) - 24.
  expect(sheetCap(844, 47, 34, 300)).toBe(844 - 47 - (300 - 34) - 24);
  // Landscape or split screen (360 tall, keyboard 200): the room is 360 - 24 - 200 = 136, and the floor is clamped
  // to it — never past it, so the sheet's top is never off the screen.
  const short = sheetCap(360, 24, 0, 200);
  expect(short).toBe(136);
  expect(sheetTop(360, 0, 200, short)).toBeGreaterThanOrEqual(24);
  // The keyboard inset never reported: the cap is the no-keyboard room.
  expect(sheetCap(914, 24, 48, 0)).toBe(914 - 24 - 24);
  // Nothing left above the keyboard at all: the cap is 0 rather than negative or off the top.
  expect(sheetCap(360, 24, 0, 336)).toBe(0);
});

test("the bottom pad is the safe area on every platform, keyboard up or down", () => {
  // Uniform under the 0.8 kit: the sheet stands on the keyboard, so padding for the navigation bar is never dropped
  // nor doubled — it sits behind the keyboard, the content ending right above it (sheet.md).
  expect(sheetBottomPad(48)).toBe(48);
  expect(sheetBottomPad(24)).toBe(24);
  expect(sheetBottomPad(34)).toBe(34);
  expect(sheetBottomPad(0)).toBe(0);
});

// #515's emulator numbers (1080x2400 at 2.625: a window 914.29 tall, status bar 24, keyboard 336.38 in both navigation
// modes; the bottom safe area 48 with 3-button navigation, 24 with gestures). Under the 0.8 kit the body room no longer
// depends on the navigation mode at all: pad and lift are uniform.
const W = 2400 / 2.625;
const KB = 883 / 2.625;
/** The pick list's height for a sheet body this tall: Pick.tsx's listHeight. */
const pickList = (room: number) => Math.max(T_PX * 2, room - 32 - 12 - T_PX);

test("the sheet ends its content at the keyboard's top in every navigation mode", () => {
  const header = T_PX + 16 + 1;
  const cap3 = Math.min(W * 0.9, sheetCap(W, 24, 48, KB + 48));
  const capG = Math.min(W * 0.9, sheetCap(W, 24, 24, KB + 24));
  expect(cap3).toBe(capG);
  const room3 = sheetBodyRoomOf(cap3, 48, true);
  const roomG = sheetBodyRoomOf(capG, 24, true);
  // Uniform padding means the body room differs by the navigation bar itself (48 vs 24): the lift and the cap are the
  // same in both modes, the padding behind the keyboard is the whole safe area, and the content ends exactly at the
  // keyboard's top in both — panel bottom (the lift, KB) plus the pad equals the keyboard inset in each mode.
  expect(roomG - room3).toBe(24);
  // The invariant itself, with real numbers: the lift is the inset less the safe area, the pad is the safe area, so the
  // content ends at lift + pad = the inset = the keyboard's top exactly, in both modes.
  const contentEnd3 = Math.max(0, KB + 48 - 48) + sheetBottomPad(48);
  const contentEndG = Math.max(0, KB + 24 - 24) + sheetBottomPad(24);
  expect(contentEnd3).toBe(KB + 48);
  expect(contentEndG).toBe(KB + 24);
  expect(pickList(roomG) - pickList(room3)).toBe(24);
  // iOS (390x844, home strip 34, keyboard 300 over it): body room unchanged from before the 0.8 kit.
  const iosCap = Math.min(844 * 0.9, sheetCap(844, 47, 34, 300));
  expect(sheetBodyRoomOf(iosCap, 34, true)).toBe(iosCap - 12 - header - 34);
  // A desktop window in the phone layout (no insets, no software keyboard, no touch header).
  const deskCap = Math.min(800 * 0.9, sheetCap(800, 0, 0, 0));
  expect(sheetBodyRoomOf(deskCap, 0, false)).toBe(deskCap - 12 - (28 + 16 + 1) - 0);
});
