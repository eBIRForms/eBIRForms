// What both looks of Mail are made of: the words that stand where letters would, the amber strips, the branch chips, and a letter's own words.
import type { JSX } from "nsh";
import { View } from "nsh";
import { AppButton, Heading, Icon, type IconName, PressCell, Spinner, StepCircle, Text } from "../../ui";
import { fullTime, fromOf, type Row } from "./model";
import { mail, type Nothing } from "./state";

/** One of the pages with nothing to list: a mark, a line, what to know or do about it. */
function Quiet(props: { testID: string; icon?: IconName; title: string; line?: string; action?: JSX.Element }) {
  return (
    <View testID={props.testID} class="w-full items-center gap-3 px-6 py-12">
      <If when={props.icon} else={<Spinner size={20} label={props.title} />}>
        <StepCircle size={44}>
          <Icon name={props.icon as IconName} size={20} />
        </StepCircle>
      </If>
      <View class="w-full items-center gap-1">
        <Heading variant="emph" class="text-center">{props.title}</Heading>
        <If when={props.line}>
          <Text testID={`${props.testID}-line`} tone="fg2" class="text-center">{props.line}</Text>
        </If>
      </View>
      {props.action}
    </View>
  );
}

/** What stands where the letters would. `finding` is what the look says when a search finds none. */
export function NothingHere(props: { what: Nothing; finding: { title: string; line?: string } }): JSX.Element {
  const what = (): Nothing => props.what;
  const lock = () => {
    const now = what();
    return now.kind === "lock" ? now.box.lock : null;
  };
  return (
    <>
      <If when={what().kind === "getting"}>
        <Quiet testID="mail-getting" title="Getting your letters" />
      </If>
      <If when={what().kind === "failed"}>
        <Quiet
          testID="mail-failed"
          icon="triangle-alert"
          title="Your letters could not be loaded."
          action={<AppButton testID="mail-try-again" label="Try again" disabled={mail.checking()} onPress={() => void mail.tryAgain()} />}
        />
      </If>
      <If when={what().kind === "nobox"}>
        <Quiet testID="mail-no-box" icon="mail" title="No mail box yet" line={(what() as { line?: string }).line ?? ""} />
      </If>
      <If when={lock()}>
        {(at) => (
          <Quiet
            testID="mail-lock"
            icon="lock"
            title="No mail box yet"
            line={at().line}
            action={
              <If when={at().action !== null}>
                <AppButton
                  testID="mail-verify"
                  label={at().action === "fix" ? "Fix it" : "Verify this TIN"}
                  variant="primary"
                  onPress={() => {
                    const now = what();
                    if (now.kind === "lock") mail.unlock(now.box);
                  }}
                />
              </If>
            }
          />
        )}
      </If>
      <If when={what().kind === "nomatch"}>
        <Quiet testID="mail-no-match" icon="search" title={props.finding.title} line={props.finding.line} />
      </If>
      <If when={what().kind === "empty"}>
        <Quiet testID="mail-empty" icon="inbox" title="No letters yet" line="They come here by themselves after you send a return." />
      </If>
    </>
  );
}

const STRIP = "w-full flex-row items-center gap-2 bg-warning-soft px-4 py-2.5";

/** The last try for new letters failed: what shows is from the time before, an empty box too. */
export function StaleStrip(props: { class?: string }) {
  return (
    <View testID="mail-stale" class={`${STRIP} ${props.class ?? ""}`}>
      <Icon name="info" size={14} tone="warning" />
      <Text variant="meta" tone="warning" class="min-w-0 flex-1">
        {mail.shown().length > 0 ? "Mail could not be refreshed. These are the letters from last time." : "Mail could not be refreshed."}
      </Text>
    </View>
  );
}

/** The computer's strip over the list: how many sent returns have no letter, and the way to them and back. */
export function WaitingStrip(props: { words: string }) {
  return (
    <PressCell
      testID="mail-waiting-strip"
      label={mail.waitingOnly() ? "Back to the letters" : props.words}
      class={STRIP}
      onPress={mail.toggleWaiting}
    >
      <Icon name={mail.waitingOnly() ? "arrow-left" : "clock"} size={14} tone="warning" />
      <Text variant="metaStrong" tone="warning" class="min-w-0 flex-1">{mail.waitingOnly() ? "Back to the letters" : props.words}</Text>
    </PressCell>
  );
}

/** The branches of the box on screen, one of them or all; nothing for a TIN with one branch. `all` is what the first chip says. */
export function BranchChips(props: { all: string }) {
  const chips = () => [{ code: null as string | null, name: props.all }, ...(mail.box()?.branches ?? [])];
  const chosen = (code: string | null) => mail.branch() === code;
  return (
    <Each of={chips()} key={(b) => b.code ?? "all"}>
      {(b) => (
        <AppButton
          testID={`mail-branch-${b().code ?? "all"}`}
          label={b().name}
          size="sm"
          variant={chosen(b().code) ? "primary" : "secondary"}
          selected={chosen(b().code)}
          onPress={() => mail.showBranch(b().code)}
        />
      )}
    </Each>
  );
}

/** One of the short lines over a letter's own words. */
function Head(props: { label: string; value: string }) {
  return (
    <View class="w-full flex-row gap-3">
      <Text variant="meta" tone="fg3" class="w-10 shrink-0">{props.label}</Text>
      <Text variant="meta" tone="fg2" class="min-w-0 flex-1">{props.value}</Text>
    </View>
  );
}

/** A letter's own words, exactly as they came, as text that can be selected; or why they are not here. */
export function OriginalText(props: { row: Row }) {
  const now = () => mail.textOf(props.row.id);
  const text = () => {
    const state = now();
    return state.at === "ready" ? state.text : null;
  };
  const failed = () => {
    const state = now();
    return state.at === "failed" ? state.line : null;
  };
  return (
    <View testID="mail-original" class="w-full gap-3 rounded-(--radius-card) border border-dashed border-border-strong bg-card p-4">
      <If when={now().at === "loading"}>
        <View class="w-full items-center py-6">
          <Spinner size={20} label="Opening the letter" />
        </View>
      </If>
      <If when={failed()}>
        {(line) => (
          <View class="w-full items-start gap-3">
            <Text testID="mail-original-failed" tone="fg2">{line()}</Text>
            <AppButton testID="mail-original-again" label="Try again" size="sm" onPress={() => void mail.fetchText(props.row.id)} />
          </View>
        )}
      </If>
      <If when={text()}>
        {(letter) => (
          <View selectable class="w-full gap-3">
            <View class="w-full gap-1 border-b border-border pb-3">
              <Head label="From" value={fromOf(props.row.letter, letter())} />
              <Head label="To" value={letter().to ?? ""} />
              <Head label="Date" value={fullTime(props.row.letter.received_at)} />
            </View>
            <Text testID="mail-original-text" class="w-full">{letter().text}</Text>
          </View>
        )}
      </If>
    </View>
  );
}
