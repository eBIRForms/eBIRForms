// The rules of the sign-in, setup and account-gate screens (old app/main.js auth section, the old shell's auth.js, gate.js): pure.
/** The TIN typed on the sign-in screen: the admin account, a taxpayer, or why neither. */
export type SignInTarget = { error: string } | { root: string; admin: boolean };

/** Whose TIN `tin` (digits) is: the admin's root, or a taxpayer candidate the host credential check decides. */
export function signInTarget(tin: string, adminRoot: string | null): SignInTarget {
  if (tin.length !== 9) return { error: "Type all 9 digits of the TIN." };
  if (tin === adminRoot) return { root: tin, admin: true };
  return { root: tin, admin: false };
}

/** The account server's reserved test TIN roots, mirrored from
 * `crates/bir-core/src/mock_account.rs`'s `TEST_ROOTS`; the server marks their
 * rows `test_only` but exposes no reserved-root list. They may sync for dry-run
 * sends, but neither is the person's first real tax profile. */
export const ACCOUNT_TEST_ROOTS: readonly string[] = ["000000000", "111111114"];

/** Whether `tinRoot` is one of the account server's reserved test roots. */
export function isAccountTestRoot(tinRoot: string): boolean {
  return ACCOUNT_TEST_ROOTS.includes(tinRoot);
}

/** The first taxpayer that can be the owner's profile: the first row except the reserved test roots. */
export function firstOwnerTaxpayer<T extends { tin_root: string }>(taxpayers: readonly T[]): T | null {
  return taxpayers.find((taxpayer) => !isAccountTestRoot(taxpayer.tin_root)) ?? null;
}

/** The line under "Sign in": what to type, for the method and the "Forgot PIN?" path. `deviceLogin`: the device's own login can prove the admin. */
export function signInLine(o: { forgot: boolean; forAdmin: boolean; helpdesk: boolean; deviceLogin: boolean }): string {
  if (o.forgot && !o.forAdmin) return "The admin can open your account with their PIN.";
  if (o.forgot) return o.deviceLogin ? "Use your recovery key, or your Mac login." : "Use your recovery key.";
  if (o.helpdesk) return "Enter your TIN and your PIN. The help desk admin signs in with TIN 000-000-000.";
  return "Enter your TIN and your PIN.";
}

/** Why the code as typed cannot be checked yet; null when it is complete. */
export function codeLengthError(totp: boolean, code: string): string | null {
  if (code.length === (totp ? 6 : 4)) return null;
  return totp ? "Type all 6 digits of the code." : "Type all 4 digits of the PIN.";
}

/** The answer to a sign-in code that does not match. */
export function wrongCode(totp: boolean, taxpayerHasNoCode: boolean): string {
  if (taxpayerHasNoCode) return "That taxpayer has no PIN yet. Ask the admin to open it.";
  return totp ? "Wrong TIN or code. Try again." : "Wrong TIN or PIN. Try again.";
}
