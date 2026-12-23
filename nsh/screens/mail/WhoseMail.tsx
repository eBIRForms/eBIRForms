// "Whose mail?": the phone's list of every TIN, for a person with more of them than cards can be swiped through.
import type { JSX } from "nsh";
import { signal, View } from "nsh";
import { Avatar, CountPill, Icon, PressCell, Sheet, Text, TextField } from "../../ui";
import { badge, type Box } from "./model";
import { BranchChips } from "./parts";
import { MANY_TINS, mail } from "./state";

const ROW = "w-full flex-row items-center gap-3 rounded-(--radius-row) px-2 py-2";

/** What stands at a row's end: a check on the one that shows, else its new letters. */
function End(props: { current: boolean; fresh: number }) {
  return (
    <If when={props.current} else={<If when={props.fresh > 0}><CountPill count={badge(props.fresh)} label={`${badge(props.fresh)} new`} /></If>}>
      <Icon name="check" size={20} tone="fg" />
    </If>
  );
}

function TinRow(props: { box: Box; onPick: () => void }) {
  const current = () => mail.box()?.root === props.box.root;
  const fresh = () => mail.fresh().get(props.box.root) ?? 0;
  const under = () => (props.box.lock ? "Not verified yet" : props.box.tin);
  return (
    <View class="w-full gap-2">
      <PressCell
        testID={`mail-whose-${props.box.root}`}
        label={[props.box.name, under(), fresh() > 0 && `${badge(fresh())} new`].filter(Boolean).join(", ")}
        selected={current()}
        class={ROW}
        style={{ minHeight: 56 }}
        onPress={props.onPick}
      >
        <Avatar name={props.box.name} size={40} hueKey={props.box.root} />
        <View class="min-w-0 flex-1">
          <Text variant="emph">{props.box.name}</Text>
          <Text variant="body" tone="fg2" class="tabular-nums">{under()}</Text>
        </View>
        <End current={current()} fresh={fresh()} />
      </PressCell>
      <If when={current() && props.box.branches.length > 1}>
        <View class="w-full flex-row flex-wrap gap-2 pb-2 pl-14">
          <BranchChips all="All" />
        </View>
      </If>
    </View>
  );
}

/** The sheet; a pick closes it, and the cards slide to that TIN. */
export function WhoseMail(props: { open: boolean; onClose: () => void }): JSX.Element {
  const find = signal("");
  const words = () => find().toLowerCase().split(/\s+/).filter(Boolean);
  const found = () => mail.boxes().filter((b) => words().every((w) => `${b.name} ${b.tin} ${b.root}`.toLowerCase().includes(w)));
  const close = () => {
    find.set("");
    props.onClose();
  };
  const pick = (root: string | null) => {
    mail.closeSearch();
    mail.showBox(root);
    close();
  };
  return (
    <Sheet testID="mail-whose-sheet" open={props.open} onOpenChange={(open) => !open && close()} title="Whose mail?">
      <If when={mail.boxes().length > MANY_TINS}>
        <TextField testID="mail-whose-find" value={find()} onChange={(text) => find.set(text)} icon="search" placeholder="Name or TIN" accessibilityLabel="Name or TIN" />
      </If>
      <View class="w-full gap-1">
        <If when={words().length === 0}>
          <PressCell testID="mail-whose-all" label="All mail, every TIN together" selected={mail.box() === null} class={ROW} style={{ minHeight: 56 }} onPress={() => pick(null)}>
            <View class="size-10 shrink-0 items-center justify-center rounded-full bg-foreground">
              <Icon name="inbox" size={18} tone="primaryFg" />
            </View>
            <View class="min-w-0 flex-1">
              <Text variant="emph">All mail</Text>
              <Text variant="body" tone="fg2">Every TIN together</Text>
            </View>
            <End current={mail.box() === null} fresh={mail.freshAll()} />
          </PressCell>
        </If>
        <Each of={found()} key={(b) => b.root}>{(b) => <TinRow box={b()} onPick={() => pick(b().root)} />}</Each>
        <If when={found().length === 0}>
          <View testID="mail-whose-none" class="w-full items-center gap-1 py-8">
            <Text variant="emph">Nothing found</Text>
            <Text tone="fg2">Try another name or TIN.</Text>
          </View>
        </If>
      </View>
    </Sheet>
  );
}
