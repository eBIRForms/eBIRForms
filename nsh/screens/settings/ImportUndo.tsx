// #523: the import safety copy's row in Settings > Account — while a copy is kept on this
// device, it shows Undo this import: the copy goes back exactly, and what is here now is
// kept as a copy first, so the undo can itself be undone.
import { AppButton, SettingRow } from "../../ui";
import { importUndoAvailable, undoImport } from "./importState";

export function ImportUndoRow() {
  return (
    <If when={importUndoAvailable()}>
      <SettingRow testID="settings-account-import-undo" title="Safety copy of the last import" hint="The data from before the last import is kept on this device">
        <AppButton
          testID="settings-account-import-undo-btn"
          label="Undo this import"
          size="sm"
          onPress={() => undoImport()}
        />
      </SettingRow>
    </If>
  );
}
