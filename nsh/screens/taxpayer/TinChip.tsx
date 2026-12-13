// The TIN status chip (D2): one tax profile's TIN and branch against the account's list (tins.ts is the owner). The server's
// own status word is the label (approved stays the product's "Activated"); Pending with the row's message; a fix row with the
// message and its action (opened through the host-pinned account link only);
// Not activated with the "Activate this TIN to send" button; a Test TIN chip when test_only; stale rows say when they were
// checked. The refusals are the host's own sentences, shown as thrown.
import { openUrl } from "nsh";
import type { JSX } from "nsh";
import { View } from "nsh";
import type { TinStatusRow } from "../../bir";
import { isoDate } from "../../lib/dates";
import { AppButton, Chip, Text } from "../../ui";
import { activateTin, askToFile, clearTinRefusal, markAccountSiteOpened, refreshTins, tinActivating, tinAsking, tinRefusal, tinRow } from "./tins";

/** "Checked <date>" for a stale row: the list's read day. */
function checkedDate(fetchedAt: number): string {
  return isoDate(new Date(fetchedAt * 1000));
}

const TONES = { activated: "success", pending: "warning", fix: "danger", not_activated: "neutral" } as const;
const LABELS = { activated: "Verified", pending: "In review", fix: "Needs a fix", not_activated: "Not verified" } as const;
const SERVER_LABELS: Record<string, string> = {
  approved: "Verified",
  unverified: "Not verified",
  pending: "In review",
  needs_fix: "Needs a fix",
  rejected: "Rejected",
  paused: "Paused",
  test_only: "Test only",
};

/** The owner-facing state: an unverified server row is Not verified even though its legacy next step is the account-site `fix` bucket. */
function shownState(row: TinStatusRow): keyof typeof LABELS {
  return row.server_status === "unverified" ? "not_activated" : row.state;
}

/** The server's status when one answered, in owner-facing words; the derived gate label only for a local not-activated row or a server too old to send one. */
function chipLabel(row: TinStatusRow): string {
  if (!row.server_status) return LABELS[row.state];
  return SERVER_LABELS[row.server_status] ?? row.server_status.replaceAll("_", " ").replace(/^./, (letter) => letter.toUpperCase());
}

/** Opens the row's account-site action, already pinned host-side to the account site. The list is asked again when
 * the app becomes active on the filer's return (the shell's listener), never here: nothing has changed yet at open. */
export function openAction(url: string): void {
  markAccountSiteOpened();
  void openUrl(url);
}

function shareChip(row: TinStatusRow): { label: string; tone: "neutral" | "success" | "warning" } | null {
  if (!row.shared) return null;
  if (row.share === "full") return { label: "Can file", tone: "success" };
  if (row.share === "held") return { label: "Can't file now", tone: "warning" };
  return { label: "View only", tone: "neutral" };
}

/** The Ask-to-file button a shareable row carries under the chip. */
export function AskRow(props: { tinFull: string; profileId: string; testID: string }) {
  const busy = () => tinAsking(props.tinFull);
  return (
    <View class="gap-1">
      <AppButton
        testID={`${props.testID}-ask`}
        label="Ask to file"
        size="sm"
        disabled={busy()}
        onPress={() => void askToFile(props.tinFull, props.profileId)}
      />
    </View>
  );
}

/** The Activate button and its refusal line, in the host's own words exactly as thrown. */
export function ActivateRow(props: { tinFull: string; testID: string }) {
  const refusal = () => tinRefusal(props.tinFull);
  const busy = () => tinActivating(props.tinFull);
  return (
    <View class="gap-1">
      <AppButton
        testID={`${props.testID}-activate`}
        label="Activate this TIN to send"
        size="sm"
        disabled={busy()}
        onPress={() => void activateTin(props.tinFull)}
      />
    </View>
  );
}

/** The refusal sentence of the last Activate, in the host's own words, with its Dismiss. Rendered for as long as it
 * stands, whatever the row's new state: a refresh flipping the row to pending or activated must not hide what the
 * server answered to the filer's own button press — that answer, not the row, is what explains the moment. */
export function RefusalRow(props: { tinFull: string; testID: string }) {
  const refusal = () => tinRefusal(props.tinFull);
  return (
    <If when={refusal()}>
      <View class="flex-row flex-wrap items-center gap-2">
        <Text testID={`${props.testID}-refusal`} variant="meta" tone="danger">{refusal()}</Text>
        <AppButton testID={`${props.testID}-refusal-dismiss`} label="Dismiss" size="sm" onPress={() => clearTinRefusal(props.tinFull)} />
      </View>
    </If>
  );
}

/**
 * The chip for one TIN root (9 digits) and branch (5 digits). Nothing when there is no list or no row for the pair
 * (an unreadable or incomplete list says nothing on screen; Queue decides then).
 */
export function TinChip(props: { tinRoot: string; branch: string; tinFull: string; testID?: string; compact?: boolean; typeConfirmed?: boolean }): JSX.Element {
  // Screens read with max_age 60 (the host serves memory younger than that); the refresh points are the shell's.
  void refreshTins(60);
  const id = () => props.testID ?? "tin-chip";
  const row = () => tinRow(props.tinRoot, props.branch);
  const shown = () => shownState(row()!);
  return (
    <If when={row()}>
      <View testID={id()} class="gap-1">
        <View class="flex-row flex-wrap items-center gap-1">
          <If
            when={shareChip(row()!)}
            else={<Chip testID={`${id()}-state`} label={chipLabel(row()!)} tone={TONES[shown()]} />}
          >
            {(share) => <Chip testID={`${id()}-share`} label={share().label} tone={share().tone} />}
          </If>
          <If when={row()!.share === "asked"}>
            <Chip testID={`${id()}-asked`} label="Asked" tone="warning" />
          </If>
          <If when={row()!.test_only}>
            <Chip testID={`${id()}-test`} label="Test TIN" tone="accent" />
          </If>
          <If when={row()!.stale}>
            <Text testID={`${id()}-stale`} variant="cap" tone="fg3">{`Checked ${checkedDate(row()!.fetched_at)}`}</Text>
          </If>
        </View>
        <If when={!props.compact}>
          <If when={row()!.message}>
            <Text testID={`${id()}-message`} variant="meta" tone="fg2">{row()!.message}</Text>
          </If>
          <If when={row()!.state === "fix" && row()!.action_url}>
            <AppButton
              testID={`${id()}-action`}
              label={row()!.server_status === "unverified" ? "Verify on your account" : "Fix on your account"}
              size="sm"
              onPress={() => openAction(row()!.action_url!)}
            />
          </If>
          <If when={(row()!.share === "can_ask" || row()!.share === "ended") && row()!.profile_id}>
            <AskRow tinFull={props.tinFull} profileId={row()!.profile_id!} testID={id()} />
          </If>
          <If when={shown() === "not_activated" && props.typeConfirmed !== false && !row()!.profile_id}>
            <ActivateRow tinFull={props.tinFull} testID={id()} />
          </If>
          <RefusalRow tinFull={props.tinFull} testID={id()} />
        </If>
      </View>
    </If>
  );
}
