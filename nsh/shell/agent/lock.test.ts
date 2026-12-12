// F8-3, the frame's half: while the app is locked (the sign-in lock or the Buwiz gate in front, or not booted) or a taxpayer is signed
// in, the bridge does not even ask the owner-scoped host for the agent's screen commands: asking logged one lock
// refusal every poll, and popping could hold a stale room command. The host's half clears the queue when the session closes. Pure: the
// bridge with a fake listener and fake frame.
import { expect, test } from "nsh/test";
import { app } from "../app";
import { agentHostOpen, frameOpen, startAgentBridge, type FrameDeps } from "./index";

function fakeFrame() {
  const did: string[] = [];
  const deps: FrameDeps = {
    go: (view) => void did.push("go " + view),
    openReturn: (o) => void did.push("open " + o.code),
    refresh: (root) => void did.push("refresh " + root),
    toast: () => {},
    review: () => void did.push("review"),
    whenReady: async () => true,
    choose: () => true,
    verificationPaper: () => false,
    verificationPhonePaper: async () => false,
    verificationState: async () => undefined,
    sharingState: async () => undefined,
    sharingAsk: async () => undefined,
    quit: async () => void did.push("quit"),
  };
  return { did, deps };
}

const until = async (ok: () => boolean) => {
  for (let i = 0; i < 200 && !ok(); i++) await new Promise<void>((done) => setTimeout(done, 5));
};

test("a closed frame does not poll the host queue; reopening drops what waited behind it", async () => {
  const { did, deps } = fakeFrame();
  const queue: string[] = [];
  let open = false;
  let takes = 0;
  const stop = startAgentBridge({
    start: () => ({ built: true, active: true, address: "127.0.0.1:1", note: null }),
    drain: () => false,
    take: () => {
      takes++;
      return queue.shift() ?? null;
    },
    deps,
    every: 5,
    drainEvery: 1000,
    open: () => open,
    hostOpen: () => true,
  });
  queue.push(JSON.stringify({ op: "refresh", tin_root: "000123453" }), JSON.stringify({ op: "go", view: "filings" }));
  await new Promise<void>((done) => setTimeout(done, 30));
  expect(takes).toBe(0);
  expect(queue.length).toBe(2);
  expect(did).toEqual([]);

  // Signed in: the two commands that waited behind the sign-in screen are stale room state. The first
  // open tick pops and drops both; only a command queued after that acts in the signed-in room.
  open = true;
  await until(() => queue.length === 0);
  expect(did).toEqual([]);
  queue.push(JSON.stringify({ op: "go", view: "library" }));
  await until(() => did.length > 0);
  stop();
  expect(did).toEqual(["go library"]);
});

test("a locked frame does not poll even for quit", async () => {
  const { did, deps } = fakeFrame();
  const queue = [JSON.stringify({ op: "quit" })];
  let takes = 0;
  const stop = startAgentBridge({
    start: () => ({ built: true, active: true, address: "127.0.0.1:1", note: null }),
    drain: () => false,
    take: () => {
      takes++;
      return queue.shift() ?? null;
    },
    deps,
    every: 5,
    drainEvery: 1000,
    open: () => false,
  });
  await new Promise<void>((done) => setTimeout(done, 30));
  stop();
  expect(takes).toBe(0);
  expect(queue.length).toBe(1);
  expect(did).toEqual([]);
});

test("a host shutdown quits a locked frame without polling the command queue", async () => {
  const { did, deps } = fakeFrame();
  let takes = 0;
  const stop = startAgentBridge({
    start: () => ({ built: true, active: true, address: "127.0.0.1:1", note: null }),
    drain: () => true,
    take: () => {
      takes++;
      return null;
    },
    deps,
    every: 5,
    drainEvery: 5,
    open: () => false,
  });
  await until(() => did.length > 0);
  stop();
  expect(did).toEqual(["quit"]);
  expect(takes).toBe(0);
});

test("the command tick does not call the host while no owner room is open, and resumes when one is", async () => {
  const { did, deps } = fakeFrame();
  const queue: string[] = [];
  let hostOpen = false;
  let takes = 0;
  const stop = startAgentBridge({
    start: () => ({ built: true, active: true, address: "127.0.0.1:1", note: null }),
    drain: () => false,
    take: () => {
      takes += 1;
      return queue.shift() ?? null;
    },
    deps,
    every: 5,
    drainEvery: 1000,
    open: () => true,
    hostOpen: () => hostOpen,
  });
  queue.push(JSON.stringify({ op: "go", view: "filings" }));
  await new Promise<void>((done) => setTimeout(done, 30));
  expect(takes).toBe(0);
  expect(queue.length).toBe(1);
  expect(did).toEqual([]);
  hostOpen = true;
  await until(() => did.length > 0);
  stop();
  expect(did).toEqual(["go filings"]);
});

test("the frame is not open to the agent before it has booted", () => {
  expect(app.booted()).toBe(false);
  expect(app.agentLocked()).toBe(true);
  expect(frameOpen()).toBe(false);
  expect(agentHostOpen()).toBe(false);
});
