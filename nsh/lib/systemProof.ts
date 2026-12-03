// The counted, bounded exception for one of the app's own OS owner/biometric sheets. The privacy cover must not sit
// over that sheet while it is pending, and the bound means a callback that never arrives cannot stick the exception.
import { signal } from "nsh";

const SYSTEM_PROOF_BOUND_MS = 60_000;
const systemProofDepth = signal(0);

/** Whether one of the app's own OS owner/biometric sheets is still waiting for its answer. */
export function systemProofPending(): boolean {
  return systemProofDepth() > 0;
}

/** Mark the whole OS prompt round trip. The bound covers a prompt whose callback never arrives. */
export async function withSystemProof<T>(work: () => Promise<T>): Promise<T> {
  systemProofDepth.update((n) => n + 1);
  let open = true;
  const finish = () => {
    if (!open) return;
    open = false;
    clearTimeout(timer);
    systemProofDepth.update((n) => Math.max(0, n - 1));
  };
  const timer = setTimeout(finish, SYSTEM_PROOF_BOUND_MS);
  try {
    return await work();
  } finally {
    finish();
  }
}
