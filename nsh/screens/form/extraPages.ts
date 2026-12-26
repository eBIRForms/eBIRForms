// The line under the box where the filer counts attachments: a return with added rows or long texts prints lettered pages
// ("Page 2-A"), and the filer may want to count them. The labels are the host's, from the code that prints them; the line
// changes no number.
import type { ScreenFormExtraPages } from "../../bir";
import { joinNames } from "../../lib/facts";

/** "Your printed return has 1 extra page (Page 2-A) because of added rows or long texts. Count it here if you attach it."; "" for no pages. */
export function extraPagesText(pages: ScreenFormExtraPages | null | undefined): string {
  const labels = pages?.labels ?? [];
  if (!labels.length) return "";
  const [count, them] = labels.length === 1 ? ["1 extra page", "it"] : [`${labels.length} extra pages`, "them"];
  return `Your printed return has ${count} (${joinNames(labels)}) because of added rows or long texts. Count ${them} here if you attach ${them}.`;
}
