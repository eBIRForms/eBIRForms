// Package B's narrow seam for package A's real lock page. A owns navigation and the PIN flow; these are the only
// biometric decisions B needs it to call: the prompt was offered, the prompt succeeded, and a PIN was just set.
import { signal } from "nsh";
import { bir, type OwnerBiometricAnswer, type OwnerBiometricState } from "../../bir";

const SYSTEM_PROOF_BOUND_MS = 60_000;
const systemProofDepth = signal(0);

/** Whether one of the app's own OS owner/biometric sheets is still waiting for its answer. */
export function systemProofPending(): boolean {
  return systemProofDepth() > 0;
}

/** Mark the whole OS prompt round trip. The bound covers a prompt whose callback never arrives; it cannot stick the cover exception. */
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

export interface BiometricLockEvents {
  /** The system prompt is about to appear (or was requested); use this to avoid a second automatic prompt. */
  unlockOffered(): void;
  /** The OS verified the enrolled biometry and the host released exactly what a correct PIN would release. */
  unlockSucceeded(): void;
  /** Set PIN finished; package A renders BiometricOffer and calls `answerBiometricOffer` for Yes. */
  pinIsSet(): void;
}

/** Current offer for the lock page/Settings; kind none and enabled false fail closed. */
export function biometricLockState(): Promise<OwnerBiometricState> {
  return bir.owner_biometric_state();
}

/** The action a LockInterface returns as `biometric`: re-entrancy guarded, with no fallback other than the visible PIN. */
export function biometricUnlockAction(events: Pick<BiometricLockEvents, "unlockOffered" | "unlockSucceeded">): () => void {
  let running = false;
  return () => {
    if (running) return;
    running = true;
    events.unlockOffered();
    void withSystemProof(() => bir.unlock_owner_biometric())
      .then((answer) => {
        if (answer.unlocked) events.unlockSucceeded();
      })
      .catch(() => {
        // Fail closed: a host error changes nothing, and the PIN entry remains the fallback.
      })
      .finally(() => {
        running = false;
      });
  };
}

/** Yes on the post-Set-PIN offer, or the Settings switch turned on. The host asks the OS before storing the switch. */
export function answerBiometricOffer(yes: boolean): Promise<OwnerBiometricAnswer | null> {
  if (!yes) return Promise.resolve(null);
  return withSystemProof(() => bir.set_owner_biometrics(true));
}

/** Forgot PIN's device-owner proof. It does not unlock the room; package A decides what the reset flow may do next. */
export function proveOwnerForForgotPin() {
  return withSystemProof(() => bir.prove_device_owner());
}
