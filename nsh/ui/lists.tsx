// Rows and surfaces: ListGroup and ListRow, NameCell, EmptyRow, SettingRow, Card, PageHeader, Tabs (underlined).
// Rows inside a group are divided by hairlines: each row draws a top border except the first (`first:border-t-0`).
import type { JSX } from "nsh";
import { View } from "nsh";
import { Button, Tab, Tabs as BaseTabs } from "nsh/base";
import { Tooltip } from "./layers";
import { cx, T_H, TOUCH } from "./look";
import { Icon, Line, PageTitle, Text } from "./text";

/** A bordered list (radius 12) whose rows are divided by hairlines. */
export function ListGroup(props: { children?: JSX.Element; testID?: string }) {
  return (
    <View testID={props.testID} class="w-full overflow-hidden rounded-(--radius-card) border border-border">
      {props.children}
    </View>
  );
}

const ROW = "w-full flex-row items-center gap-3 border-t border-border px-4 py-2 first:border-t-0";

/** A list row: at least 52 tall, 8 by 16 padding, items centred 12 apart; with `onPress` it is a button (hover fill).
 *  `class` adds to its look: a row in the corner of a card with no clipping rounds its own fill. */
export function ListRow(props: { children?: JSX.Element; onPress?: () => void; accessibilityLabel?: string; testID?: string; class?: string }) {
  return (
    <If
      when={props.onPress}
      else={
        <View testID={props.testID} class={cx(ROW, props.class)} style={{ minHeight: 52 }}>
          {props.children}
        </View>
      }
    >
      <Button
        testID={props.testID}
        accessibilityLabel={props.accessibilityLabel}
        class={cx(ROW, "enabled:hover:bg-hover active:bg-selected focus-visible:bg-hover", props.class)}
        style={{ minHeight: 52 }}
        onPress={props.onPress}
      >
        {props.children}
      </Button>
    </If>
  );
}

/** Props of ChoiceRow. */
export interface ChoiceRowProps {
  /** What screen readers say of the row. */
  label: string;
  testID?: string;
  /** Picks it; a disabled row has none. */
  onPress?: () => void;
  /**
   * A press leaves the keyboard focus where it is, as a native combobox's list does: the row is no focus stop, so pressing it never
   * blurs the box that opened the list (SearchPick's wide field). The keys reach the rows through that box (Up, Down, Enter).
   */
  keepsFocus?: boolean;
  disabled?: boolean;
  /** The current value: a check at the end. */
  chosen?: boolean;
  /** Where the keys are (a desktop list's highlight): the hover fill. */
  lit?: boolean;
  /** The pointer came over it (desktop): move the highlight there. */
  onHover?: () => void;
  /** The whole label on hover (desktop rows are one line). */
  tooltip?: string;
  children?: JSX.Element;
}

/**
 * One choice of a searched list (SearchPick): on touch a 52-point row with a hairline under it, with a pointer a 32-point row that
 * the keys light (`lit`). The current choice has a check. Rows of a virtualised `List` are cells of their own, so the hairline is
 * each row's bottom border, not the group's `first:` rule.
 */
export function ChoiceRow(props: ChoiceRowProps) {
  const look = () =>
    cx(
      "w-full flex-row items-center gap-3 disabled:opacity-50",
      TOUCH ? "min-h-13 border-b border-border px-1 py-1.5 active:bg-selected" : "h-8 rounded-(--radius-ctl) px-2 enabled:hover:bg-hover",
      props.lit && "bg-hover",
    );
  const tooltip = () => (props.tooltip ? <Tooltip label={props.tooltip} /> : undefined);
  const content = () => (
    <>
      <View class="min-w-0 flex-1">{props.children}</View>
      <If when={props.chosen}>
        <Icon name="check" tone="fg" />
      </If>
    </>
  );
  // A Button is always a focus stop; a view that takes presses is not one with focusable={false}.
  if (props.keepsFocus)
    return (
      <View
        testID={props.testID}
        role="option"
        accessibilityLabel={props.label}
        accessibilityState={{ selected: props.chosen === true, disabled: props.disabled === true }}
        focusable={false}
        disabled={props.disabled}
        onPress={props.onPress ? () => props.onPress?.() : undefined}
        onMouseEnter={() => props.onHover?.()}
        tooltip={tooltip()}
        class={look()}
      >
        {content()}
      </View>
    );
  return (
    <Button
      testID={props.testID}
      role="option"
      accessibilityLabel={props.label}
      selected={props.chosen}
      disabled={props.disabled}
      onPress={props.onPress}
      onMouseEnter={() => props.onHover?.()}
      tooltip={tooltip()}
      class={look()}
    >
      {content()}
    </Button>
  );
}

/** A two-line name: 13/500 title over a 12 fg3 line, both truncating; flex 1 unless `width` is given. */
export function NameCell(props: { title: string; sub?: string | null; dim?: boolean; width?: number }) {
  return (
    <View class={cx("min-w-0", props.width === undefined && "flex-1")} style={{ width: props.width }}>
      <Line variant="control" tone={props.dim ? "fg3" : "fg"}>{props.title}</Line>
      <If when={props.sub}>
        <Line variant="meta" tone="fg3">{props.sub as string}</Line>
      </If>
    </View>
  );
}

/** Centred empty-state text inside a list, with an optional action under it. */
export function EmptyRow(props: { text: string; action?: JSX.Element; testID?: string }) {
  return (
    <View testID={props.testID} class="items-center gap-3 px-4 py-10">
      <Text tone="fg3" class="text-center">{props.text}</Text>
      {props.action}
    </View>
  );
}

/** A settings row: title and hint on the left, the control on the right; hairline above unless first. */
export function SettingRow(props: { title: string; hint?: string; children?: JSX.Element; testID?: string }) {
  return (
    <View testID={props.testID} class="w-full flex-row items-center gap-4 border-t border-border py-3.5 first:border-t-0">
      <View class="min-w-0 flex-1">
        <Text variant="control">{props.title}</Text>
        <If when={props.hint}>
          <Text variant="meta" tone="fg3">{props.hint}</Text>
        </If>
      </View>
      {props.children}
    </View>
  );
}

/** A bordered card on the surface (radius 12, 16 in) that stacks SettingRows. */
export function Card(props: { children?: JSX.Element; testID?: string; class?: string }) {
  return (
    <View testID={props.testID} class={cx("rounded-(--radius-card) border border-border bg-card px-4 py-1", props.class)}>
      {props.children}
    </View>
  );
}

/** Props of PageHeader. */
export interface PageHeaderProps {
  title: string;
  /** A leading avatar (40). */
  avatar?: JSX.Element;
  /** A line under the title (a MetaLine). */
  meta?: JSX.Element;
  /** A sentence under the title, 13 fg2. */
  lede?: string;
  /** Trailing actions (AppButtons); they wrap under the title when the pane is narrow. */
  actions?: JSX.Element;
}

/** A page's header: optional avatar, a 20/600 title, a meta line or a lede, and trailing actions. */
export function PageHeader(props: PageHeaderProps) {
  return (
    <View class="w-full flex-row flex-wrap items-center gap-3.5">
      {props.avatar}
      <View class="flex-1" style={{ minWidth: 180 }}>
        <PageTitle>{props.title}</PageTitle>
        <If when={props.meta}>
          <View class="mt-0.5">{props.meta}</View>
        </If>
        <If when={props.lede}>
          <Text tone="fg2" class="mt-1.5">{props.lede}</Text>
        </If>
      </View>
      <If when={props.actions}>
        <View class="max-w-full shrink-0 flex-row flex-wrap gap-2">{props.actions}</View>
      </If>
    </View>
  );
}

/** One tab of Tabs. */
export interface TabItem {
  value: string;
  label: string;
  /** A count in a pill after the label. */
  count?: string | number | null;
}

/**
 * Underlined tabs (Profile, Forms, Templates): 36 tall (44 on touch), a 2-point underline under the current one.
 * `fill`: the tabs share the row's width, each its count under its label, so five fit a 390 phone without scrolling.
 */
export function Tabs(props: { tabs: TabItem[]; value: string; onChange: (value: string) => void; testID?: string; fill?: boolean }) {
  return (
    <BaseTabs
      testID={props.testID}
      class="mt-5 mb-6 w-full flex-row gap-1 border-b border-border"
      indicatorClass="bottom-0 h-0.5 bg-foreground"
    >
      <Each of={props.tabs} key={(t) => t.value}>
        {(t) => (
          <Tab
            testID={props.testID ? `${props.testID}-${t().value}` : undefined}
            selected={t().value === props.value}
            onPress={() => props.onChange(t().value)}
            accessibilityLabel={t().label}
            class={cx(
              "group items-center rounded-t-(--radius-ctl) hover:bg-hover focus-visible:bg-hover",
              props.fill ? "grow justify-center gap-0.5 px-1" : "flex-row gap-1.5 px-2.5",
              // The underline is drawn under the tab: a fill over the chosen tab would hide it (hover and focus beat selected:, so say so).
              "selected:hover:bg-transparent selected:focus-visible:bg-transparent",
              props.fill ? "h-12" : TOUCH ? T_H : "h-9",
            )}
          >
            <Text variant="control" tone="fg2" lines={props.fill ? 1 : undefined} class="group-selected:text-foreground">{t().label}</Text>
            <If when={t().count !== undefined && t().count !== null && t().count !== ""}>
              <View class="rounded-full bg-hover px-1.5">
                <Text variant="cap" tone="fg2" class="tabular-nums">{String(t().count)}</Text>
              </View>
            </If>
          </Tab>
        )}
      </Each>
    </BaseTabs>
  );
}
