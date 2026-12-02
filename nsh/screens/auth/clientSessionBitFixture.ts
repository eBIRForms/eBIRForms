// Shared fixture for the client-session bit tests. Each scope-using test is its own file because the host's
// client truth deliberately survives the frame's FALSE bit; one file's scratch room cannot reset it for the next.
import type { open } from "nsh/test";
import { bir } from "../../bir";

export const ENTRY = "../../AuthDemo.tsx";
export const PARAMS = { demo: true, mode: "helpdesk" as const, adminPin: "1234", pins: { "000123453": "4321" }, readout: true, probe: true };
export type App = Awaited<ReturnType<typeof open>>;

export async function signInAsClient(app: App) {
  await app.waitFor("id:auth-card");
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame");
}

export async function probe(app: App): Promise<void> {
  await app.press("id:demo-probe-create");
}
