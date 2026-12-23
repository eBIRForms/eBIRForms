// TintCard: one card of a strip that is swiped, as a bank app's cards. Its fill is a data colour, like Avatar's tints: a deep tone of the
// hue its key has everywhere else in the app, the same in light and dark, with white ink on it. Only the kit holds these colours.
import type { JSX } from "nsh";
import { colorScheme, Image, Text as NText, View } from "nsh";
import { Button } from "nsh/base";
import { type IconName, ICONS } from "./icons";
import { hslToHex, hueFor, initials } from "./logic";
import { cx, FOCUS_RING } from "./look";

const WHITE = "#ffffff";
/** The words on the white badge. */
const INK = "#18181b";
/** The circle and the button on the card. */
const VEIL = "#ffffff2e";
/** A card without a key, the one that stands for all the others. */
const PLAIN = { light: "#18181b", dark: "#33333b" } as const;

/** The least height of a card, in points; long names and large system text make it grow. */
export const TINT_CARD_HEIGHT = 172;

/** Props of TintCard. */
export interface TintCardProps {
  /** Two lines at most. */
  title: string;
  line: string;
  /** What the hue comes from (the TIN root, as Avatar's); left out, the card is near black. */
  hueKey?: string;
  /** In the circle, instead of the title's initials. */
  icon?: IconName;
  /** On a white pill at the top right: "2 new". */
  badge?: string;
  /** What screen readers say of the card. */
  label: string;
  /** The card at the front. */
  current?: boolean;
  /** A round button at the bottom right. */
  action?: { icon: IconName; label: string; testID?: string; onPress: () => void };
  testID?: string;
  onPress?: () => void;
}

/** A white icon: the tone classes follow the appearance, the card does not. */
function WhiteIcon(props: { name: IconName; size: number }) {
  return <Image src={ICONS[props.name]} class="shrink-0" style={{ width: props.size, height: props.size, tintColor: WHITE }} />;
}

/** The card and its button beside each other, not one in the other: a screen reader reaches both. */
export function TintCard(props: TintCardProps): JSX.Element {
  const fill = () => (props.hueKey === undefined ? PLAIN[colorScheme()] : hslToHex(hueFor(props.hueKey), 46, 29));
  return (
    <View class="w-full">
      <Button
        testID={props.testID}
        accessibilityLabel={props.label}
        selected={props.current}
        class={cx("w-full items-stretch justify-between gap-3 p-4 active:opacity-90", FOCUS_RING)}
        style={{ minHeight: TINT_CARD_HEIGHT, borderRadius: 24, backgroundColor: fill() }}
        onPress={props.onPress}
      >
        <View class="w-full flex-row items-start justify-between">
          <View class="size-11 shrink-0 items-center justify-center rounded-full" style={{ backgroundColor: VEIL }}>
            <If
              when={props.icon}
              else={<NText class="font-semibold" style={{ fontSize: 16, color: WHITE, numberOfLines: 1 }}>{initials(props.title)}</NText>}
            >
              <WhiteIcon name={props.icon as IconName} size={20} />
            </If>
          </View>
          <If when={props.badge}>
            <View class="shrink-0 rounded-full px-2.5 py-1" style={{ backgroundColor: WHITE }}>
              <NText class="font-semibold tabular-nums" style={{ fontSize: 13, color: INK, numberOfLines: 1 }}>{props.badge}</NText>
            </View>
          </If>
        </View>
        <View class="w-full" style={{ paddingRight: props.action ? 56 : 0 }}>
          <NText class="font-bold" style={{ fontSize: 22, lineHeight: 27, color: WHITE, numberOfLines: 2 }}>{props.title}</NText>
          <NText class="tabular-nums" style={{ fontSize: 15, lineHeight: 22, color: WHITE, numberOfLines: 1 }}>{props.line}</NText>
        </View>
      </Button>
      <If when={props.action}>
        {(action) => (
          <Button
            testID={action().testID}
            accessibilityLabel={action().label}
            class={cx("absolute right-3.5 bottom-3.5 size-12 items-center justify-center rounded-full active:opacity-70", FOCUS_RING)}
            style={{ backgroundColor: VEIL }}
            onPress={() => action().onPress()}
          >
            <WhiteIcon name={action().icon} size={20} />
          </Button>
        )}
      </If>
    </View>
  );
}
