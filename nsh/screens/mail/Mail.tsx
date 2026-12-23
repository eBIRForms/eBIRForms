// Mail: the letters the BIR sends to a TIN's Buwiz address, for the TINs this account may read. On a computer a list and the open letter
// (Wide.tsx), in the phone layout one swiped card for each TIN (Cards.tsx); both say what model.ts says and share state.ts. The page is
// there only while the account's server has Mail switched on (store.mailState().on; the frame's app.mailOn()).
//
// Reads: bir.mail_state, list_mail and mail_waiting through the store. Writes: mark_mail_read. A letter's own words come with
// open_mail_letter, once, and stay on the device; check_mail asks for new ones when the page opens and when the app comes back to it.
import type { JSX } from "nsh";
import { untracked, View } from "nsh";
import { app } from "../../shell";
import { Cards } from "./Cards";
import { mail } from "./state";
import { Wide } from "./Wide";

export function Mail(): JSX.Element {
  mail.arrive(untracked(() => app.params()));
  mail.followTaxpayer();
  mail.keepFresh();
  return (
    <View testID="mail" class="min-h-0 w-full flex-1">
      <If when={app.layout.narrow()} else={<Wide />}>
        <Cards />
      </If>
    </View>
  );
}
