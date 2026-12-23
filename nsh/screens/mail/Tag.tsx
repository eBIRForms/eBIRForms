// Where a letter comes from, in a soft pill: the BIR, checked, or a test.
import { View } from "nsh";
import { Icon, Text } from "../../ui";
import { letterWords, type Row } from "./model";

export function LetterTag(props: { row: Row; class?: string }) {
  const test = () => props.row.letter.test;
  return (
    <View
      testID="mail-tag"
      class={`shrink-0 flex-row items-center gap-1.5 rounded-full px-2.5 py-1 ${test() ? "bg-accent-blue-soft" : "bg-success-soft"} ${props.class ?? "self-start"}`}
    >
      <Icon name={test() ? "flask-conical" : "shield-check"} size={14} tone={test() ? "accent" : "success"} />
      <Text variant="metaStrong" tone={test() ? "accent" : "success"} class="font-semibold">{letterWords(props.row.letter).tag}</Text>
    </View>
  );
}
