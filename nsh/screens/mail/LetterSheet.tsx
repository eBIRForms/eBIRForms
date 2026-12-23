// An open letter on a phone: a sheet with what it says in large type ("Short") or its own words ("Original"), and the next letter of the list.
import type { JSX } from "nsh";
import { computed, effect, signal, Text as NText, View, type ViewRef } from "nsh";
import { shareSheetAvailable, today } from "../../shell";
import { AppButton, Icon, IconButton, Segmented, Sheet, Text } from "../../ui";
import { letterWords, nearTime, type Row } from "./model";
import { OriginalText } from "./parts";
import { mail } from "./state";
import { LetterTag } from "./Tag";

/** One of the letter's facts. */
function Fact(props: { label: string; value: string; testID: string }) {
  return (
    <View class="w-full flex-row gap-3 border-t border-border py-2.5 first:border-t-0">
      <Text variant="emph" tone="fg2" class="w-20 shrink-0 font-normal">{props.label}</Text>
      <Text testID={props.testID} variant="emph" class="min-w-0 flex-1 text-right tabular-nums">{props.value}</Text>
    </View>
  );
}

/** What the letter says, short: a seal, "The BIR has your", the form, its period, and the four facts. */
function Short(props: { row: Row }) {
  const words = () => letterWords(props.row.letter);
  const test = () => props.row.letter.test;
  return (
    <View testID="mail-short" class="w-full items-center gap-5 pt-2">
      <View class={`size-22 shrink-0 items-center justify-center rounded-full ${test() ? "bg-accent-blue-soft" : "bg-success-soft"}`}>
        <Icon name={test() ? "flask-conical" : words().form ? "circle-check" : "mail"} size={44} tone={test() ? "accent" : "success"} />
      </View>
      {/* One heading for a screen reader: "The BIR has your 1601C for Nov 2026", not four pieces. */}
      <View testID="mail-heading" accessible role="header" accessibilityLevel={2} accessibilityLabel={words().heading} class="w-full items-center gap-0.5">
        <Text variant="title" tone="fg2" class="text-center font-normal">{words().over}</Text>
        <If when={words().form}>
          <NText class="text-center font-bold text-foreground" style={{ fontSize: 46, lineHeight: 54 }}>{words().form}</NText>
        </If>
        <If when={words().period}>
          <NText class="text-center text-foreground" style={{ fontSize: 20, lineHeight: 28 }}>{words().period}</NText>
        </If>
        <If when={words().formName}>
          <Text variant="body" tone="fg2" class="text-center">{words().formName}</Text>
        </If>
      </View>
      <View class="w-full">
        <Fact testID="mail-fact-when" label={words().came ? "Came in" : "Received"} value={nearTime(words().at, today())} />
        <Fact testID="mail-fact-for" label="For" value={props.row.name} />
        <Fact testID="mail-fact-tin" label="TIN" value={props.row.letter.tin} />
        <Fact testID="mail-fact-branch" label="Branch" value={props.row.branchName} />
      </View>
      <LetterTag row={props.row} class="self-center" />
    </View>
  );
}

/** The two buttons under the letter: the return it is for, when that is on this device, and its text for another app. */
function Actions(props: { row: Row; shares: boolean }) {
  const sent = () => (props.row.letter.test ? null : mail.returnOf(props.row.id));
  let button: ViewRef | undefined;
  return (
    <View class="min-w-0 flex-1 flex-row gap-2">
      <If when={sent()}>
        {(r) => (
          <View class="min-w-0 flex-1">
            <AppButton testID="mail-go-return" label="See return" icon="file-text" block onPress={() => mail.goToReturn(r())} />
          </View>
        )}
      </If>
      <View class="min-w-0 flex-1">
        <If
          when={props.shares}
          else={<AppButton testID="mail-copy-letter" label="Copy" icon="copy" variant="primary" block onPress={() => void mail.copyLetter(props.row.id)} />}
        >
          <AppButton
            testID="mail-share"
            label="Share"
            icon="share"
            variant="primary"
            block
            focusRef={(ref) => (button = ref)}
            onPress={() => void mail.shareLetter(props.row.id, button)}
          />
        </If>
      </View>
    </View>
  );
}

/** The sheet's own head, all in one line: the cross, what to show, the next letter of the list. */
function Head() {
  return (
    <View class="min-w-0 flex-1 flex-row items-center justify-between">
      <IconButton testID="mail-close" icon="x" tooltip="Close" onPress={mail.closeLetter} />
      <Segmented
        testID="mail-words"
        label="What to show"
        value={mail.original() ? "original" : "short"}
        options={[
          { value: "short", label: "Short" },
          { value: "original", label: "Original" },
        ]}
        onChange={(value) => mail.original.set(value === "original")}
      />
      <IconButton
        testID="mail-next"
        icon="arrow-right"
        tooltip="Next letter"
        disabled={mail.next() === null}
        onPress={() => {
          const next = mail.next();
          if (next !== null) mail.openLetter(next);
        }}
      />
    </View>
  );
}

/** The sheet over the list; closing it leaves the list where it was. */
export function LetterSheet(): JSX.Element {
  // The letter stays drawn while the sheet slides away.
  const row = computed<Row | null>((before) => mail.open() ?? before ?? null);
  const shares = signal(false);
  effect(() => {
    if (mail.open() === null) return;
    shareSheetAvailable().then((yes) => shares.set(yes), () => shares.set(false));
  });
  return (
    <Sheet
      testID="mail-sheet"
      open={mail.open() !== null}
      onOpenChange={(open) => !open && mail.closeLetter()}
      title={row()?.letter.test ? "Test letter" : "Letter from the BIR"}
      head={<Head />}
      footer={<If when={row()}>{(at) => <Actions row={at()} shares={shares()} />}</If>}
    >
      <If when={row()}>
        {(at) => (
          <If when={mail.original()} else={<Short row={at()} />}>
            <OriginalText row={at()} />
          </If>
        )}
      </If>
    </Sheet>
  );
}
