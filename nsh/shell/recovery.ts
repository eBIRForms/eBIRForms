// Wording for the one launch notice after an unreadable database is quarantined and recreated.
export function recoveredDatabaseMessage(copy: string): string {
  return `The old database could not be opened. A copy is at ${copy}. Nothing was deleted; a new empty database was started.`;
}
