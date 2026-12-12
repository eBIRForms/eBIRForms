// The owner's open Ask-to-file requests. Read only at Home's mount and the shell's account-list refresh points,
// never on a timer; hidden whenever there is no answer, no own verified row, or no open request.
import { signal } from "nsh";
import { bir, type AccountAccessRequest } from "../../bir";
import { errorText } from "../../lib/errors";
import { toast } from "../../shell";
import { tinsList } from "../taxpayer/tins";

const requests = signal<AccountAccessRequest[] | null>(null);
const busy = signal<Record<string, boolean>>({});
let readGen = 0;

export function accessRequests(): AccountAccessRequest[] | null {
  return requests();
}

export function accessRequestBusy(id: string): boolean {
  return busy()[id] === true;
}

function ownerHasVerifiedRow(): boolean {
  return (tinsList()?.rows ?? []).some((row) => row.server_status === "approved" && !row.shared);
}

/** Reads the open requests when the kept TIN list proves this account owns a verified row. Any failed answer hides the section. */
export async function refreshAccessRequests(): Promise<AccountAccessRequest[] | null> {
  const gen = ++readGen;
  if (!ownerHasVerifiedRow()) {
    requests.set(null);
    return null;
  }
  try {
    const answer = await bir.account_access_requests();
    if (gen !== readGen) return requests();
    const open = answer.requests.filter((request) => request.state === "open");
    requests.set(open);
    return open;
  } catch {
    if (gen === readGen) requests.set(null);
    return null;
  }
}

function setBusy(id: string, on: boolean): void {
  const next = { ...busy() };
  if (on) next[id] = true;
  else delete next[id];
  busy.set(next);
}

function displayName(request: AccountAccessRequest): string {
  return request.registered_name ?? request.tin_masked;
}

/** Answers one request. The server words a refusal; a request that is gone leaves the list either way. */
export async function answerAccessRequest(request: AccountAccessRequest, answer: "decline" | "view" | "file"): Promise<void> {
  if (accessRequestBusy(request.id)) return;
  setBusy(request.id, true);
  let failed: string | null = null;
  try {
    await bir.answer_access_request(request.id, answer);
    if (answer === "decline") toast("Declined.");
    else if (answer === "view") toast(`${request.requester_email} can now view ${displayName(request)}.`);
    else toast(`${request.requester_email} can now file for ${displayName(request)}.`);
  } catch (error) {
    failed = errorText(error);
    toast(failed, "triangle-alert");
  }
  if (!failed || failed === "This request is no longer open.") {
    requests.set((requests() ?? []).filter((row) => row.id !== request.id));
  }
  await refreshAccessRequests();
  setBusy(request.id, false);
}
