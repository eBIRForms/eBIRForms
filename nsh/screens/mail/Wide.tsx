// Mail on a computer: the letters on the left, the open one on the right. Above them, with more than one TIN, "All taxpayers" or the
// taxpayer that is open in the app; that one's branches; and with many TINs a field that finds one.
import type { JSX, ScrollRef } from "nsh";
import { effect, keymap, Scroll, untracked, View } from "nsh";
import { app, contentBox, today } from "../../shell";
import { AppButton, Avatar, Heading, Icon, type IconName, PressCell, Segmented, StepCircle, Text, TextField } from "../../ui";
import { badge, type Box, clip, fullTime, letterWords, type Row, rowLabel, sentDay, shortDay, type WaitingRow, waitingWords, whoOf, wideLines } from "./model";
import { BranchChips, NothingHere, OriginalText, StaleStrip, WaitingStrip } from "./parts";
import { mail, type Nothing } from "./state";
import { LetterTag } from "./Tag";

/** The list's widest, in points. */
const LIST = 300;

/**
 * The one box beside "All taxpayers": the one on screen (a narrow window that is made wide may show another TIN's than the open taxpayer's),
 * else the open taxpayer's box or its lock. Null when there is neither: Mail then shows every TIN and has no switch.
 */
const oneBox = (): Box | null => mail.box() ?? mail.boxes().find((b) => b.root === app.taxpayer()?.tin_root) ?? null;

/** A half of the switch: whose mail, and how much of it is new. */
const half = (name: string, fresh: number): string => (fresh > 0 ? `${clip(name, 28)} ${badge(fresh)}` : clip(name, 28));

/** "All taxpayers" | one of them, that one's branches, and "Find a TIN". */
function Controls() {
  const switched = () => mail.boxes().length > 1 && oneBox() !== null;
  return (
    <If when={switched() || (mail.box()?.branches.length ?? 0) > 1 || mail.canFind()}>
      <View testID="mail-controls" class="w-full flex-row flex-wrap items-center gap-2">
        <If when={switched()}>
          <Segmented
            testID="mail-switch"
            label="Whose mail"
            value={mail.box() ? "one" : "all"}
            options={[
              { value: "all", label: half("All taxpayers", mail.freshAll()) },
              { value: "one", label: half(oneBox()?.name ?? "", mail.fresh().get(oneBox()?.root ?? "") ?? 0) },
            ]}
            onChange={(value) => mail.showBox(value === "one" ? (oneBox()?.root ?? null) : null)}
          />
        </If>
        <If when={(mail.box()?.branches.length ?? 0) > 1}>
          <BranchChips all="All branches" />
        </If>
        <If when={mail.canFind()}>
          <View class="ml-auto">
            <TextField testID="mail-find" width={190} value={mail.query()} onChange={mail.setQuery} icon="search" placeholder="Find a TIN" accessibilityLabel="Find a TIN" />
          </View>
        </If>
      </View>
    </If>
  );
}

/** One letter: a dot while it is new, whose it is or what it is, its day. */
function LetterRow(props: { row: Row }) {
  const lines = () => wideLines(props.row, mail.box());
  return (
    <PressCell
      testID={`mail-row-${props.row.id}`}
      label={rowLabel(props.row, today())}
      selected={mail.open()?.id === props.row.id}
      class="w-full flex-row items-start gap-2 border-b border-border py-2.5 pr-4 pl-3"
      onPress={() => mail.open()?.id !== props.row.id && mail.openLetter(props.row.id)}
    >
      <View class="h-5 w-2 shrink-0 items-center justify-center">
        <If when={props.row.letter.is_new}>
          <View testID={`mail-row-${props.row.id}-new`} class="size-2 rounded-full bg-accent-blue" />
        </If>
      </View>
      <If when={mail.box() === null}>
        <Avatar name={props.row.name} size={28} hueKey={props.row.root} />
      </If>
      <View class="min-w-0 flex-1">
        <Text variant="control" class={props.row.letter.is_new ? "font-semibold" : ""}>{lines().bold}</Text>
        <Text variant="meta" tone="fg2">{lines().small}</Text>
      </View>
      <Text variant="meta" tone="fg3" class="shrink-0">{shortDay(props.row.at, today())}</Text>
    </PressCell>
  );
}

/** A sent return without a letter: nothing to open. */
function WaitingLine(props: { row: WaitingRow }) {
  const what = () => `${props.row.form} ${props.row.period}`.trim();
  const all = () => mail.box() === null;
  const under = () => (all() ? what() : (mail.box()?.branches.length ?? 0) > 1 ? props.row.branchName : "");
  return (
    <View testID="mail-waiting-row" class="w-full flex-row items-start gap-2 border-b border-border py-2.5 pr-4 pl-3">
      <View class="w-2 shrink-0" />
      <If when={all()}>
        <Avatar name={props.row.name} size={28} hueKey={props.row.root} />
      </If>
      <View class="min-w-0 flex-1">
        <Text variant="control">{all() ? whoOf(props.row) : what()}</Text>
        <If when={under()}>
          <Text variant="meta" tone="fg2">{under()}</Text>
        </If>
      </View>
      <Text variant="meta" tone="fg3" class="shrink-0">{sentDay(props.row.sent, today())}</Text>
    </View>
  );
}

/** The left column: the strips, then the letters of what is chosen above. */
function ListPane() {
  let list: ScrollRef | undefined;
  effect(() => {
    void mail.box()?.root;
    void mail.branch();
    void mail.waitingOnly();
    untracked(() => list?.scrollTo({ y: 0, animated: false }));
  });
  const width = () => Math.min(LIST, Math.round(app.layout.mainWidth() * 0.42));
  return (
    <View testID="mail-list-pane" class="min-h-0 shrink-0 border-r border-border" style={{ width: width() }}>
      <If when={mail.stale()}>
        <StaleStrip class="border-b border-border" />
      </If>
      <If when={mail.waiting().length > 0 || mail.waitingOnly()}>
        <WaitingStrip words={waitingWords(mail.waiting().length)} />
      </If>
      <Scroll testID="mail-list" ref={(r: ScrollRef) => (list = r)} class="min-h-0 flex-1" contentClass="pb-6">
        <If when={mail.waitingOnly()}>
          <Each of={mail.waiting()} key={(w) => w.key}>{(w) => <WaitingLine row={w()} />}</Each>
        </If>
        <If when={!mail.waitingOnly()}>
          <Each of={mail.shown().slice(0, mail.drawn())} key={(r) => r.id}>{(r) => <LetterRow row={r()} />}</Each>
          <If when={mail.shown().length > mail.drawn()}>
            <View class="w-full items-center pt-4">
              <AppButton testID="mail-older" label="Older letters" onPress={mail.older} />
            </View>
          </If>
          <If when={mail.shown().length > 0 && mail.shown().length <= mail.drawn()}>
            <Text testID="mail-kept" variant="meta" tone="fg3" class="px-4 pt-4 text-center">Letters stay here for 400 days.</Text>
          </If>
          <If when={mail.nothing()}>
            {(what) => <NothingHere what={what()} finding={{ title: "No taxpayer like that" }} />}
          </If>
        </If>
      </Scroll>
    </View>
  );
}

/** A label and its value: one of the letter's four facts. */
function Fact(props: { label: string; value: string; testID: string }) {
  return (
    <View class="w-full flex-row gap-3 border-t border-border px-4 py-2.5 first:border-t-0">
      <Text variant="body" tone="fg2" class="w-24 shrink-0">{props.label}</Text>
      <Text testID={props.testID} variant="control" class="min-w-0 flex-1 font-semibold tabular-nums">{props.value}</Text>
    </View>
  );
}

/** The open letter: what it says in one line, its facts, the ways on from it, its own words. */
function Letter(props: { row: Row }) {
  const words = () => letterWords(props.row.letter);
  const sent = () => (props.row.letter.test ? null : mail.returnOf(props.row.id));
  return (
    <View testID="mail-letter" class="w-full gap-4" style={{ maxWidth: 640 }}>
      <LetterTag row={props.row} />
      <Heading testID="mail-heading" variant="page">{words().heading}</Heading>
      <View class="w-full overflow-hidden rounded-(--radius-card) border border-border">
        <Fact testID="mail-fact-for" label="For" value={props.row.name} />
        <Fact testID="mail-fact-tin" label="TIN" value={props.row.letter.tin} />
        <Fact testID="mail-fact-branch" label="Branch" value={props.row.branchName} />
        <Fact testID="mail-fact-when" label={words().came ? "Came in" : "BIR got it"} value={fullTime(words().at)} />
      </View>
      <View class="w-full flex-row flex-wrap gap-2">
        <If when={sent()}>
          {(r) => <AppButton testID="mail-go-return" label="Go to the return" variant="primary" icon="file-text" onPress={() => mail.goToReturn(r())} />}
        </If>
        <AppButton
          testID="mail-see-original"
          label={mail.original() ? "Hide the original" : "See the original"}
          icon="mail"
          onPress={() => mail.original.set(!mail.original())}
        />
        <AppButton testID="mail-print" label="Print or save" icon="printer" disabled={mail.printing()} onPress={() => void mail.printLetter(props.row.id)} />
      </View>
      <If when={mail.original()}>
        <OriginalText row={props.row} />
      </If>
    </View>
  );
}

/** The right column while no letter is open. */
function PickOne() {
  const locked = () => mail.nothing()?.kind === "lock";
  const icon = (): IconName => (locked() ? "lock" : "mail");
  return (
    <View testID="mail-pick" class="w-full items-center gap-3 px-6 py-24">
      <StepCircle size={44}>
        <Icon name={icon()} size={20} />
      </StepCircle>
      <Text tone="fg2">{locked() ? "Nothing to read" : "Pick a letter"}</Text>
    </View>
  );
}

/** Whether there is a letter to pick, or a TIN whose letters will come: a page that only says why there is no box needs no second column. */
const twoColumns = (what: Nothing | null): boolean => what === null || what.kind === "lock" || what.kind === "nomatch" || what.kind === "empty";

/** Mail in the main surface of a computer window. */
export function Wide(): JSX.Element {
  mail.openFirst();
  let page: ScrollRef | undefined;
  effect(() => {
    void mail.open()?.id;
    untracked(() => page?.scrollTo({ y: 0, animated: false }));
  });
  // Escape closes the letter; what floats over the page (the panel, a dialog of the frame) closes first, as everywhere.
  effect(() => {
    if (mail.open() === null) return;
    return keymap.bind("escape", () => void (app.dismiss() || mail.closeLetter()), { when: "notEditing" });
  });
  const pad = () => contentBox("full", app.layout.mainWidth()).pad;
  const whole = () => !twoColumns(mail.nothing());
  return (
    <View testID="mail-wide" class="min-h-0 w-full flex-1">
      <View class="w-full shrink-0 gap-3 border-b border-border pt-7 pb-4" style={{ paddingLeft: pad(), paddingRight: pad() }}>
        <Heading variant="page" level={1}>Mail</Heading>
        <Controls />
      </View>
      <If
        when={!whole()}
        else={
          <Scroll testID="mail-whole" class="min-h-0 flex-1">
            <If when={mail.stale()}>
              <StaleStrip class="border-b border-border" />
            </If>
            <If when={mail.nothing()}>
              {(what) => <NothingHere what={what()} finding={{ title: "No taxpayer like that" }} />}
            </If>
          </Scroll>
        }
      >
        <View class="min-h-0 w-full flex-1 flex-row">
          <ListPane />
          <Scroll testID="mail-letter-pane" ref={(r: ScrollRef) => (page = r)} class="min-h-0 min-w-0 flex-1" contentClass="px-7 py-6">
            <If when={mail.open()} else={<PickOne />}>
              {(row) => <Letter row={row()} />}
            </If>
          </Scroll>
        </View>
      </If>
    </View>
  );
}
