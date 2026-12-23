// Android: another app's screen that this app opened itself and waits for (the camera, the photo picker, the file or folder picker).
// Android stops the app under it, which to the lock looks like the person leaving. So one request gives the app one way out and back
// without locking, as the app's own print preview has (nativePrintPreview.ts), and nothing more:
//   out     the app may go to the background without locking, within OWN_SCREEN_LIMIT_MS of the request;
//   back    the cover stays until the answer is known: the page never shows before the app knows that it stays open;
//   answer  a photo, a file or "cancelled" uses the request up. The page is as it was left, and the next way out locks.
// Everything else locks as it always does: leaving again before the answer, the limit, a lock by any other way. A lock ends the
// request: what arrives after it changes nothing (the host asks the same of the file it is handed: after_path_prompt, bir-app-api).
// The host never locks by itself, so it is open exactly as long as the page is, and takes a file that was picked in time.
// iPhone, iPad and computers show these screens without leaving the app: there a request passes straight through.
import { signal } from "nsh";

/** How long after the request the app may still come back without its lock. */
export const OWN_SCREEN_LIMIT_MS = 3 * 60_000;

type Lifecycle = "active" | "inactive" | "background";

export interface OwnScreenRule {
  /** Opens the other app's screen and answers what it answers; `dismissed` when a lock came first, or while another one is open. */
  through<T>(open: () => Promise<T>, dismissed: T): Promise<T>;
  /** Shell, once for each lifecycle change, before it locks: whether the change belongs to the open request, so it does not lock. */
  atLifecycle(now: Lifecycle): boolean;
  /** A lock, or any other change of session: the request is over and everyone still waiting is told that it was dismissed. */
  drop(): void;
  /** Whether the cover stays over the page although the app is in front (a signal). */
  covers(): boolean;
}

interface Request {
  wall: number;
  steady: number;
  /** Not gone yet (a permission question only pauses the app), under the other app's screen, or back from it. */
  place: "here" | "away" | "back";
  /** Its answer came before the app was in front again: that return is let through. */
  answered: boolean;
  limit: ReturnType<typeof setTimeout>;
}

/** The wall clock runs while the device sleeps, the steady one cannot be set back: whichever says more counts. */
function over(request: Request): boolean {
  const wall = Date.now() - request.wall;
  return wall < 0 || Math.max(wall, performance.now() - request.steady) >= OWN_SCREEN_LIMIT_MS;
}

export function createOwnScreenRule(system: { android: () => boolean; lock: () => void }): OwnScreenRule {
  const covers = signal(false);
  const waiting = new Set<() => void>();
  let request: Request | null = null;
  let inFront = true;

  /** The request keeps the app open no longer. Its answer still counts until a lock comes: without a PIN none does. */
  function useUp(): void {
    if (!request) return;
    clearTimeout(request.limit);
    request = null;
    covers.set(false);
  }

  function atLimit(): void {
    const unseen = !inFront || covers();
    useUp();
    if (unseen) system.lock();
  }

  return {
    covers,
    through<T>(open: () => Promise<T>, dismissed: T): Promise<T> {
      if (!system.android()) return open();
      if (request) return Promise.resolve(dismissed);
      const mine: Request = { wall: Date.now(), steady: performance.now(), place: "here", answered: false, limit: setTimeout(atLimit, OWN_SCREEN_LIMIT_MS) };
      request = mine;
      return new Promise<T>((resolve, reject) => {
        const end = () => resolve(dismissed);
        waiting.add(end);
        const answered = () => {
          waiting.delete(end);
          if (request !== mine) return;
          if (inFront) useUp();
          else mine.answered = true;
        };
        (async () => open())().then(
          (answer) => {
            answered();
            resolve(answer);
          },
          (error) => {
            answered();
            reject(error);
          },
        );
      });
    },
    atLifecycle(now) {
      inFront = now === "active";
      if (!request) return false;
      const leavesAgain = now === "background" && (request.place === "back" || request.answered);
      if (over(request) || leavesAgain) {
        useUp();
        return false;
      }
      if (now === "background") request.place = "away";
      if (now !== "active") {
        covers.set(true);
        return true;
      }
      if (request.answered) useUp();
      else if (request.place === "away") request.place = "back";
      return true;
    },
    drop() {
      useUp();
      for (const end of waiting) end();
      waiting.clear();
    },
  };
}
