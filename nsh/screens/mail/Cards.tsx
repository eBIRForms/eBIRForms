// Mail on a phone: one card for each TIN, swiped like a bank app's, and under it that TIN's letters day by day. Swiping only looks at
// another box; the taxpayer that is open in the app stays the same.
import type { JSX, ScrollRef } from "nsh";
import { computed, effect, Scroll, signal, untracked, View, windowSize } from "nsh";
import { app, today } from "../../shell";
import { AppButton, CardStrip, Heading, Icon, PressCell, T_PX, Text, TextField, TintCard } from "../../ui";
import { LetterSheet } from "./LetterSheet";
import { badge, type Box, boxCount, clockTime, type DayGroup, dayGroups, HEAD_OFFICE, phoneLine, type Row, rowLabel, sentDay, type WaitingRow } from "./model";
import { BranchChips, NothingHere, StaleStrip } from "./parts";
import { mail } from "./state";
import { WhoseMail } from "./WhoseMail";

/** On a tablet the cards and the letters stand in a column this wide at most. */
const COLUMN = 640;
/** From so many cards on, a button that opens the whole list stands where the dots would. */
const LIST_FROM = 10;
/** Under this height (a phone on its side) the cards scroll away with the letters. */
const LOW = 560;

const room = (): number => Math.min(COLUMN, app.layout.mainWidth());
const at = (): number => Math.max(0, mail.cards().findIndex((b) => (b?.root ?? null) === (mail.box()?.root ?? null)));
const nameOf = (b: Box | null): string => b?.name ?? "All mail";

function MailCard(props: { box: Box | null; current: boolean }) {
  const fresh = () => (props.box ? (mail.fresh().get(props.box.root) ?? 0) : mail.freshAll());
  const line = () => (props.box === null ? boxCount(mail.boxes()) : (props.box.address ?? "Not verified yet"));
  const news = () => (fresh() > 0 ? `${badge(fresh())} new` : undefined);
  const action = () => {
    const address = props.box?.address;
    if (!address) return undefined;
    return { icon: "copy" as const, label: `Copy the address of ${nameOf(props.box)}`, testID: `mail-copy-${props.box?.root}`, onPress: () => void mail.copyAddress(address) };
  };
  return (
    <TintCard
      testID={`mail-card-${props.box?.root ?? "all"}`}
      title={nameOf(props.box)}
      line={line()}
      hueKey={props.box?.root}
      icon={props.box === null ? "inbox" : props.box.lock ? "lock" : undefined}
      badge={news()}
      label={[nameOf(props.box), line(), news()].filter(Boolean).join(", ")}
      current={props.current}
      action={action()}
      onPress={() => !props.current && mail.showBox(props.box?.root ?? null)}
    />
  );
}

/** The strip of cards, and from ten cards on the button to the whole list where the dots would be. */
function Strip(props: { onList: () => void }) {
  const tins = () => mail.boxes().length;
  return (
    <If when={mail.cards().length > 0}>
      <CardStrip
        testID="mail-strip"
        label="Whose mail"
        cards={mail.cards()}
        keyOf={(b) => b?.root ?? "all"}
        nameOf={nameOf}
        index={at()}
        onChange={(index) => mail.showBox(mail.cards()[index]?.root ?? null)}
        width={room()}
        under={
          mail.cards().length < LIST_FROM ? undefined : (
            <View class="w-full items-center pt-1">
              <AppButton
                testID="mail-whose-open"
                label={at() === 0 ? `All ${tins()} TINs` : `${at()} of ${tins()}`}
                accessibilityLabel={at() === 0 ? `All ${tins()} TINs. Open the list` : `${at()} of ${tins()} TINs. Open the list`}
                variant="ghost"
                size="sm"
                trailing={<Icon name="chevron-down" size={14} />}
                onPress={props.onList}
              />
            </View>
          )
        }
      >
        {(box, i) => <MailCard box={box()} current={at() === i()} />}
      </CardStrip>
    </If>
  );
}

const GROUP = "w-full overflow-hidden rounded-(--radius-card) border border-border bg-card";
const CELL = "w-full flex-row items-center gap-3 border-t border-border px-4 py-2.5 first:border-t-0";

/** One letter: the form and its period, whose it is or its branch, the time, and at the end a dot while it is new or a check. */
function LetterRow(props: { row: Row }) {
  const fresh = () => props.row.letter.is_new;
  return (
    <PressCell testID={`mail-row-${props.row.id}`} label={rowLabel(props.row, today())} class={CELL} style={{ minHeight: 64 }} onPress={() => mail.openLetter(props.row.id)}>
      <View class="min-w-0 flex-1">
        <If when={props.row.form} else={<Text variant="title" class={fresh() ? "" : "font-medium"}>{props.row.title}</Text>}>
          <View class="w-full flex-row flex-wrap items-baseline gap-x-1.5">
            <Text variant="title">{props.row.form}</Text>
            <Text variant="title" class={fresh() ? "" : "font-normal"}>{props.row.period}</Text>
          </View>
        </If>
        <Text variant="emph" tone="fg2" class="font-normal">{phoneLine(props.row, mail.box() === null)}</Text>
      </View>
      <Text variant="body" tone={fresh() ? "accent" : "fg2"} class={`shrink-0 tabular-nums ${fresh() ? "font-semibold" : ""}`}>{clockTime(props.row.at)}</Text>
      <View class="size-6 shrink-0 items-center justify-center">
        <If when={fresh()} else={<Icon name="check" size={18} tone="success" />}>
          <View testID={`mail-row-${props.row.id}-new`} class="size-2.5 rounded-full bg-accent-blue" />
        </If>
      </View>
    </PressCell>
  );
}

function Day(props: { day: DayGroup }) {
  return (
    <View class="w-full gap-2 px-3.5 pt-4">
      <Heading variant="emph" tone="fg2" class="px-1">{props.day.heading}</Heading>
      <View class={GROUP}>
        <Each of={props.day.rows} key={(r) => r.id}>{(r) => <LetterRow row={r()} />}</Each>
      </View>
    </View>
  );
}

/** A sent return without a letter: nothing to open. */
function WaitingLine(props: { row: WaitingRow }) {
  const all = () => mail.box() === null;
  const named = () => (all() ? props.row.branch !== HEAD_OFFICE : (mail.box()?.branches.length ?? 0) > 1);
  const under = () => [all() ? `${props.row.form} ${props.row.period}`.trim() : props.row.period, named() && props.row.branchName].filter(Boolean).join(" · ");
  return (
    <View testID="mail-waiting-row" class={CELL} style={{ minHeight: 64 }}>
      <View class="size-11 shrink-0 items-center justify-center rounded-full bg-warning-soft">
        <Icon name="clock" size={20} tone="warning" />
      </View>
      <View class="min-w-0 flex-1">
        <Text variant="title">{all() ? props.row.name : props.row.form}</Text>
        <If when={under()}>
          <Text variant="emph" tone="fg2" class="font-normal">{under()}</Text>
        </If>
      </View>
      <Text variant="body" tone="fg2" class="shrink-0">{sentDay(props.row.sent, today())}</Text>
    </View>
  );
}

/** What stands under the cards: the branches, the returns without a letter, the letters day by day. */
function Letters() {
  const days = computed(() => dayGroups(mail.shown().slice(0, mail.drawn()), today()));
  // A return that waits says enough where there is no letter yet; every other reason for an empty list is said.
  const nothing = () => {
    const what = mail.nothing();
    return what && !(what.kind === "empty" && mail.waiting().length > 0) && !(what.kind === "nomatch" && mail.waiting().length > 0) ? what : null;
  };
  return (
    <View testID="mail-letters" class="self-center pb-8" style={{ width: room() }}>
      <If when={(mail.box()?.branches.length ?? 0) > 1}>
        <Scroll testID="mail-branches" horizontal class="w-full" style={{ height: T_PX + 8 }} contentClass="flex-row items-center gap-2 px-3.5">
          <BranchChips all="All" />
        </Scroll>
      </If>
      <If when={mail.stale() && mail.shown().length > 0}>
        <View class="w-full px-3.5 pt-3">
          <StaleStrip class="rounded-(--radius-card)" />
        </View>
      </If>
      <If when={mail.waiting().length > 0}>
        <View testID="mail-waiting" class="w-full gap-2 px-3.5 pt-4">
          <Heading variant="emph" tone="fg2" class="px-1">No letter yet</Heading>
          <View class={GROUP}>
            <Each of={mail.waiting()} key={(w) => w.key}>{(w) => <WaitingLine row={w()} />}</Each>
          </View>
        </View>
      </If>
      <Each of={days()} key={(d) => d.key}>{(d) => <Day day={d()} />}</Each>
      <If when={mail.shown().length > mail.drawn()}>
        <View class="w-full items-center pt-4">
          <AppButton testID="mail-older" label="Older letters" onPress={mail.older} />
        </View>
      </If>
      <If when={mail.shown().length > 0 && mail.shown().length <= mail.drawn()}>
        <Text testID="mail-kept" variant="meta" tone="fg3" class="px-4 pt-5 text-center">Letters stay here for 400 days.</Text>
      </If>
      <If when={nothing()}>
        {(what) => <NothingHere what={what()} finding={{ title: "Nothing found", line: "Try another name or form." }} />}
      </If>
    </View>
  );
}

/** Mail in the phone layout: every phone and tablet, and a narrow window. */
export function Cards(): JSX.Element {
  mail.openNone();
  const listOpen = signal(false);
  let letters: ScrollRef | undefined;
  effect(() => {
    void mail.box()?.root;
    void mail.branch();
    untracked(() => letters?.scrollTo({ y: 0, animated: false }));
  });
  const low = () => windowSize().height < LOW;
  return (
    <View testID="mail-cards" class="min-h-0 w-full flex-1 bg-background">
      <If when={mail.searching()}>
        <View class="self-center px-3.5 pt-2" style={{ width: room() }}>
          <TextField testID="mail-search" value={mail.query()} onChange={mail.setQuery} icon="search" placeholder="Name, TIN or form" accessibilityLabel="Search" autoFocus returnKeyType="search" />
        </View>
      </If>
      <If when={!low()}>
        <Strip onList={() => listOpen.set(true)} />
      </If>
      <Scroll testID="mail-scroll" ref={(r: ScrollRef) => (letters = r)} keyboardShouldPersistTaps="handled" class="min-h-0 w-full flex-1">
        <If when={low()}>
          <Strip onList={() => listOpen.set(true)} />
        </If>
        <Letters />
      </Scroll>
      <LetterSheet />
      <WhoseMail open={listOpen()} onClose={() => listOpen.set(false)} />
    </View>
  );
}
