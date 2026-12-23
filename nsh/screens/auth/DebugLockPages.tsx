// Debug-only mount of the owner lock and Set PIN components over a recording stub interface. B3 never uses this file.
import { signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { maskAccount, type BiometricKind, type LockInterface, type LockPresentation, type LockState, type VerifyResult } from "./lockInterface";
import { BiometricOffer } from "./BiometricOffer";
import { LockPage } from "./LockPage";
import { SetPinPage } from "./SetPinPage";
import { FirstPinProofPage } from "./FirstPinProofPage";

export interface DebugLockParams {
  page?: string;
  biometric?: BiometricKind;
  wrong?: boolean;
  wait?: number;
  lost?: boolean;
  refuseSet?: boolean;
  account?: string;
  client?: boolean;
  auto?: boolean;
  forgotVerified?: boolean;
  resetCode?: boolean;
  resetWrong?: boolean;
  resetExpired?: boolean;
  resetFails?: boolean;
  clientEnded?: boolean;
  totp?: boolean;
  retry?: boolean;
  recoveryKey?: boolean;
  deviceProof?: boolean;
}

const calls = signal<string[]>([]);
const version = signal(0);
const page = signal("lock");
let current: DebugLockParams = {};
type DebugLockState = LockState & LockPresentation;

const state = signal<DebugLockState>({
  room_open: true,
  store_lost: false,
  has_pin: true,
  has_credential: true,
  needs_totp: false,
  totp_proven: false,
  first_pin_proof_required: false,
  first_pin_proof_proven: false,
  recovery_key: false,
  device_proof: false,
  reset_proven: false,
  set_at: null,
  unlocked: false,
  failures: 0,
  wait_secs: 0,
  account_masked: maskAccount("an@example.com"),
  biometric: "face_id",
  returns_waiting: 0,
  client_sign_in: true,
});

export function resetDebugLock(params: DebugLockParams): void {
  current = params;
  page.set(params.page ?? "lock");
  calls.set([]);
  state.set({
    room_open: true,
    store_lost: params.lost === true,
    has_pin: true,
    has_credential: true,
    needs_totp: params.totp === true,
    totp_proven: false,
    first_pin_proof_required: true,
    first_pin_proof_proven: false,
    recovery_key: params.recoveryKey === true,
    device_proof: params.deviceProof === true,
    reset_proven: false,
    set_at: null,
    unlocked: false,
    failures: 0,
    wait_secs: params.wait ?? 0,
    account_masked: maskAccount(params.account ?? "an@example.com"),
    biometric: params.biometric ?? "face_id",
    returns_waiting: 0,
    client_sign_in: params.client !== false,
  });
  version.set(version() + 1);
}

const stub: LockInterface = {
  lockState: () => state(),
  biometricKind: () => state().biometric,
  verifyTotp: async (_token) => (current.clientEnded ? { kind: "client-ended" } : { kind: "wrong" }),
  verify: async (_pin) => {
    calls.set([...calls(), "verify"]);
    const result: VerifyResult = current.retry
      ? { kind: "retry" }
      : current.clientEnded
        ? { kind: "client-ended" }
        : current.wrong
          ? { kind: "wrong" }
          : { kind: "ok" };
    return result;
  },
  set: async (_pin) => {
    calls.set([...calls(), "set"]);
    if (current.refuseSet === true) throw new Error("Unlock with your current PIN first.");
  },
  biometric: () => calls.set([...calls(), "biometric"]),
  forgot: async () => {
    calls.set([...calls(), "forgot"]);
    return current.forgotVerified === true;
  },
  deviceProofAvailable: () => state().device_proof,
  useRecoveryKey: async (key) => {
    calls.set([...calls(), `useRecoveryKey ${key}`]);
    return key === "AAAA-BBBB-CCCC-DDDD";
  },
  startReset: async () => {
    calls.set([...calls(), "startReset"]);
    if (current.resetFails === true) throw new Error("the call failed");
    return current.resetCode === true ? { kind: "code", expires_in: 600 } : { kind: "unavailable", message: null };
  },
  verifyReset: async (code) => {
    calls.set([...calls(), `verifyReset ${code}`]);
    if (current.resetWrong === true) return { kind: "wrong", message: "That code is not right." };
    if (current.resetExpired === true) return { kind: "expired", message: "That reset code has expired. Ask for a new one." };
    return { kind: "verified" };
  },
  signOut: () => calls.set([...calls(), "signOut"]),
  clientSignIn: () => calls.set([...calls(), "clientSignIn"]),
};

export function DebugLockPages(props: DebugLockParams & { controls?: boolean }) {
  if (process.env.NODE_ENV === "production") return null;
  resetDebugLock(props);
  const remount = (next: Partial<LockState>) => {
    state.set({ ...state(), ...next });
    version.set(version() + 1);
  };
  return (
    <View testID="debug-lock-pages" class="flex-1 bg-background">
      <View class="flex-1">
        <If when={version() % 2 === 0}>
          {page() === "set" ? (
            <SetPinPage face={stub} />
          ) : page() === "prove" ? (
            <FirstPinProofPage face={stub} />
          ) : page() === "offer" ? (
            <BiometricOffer
              kind={state().biometric}
              yes={() => calls.set([...calls(), "biometricYes"])}
              notNow={() => calls.set([...calls(), "biometricNotNow"])}
            />
          ) : (
            <LockPage face={stub} automatic={props.auto !== false} />
          )}
        </If>
        <If when={version() % 2 === 1}>
          {page() === "set" ? (
            <SetPinPage face={stub} />
          ) : page() === "prove" ? (
            <FirstPinProofPage face={stub} />
          ) : page() === "offer" ? (
            <BiometricOffer
              kind={state().biometric}
              yes={() => calls.set([...calls(), "biometricYes"])}
              notNow={() => calls.set([...calls(), "biometricNotNow"])}
            />
          ) : (
            <LockPage face={stub} automatic={props.auto !== false} />
          )}
        </If>
      </View>
      <If when={props.controls !== false}>
        <View class="absolute top-0 left-0 flex-row gap-2">
          <Button testID="fx-lock" onPress={() => { page.set("lock"); remount({ wait_secs: 0, store_lost: false }); }}><Text>lock</Text></Button>
          <Button testID="fx-set" onPress={() => { page.set("set"); version.set(version() + 1); }}><Text>set</Text></Button>
          <Button testID="fx-wait" onPress={() => remount({ wait_secs: 65, store_lost: false })}><Text>wait</Text></Button>
          <Button testID="fx-lost" onPress={() => remount({ store_lost: true, wait_secs: 0 })}><Text>lost</Text></Button>
          <Button testID="fx-face" onPress={() => state.set({ ...state(), biometric: "face_id" })}><Text>face</Text></Button>
          <Text testID="fx-calls">{`calls: ${calls().join(",")}`}</Text>
        </View>
      </If>
    </View>
  );
}
