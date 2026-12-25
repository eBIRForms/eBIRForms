// Buttons and navigation rows, each on nsh/base's Button (presses, keyboard focus, disabled, selected, the role).
import type { JSX, ViewRef } from "nsh";
import { View } from "nsh";
import { Button } from "nsh/base";
import type { IconName } from "./icons";
import { CTL, CTL_SM, cx, FOCUS_RING, T_MIN_H, T_SIZE, TOUCH, type Tone } from "./look";
import { Tooltip } from "./layers";
import { Icon, Kbd, Line, Spinner, Text } from "./text";

/** A button's look: primary (inverted ink), secondary (bordered surface), ghost (quiet), danger (soft tint). */
export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";

const VARIANT: Record<ButtonVariant, string> = {
  primary: "border-transparent bg-primary enabled:hover:opacity-90 active:opacity-80",
  secondary: "border-border-strong bg-card enabled:hover:bg-hover active:bg-selected selected:bg-selected",
  ghost: "border-transparent enabled:hover:bg-hover active:bg-selected selected:bg-selected",
  danger: "border-transparent bg-danger-soft enabled:hover:opacity-90 active:opacity-80",
};

const INK: Record<ButtonVariant, Tone> = { primary: "primaryFg", secondary: "fg", ghost: "fg2", danger: "danger" };

/** Props of AppButton. */
export interface AppButtonProps {
  label: string;
  /** Default secondary. */
  variant?: ButtonVariant;
  /** md: 32 tall, sm: 28 (both 44 on touch). */
  size?: "md" | "sm";
  /** Fills the container's width. */
  block?: boolean;
  /** A line under the label, inside the button: a dialog's choice and what it does. */
  hint?: string;
  /** A leading icon. */
  icon?: IconName;
  /** A leading element instead of the icon (an Avatar). */
  leading?: JSX.Element;
  /** An element after the label (a Kbd, a count). */
  trailing?: JSX.Element;
  disabled?: boolean;
  /** Pressed-in look while what it opens is open (secondary and ghost). */
  selected?: boolean;
  /** A tooltip; a label that says it all needs none. */
  tooltip?: string;
  /** What screen readers say, when the label is not enough. */
  accessibilityLabel?: string;
  testID?: string;
  /** Receives the button once mounted, for a dialog to put its default choice on the keyboard. */
  focusRef?: (ref: ViewRef) => void;
  onPress?: () => void;
}

/** The app's button: 13/500 label, optional icon, radius 6. */
export function AppButton(props: AppButtonProps) {
  const variant = () => props.variant ?? "secondary";
  const sm = () => props.size === "sm";
  const cls = () =>
    cx(
      "rounded-(--radius-ctl) border disabled:opacity-50",
      FOCUS_RING,
      VARIANT[variant()],
      props.block && "w-full",
      props.hint
        ? "flex-col items-start justify-center gap-0.5 px-3 py-2"
        : cx("flex-row items-center justify-center gap-1.5", sm() ? cx(CTL_SM, TOUCH ? "px-3" : "px-2.5") : cx(CTL, TOUCH ? "px-4" : "px-3")),
    );
  return (
    <Button
      testID={props.testID}
      ref={props.focusRef}
      class={cls()}
      disabled={props.disabled}
      selected={props.selected}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      tooltip={props.tooltip ? <Tooltip label={props.tooltip} /> : undefined}
      onPress={props.onPress}
    >
      <If
        when={props.hint}
        else={
          <>
            {props.leading ?? (props.icon ? <Icon name={props.icon} tone={INK[variant()]} /> : null)}
            <Line variant="control" tone={INK[variant()]}>{props.label}</Line>
            {props.trailing}
          </>
        }
      >
        <Text variant="control" tone={INK[variant()]}>{props.label}</Text>
        <Text variant="meta" tone={variant() === "primary" ? "primaryFg" : variant() === "danger" ? "danger" : "fg2"}>{props.hint}</Text>
      </If>
    </Button>
  );
}

/** Props of IconButton. */
export interface IconButtonProps {
  /** The 16-point icon; left out when `text` is given. */
  icon?: IconName;
  /** Small text instead of an icon ("100%"). */
  text?: string;
  /** Work in progress: a spinning loader instead of the icon, and no presses. */
  loading?: boolean;
  /** What it does, shown on hover and focus; the accessible name when no accessibilityLabel is given. */
  tooltip?: string;
  /** What screen readers say when the visual tooltip is absent or not enough. */
  accessibilityLabel?: string;
  /** A shortcut shown after the tooltip ("⌘B"). */
  shortcut?: string;
  /** On (what it toggles is shown): the selected fill. */
  pressed?: boolean;
  disabled?: boolean;
  /** A 6-point accent dot at the top right (something new). */
  dot?: boolean;
  testID?: string;
  onPress?: () => void;
  /**
   * A press leaves the keyboard focus where it is: no focus stop, so pressing it never blurs the box it sits in (SearchPick's
   * chevron, as a native combobox's button). Tab passes it by.
   */
  keepsFocus?: boolean;
}

/** A 28-point icon-only button (44 on touch): 16-point icon in fg2, the selected fill while pressed. */
export function IconButton(props: IconButtonProps) {
  const look = () =>
    cx(
      "items-center justify-center rounded-(--radius-ctl) enabled:hover:bg-hover active:bg-selected selected:bg-selected disabled:opacity-50",
      FOCUS_RING,
      TOUCH ? T_SIZE : "size-7",
    );
  const content = () => (
    <>
      <If when={props.loading}>
        <Spinner size={16} />
      </If>
      <If when={!props.loading && props.text !== undefined}>
        <Text variant="cap" tone={props.pressed ? "fg" : props.disabled ? "fg3" : "fg2"}>{props.text}</Text>
      </If>
      <If when={!props.loading && props.text === undefined && props.icon !== undefined}>
        <Icon name={props.icon as IconName} tone={props.pressed ? "fg" : props.disabled ? "fg3" : "fg2"} />
      </If>
      <If when={props.dot}>
        <View class={cx("absolute size-1.5 rounded-full bg-accent-blue", TOUCH ? "top-2.5 right-2.5" : "top-1 right-1")} />
      </If>
    </>
  );
  // A Button is always a focus stop; a view that takes presses is not one with focusable={false}.
  if (props.keepsFocus)
    return (
      <View
        testID={props.testID}
        role="button"
        class={cx(look(), props.pressed && "bg-selected")}
        accessibilityState={{ selected: props.pressed === true, disabled: props.disabled === true }}
        focusable={false}
        disabled={props.disabled || props.loading}
        accessibilityLabel={props.accessibilityLabel ?? props.tooltip}
        tooltip={props.tooltip ? <Tooltip label={props.tooltip} shortcut={props.shortcut} /> : undefined}
        onPress={props.onPress ? () => props.onPress?.() : undefined}
      >
        {content()}
      </View>
    );
  return (
    <Button
      testID={props.testID}
      class={look()}
      selected={props.pressed}
      disabled={props.disabled || props.loading}
      accessibilityLabel={props.accessibilityLabel ?? props.tooltip}
      tooltip={props.tooltip ? <Tooltip label={props.tooltip} shortcut={props.shortcut} /> : undefined}
      onPress={props.onPress}
    >
      {content()}
    </Button>
  );
}

/** Props of NavRow. */
export interface NavRowProps {
  label: string;
  /** An icon name, or an element (an Avatar, a Code). */
  leading?: IconName | JSX.Element;
  /** The current destination: the selected fill, ink in fg. */
  current?: boolean;
  /** A count after the label, in fg3. */
  count?: string | number | null;
  /** A shortcut hint. */
  kbd?: string;
  trailing?: JSX.Element;
  tooltip?: string;
  /** What screen readers say, when the label is not enough ("Mail, 4 new"). */
  accessibilityLabel?: string;
  testID?: string;
  /**
   * default: 32 tall, label 13/500 (the sidebar, the panels, Settings' sections). list: the rows of a list in a dialog (the command
   * palette, Start a return): at least 36 tall, 6 by 10 inside, label 13/400, as the old dialogs drew them. recent: the sidebar's Recent
   * rows: the label is 12/500 with the letters a little closer and may take a second line, so "2551Q Q3 2026 · Juana Santos" shows
   * whole in the 190 points beside the icon (the old row cut it at the SF font's width; Inter is wider).
   */
  size?: "default" | "list" | "recent";
  onPress?: () => void;
}

/** A sidebar or panel row: 32 tall (44 on touch), radius 8, the current one on the selected fill. */
export function NavRow(props: NavRowProps) {
  const list = () => props.size === "list";
  return (
    <Button
      testID={props.testID}
      class={cx(
        "group w-full flex-row items-center gap-2.5 rounded-(--radius-row) enabled:hover:bg-hover active:bg-selected selected:bg-selected",
        FOCUS_RING,
        list() ? (TOUCH ? cx(T_MIN_H, "px-2.5") : "min-h-9 px-2.5 py-1.5") : props.size === "recent" ? "min-h-8 px-2 py-1" : cx("px-2", CTL),
      )}
      selected={props.current}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      tooltip={props.tooltip ? <Tooltip label={props.tooltip} /> : undefined}
      onPress={props.onPress}
    >
      {typeof props.leading === "string" ? (
        <Icon name={props.leading as IconName} class="group-selected:tint-foreground" />
      ) : (
        props.leading
      )}
      <If
        when={props.size === "recent"}
        else={
          <Line variant={list() ? "body" : "control"} tone={list() ? "fg" : "fg2"} class={list() ? "flex-1" : "flex-1 group-selected:text-foreground"}>
            {props.label}
          </Line>
        }
      >
        <Text variant="metaStrong" tone="fg2" lines={2} class="min-w-0 flex-1 tracking-tight group-selected:text-foreground">{props.label}</Text>
      </If>
      <If when={props.count !== undefined && props.count !== null && props.count !== ""}>
        <Text variant="meta" tone="fg3" class="tabular-nums">{String(props.count)}</Text>
      </If>
      <If when={props.kbd}>
        <Kbd>{props.kbd}</Kbd>
      </If>
      {props.trailing}
    </Button>
  );
}
