// CardStrip: cards beside one another, swiped one at a time, the next one in sight at the edge; dots under it say which one shows. It is
// nsh/base's Carousel (the platform's own scrolling, the arrow keys, "2 of 5" for screen readers) with this app's measures.
import type { JSX } from "nsh";
import { View } from "nsh";
import { Carousel, CarouselContent, CarouselItem, CarouselPagination, CarouselPaginationItem } from "nsh/base";

/** The strip's edge, and how much narrower than the room between its edges a card is, so that the next one shows. */
const EDGE = 14;
const PEEK = 28;

/** Props of CardStrip. */
export interface CardStripProps<T> {
  /** What the cards are, for screen readers. */
  label: string;
  cards: readonly T[];
  /** A card's own key: a card that moves to another place keeps what is in it. */
  keyOf: (card: T) => string;
  /** What screen readers call a card, after its place ("2 of 5: ..."), and its dot. */
  nameOf: (card: T) => string;
  /** The card at the front. */
  index: number;
  /** The person swiped to another card, or pressed its dot. */
  onChange: (index: number) => void;
  /** The strip's width in points. */
  width: number;
  /** What stands under the cards instead of the dots: too many cards for them. */
  under?: JSX.Element;
  testID?: string;
  children: (card: () => T, index: () => number) => JSX.Element;
}

/** The cards and the dots. A single card has the whole width and nothing under it. */
export function CardStrip<T>(props: CardStripProps<T>): JSX.Element {
  const single = () => props.cards.length < 2;
  return (
    <View class="self-center" style={{ width: props.width }}>
      <Carousel testID={props.testID} index={props.index} accessibilityLabel={props.label} class="w-full" onChange={({ index }) => props.onChange(index)}>
        <CarouselContent class="w-full gap-2.5 px-3.5 pt-2 pb-1">
          <Each of={props.cards} key={(card) => props.keyOf(card)}>
            {(card, i) => (
              <CarouselItem
                accessibilityLabel={`${i() + 1} of ${props.cards.length}: ${props.nameOf(card())}`}
                style={{ width: props.width - EDGE * 2 - (single() ? 0 : PEEK) }}
              >
                {props.children(card, i)}
              </CarouselItem>
            )}
          </Each>
        </CarouselContent>
        <If when={!single()}>
          <If
            when={props.under}
            else={
              <CarouselPagination accessibilityLabel={props.label} class="h-7 w-full flex-row items-center justify-center">
                <Each of={props.cards} key={(card) => props.keyOf(card)}>
                  {(card, i) => (
                    <CarouselPaginationItem index={i()} accessibilityLabel={props.nameOf(card())} class="group h-7 items-center justify-center px-1">
                      <View class="h-1.75 w-1.75 rounded-full bg-border-strong group-selected:w-5 group-selected:bg-foreground" />
                    </CarouselPaginationItem>
                  )}
                </Each>
              </CarouselPagination>
            }
          >
            {props.under}
          </If>
        </If>
      </Carousel>
    </View>
  );
}
