// The print preview window's launch size. The shipped rule fits the person's display; a test environment may
// name one exact size for a store capture.

/** Parses BIR_PRINT_PREVIEW_SIZE as WIDTHxHEIGHT in a test environment; null anywhere else or when malformed. */
export function testPreviewSize(raw: string | null | undefined, testEnvironment: boolean): { width: number; height: number } | null {
  if (!testEnvironment) return null;
  const match = /^([1-9]\d{2,4})x([1-9]\d{2,4})$/.exec(raw ?? "");
  if (!match) return null;
  return { width: Number(match[1]), height: Number(match[2]) };
}
