// The rules of the client sign-in screen: pure.

/** The TIN typed on the client sign-in screen, or why it cannot be checked yet. */
export type SignInTarget = { error: string } | { root: string };

export function signInTarget(tin: string): SignInTarget {
  if (tin.length !== 9) return { error: "Type all 9 digits of the TIN." };
  return { root: tin };
}

export function signInLine(): string {
  return "Enter your TIN and your PIN.";
}

export function pinLengthError(pin: string): string | null {
  return pin.length === 4 ? null : "Type all 4 digits of the PIN.";
}

export function wrongPin(taxpayerHasNoPin: boolean): string {
  return taxpayerHasNoPin ? "That taxpayer has no PIN yet. The owner can set one in Settings." : "Wrong TIN or PIN. Try again.";
}
