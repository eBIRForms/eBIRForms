// The injected decision interface of the owner lock and Set PIN pages. Its lock-state fields mirror B1's
// owner_lock_state; B3 implements verify() by mapping verify_owner_pin's boolean or wait/lost error.

export type BiometricKind = "none" | "face_id" | "touch_id" | "windows_hello";

/** B1's owner_lock_state fields, exactly. */
export interface LockState {
  room_open: boolean;
  store_lost: boolean;
  has_pin: boolean;
  has_credential: boolean;
  needs_totp: boolean;
  totp_proven: boolean;
  first_pin_proof_required: boolean;
  first_pin_proof_proven: boolean;
  recovery_key: boolean;
  device_proof: boolean;
  /** Whether a fresh account email proof will currently let a locked reset write the PIN. */
  reset_proven: boolean;
  set_at: string | null;
  unlocked: boolean;
  failures: number;
  wait_secs: number;
}

/** Presentation facts the page cannot know from B1's store state. */
export interface LockPresentation {
  account_masked: string;
  biometric: BiometricKind;
  /** Queued or sending returns that a sign-out would leave waiting. */
  returns_waiting: number;
  /** Whether the client-handoff switch is on. Package C owns this fact; package A supplies it to the page. */
  client_sign_in: boolean;
}

export type VerifyResult =
  | { kind: "ok" }
  | { kind: "wrong" }
  | { kind: "client-ended" }
  | { kind: "retry" }
  | { kind: "wait"; secs: number }
  | { kind: "lost" };

export type MaybePromise<T> = T | Promise<T>;

export type PinResetStart =
  | { kind: "code"; expires_in: number }
  | { kind: "unavailable"; message: string | null };

export type PinResetVerify =
  | { kind: "verified" }
  | { kind: "wrong" | "expired" | "unavailable"; message: string | null };

export interface LockInterface {
  lockState(): LockState & LockPresentation;
  /** Live device biometric when the real adapter knows it asynchronously; the static state remains the test/simple fallback. */
  biometricKind?(): BiometricKind;
  verify(pin: string): MaybePromise<VerifyResult>;
  verifyTotp(token: string): MaybePromise<VerifyResult>;
  set(pin: string): MaybePromise<void>;
  biometric(): void;
  /** Ask for the platform owner proof. True only when the owner was verified and the reset may continue. */
  forgot(): MaybePromise<boolean>;
  /** Whether this platform can prove the person through the device login. */
  deviceProofAvailable?(): boolean;
  /** In a locked-legacy first-PIN state this records a proof only; it never unlocks the room here. */
  useRecoveryKey(key: string): MaybePromise<boolean>;
  /** Start the account-server email reset after the device-owner proof did not open the reset. */
  startReset(): MaybePromise<PinResetStart>;
  /** Check the emailed reset code. Verified is the only answer that may show Set PIN. */
  verifyReset(code: string): MaybePromise<PinResetVerify>;
  signOut(): MaybePromise<void>;
  clientSignIn(): void;
}

/** The only account rendering the lock page may use: two letters, bullets, and the domain. */
export function maskAccount(account: string): string {
  const at = account.lastIndexOf("@");
  if (at < 1) return "•••";
  const local = account.slice(0, at);
  const domain = account.slice(at + 1);
  const firstTwo = Array.from(local).slice(0, 2).join("");
  return `${firstTwo}•••@${domain}`;
}
