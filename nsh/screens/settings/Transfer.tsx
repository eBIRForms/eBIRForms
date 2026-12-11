// Settings > Import / Export (old transferCards): Import data (a zip the host's file dialog picks), Import from BIR eBIRForms (the old
// program's folder, EbirFormsImport.tsx) and Export this profile (the Tax profile's card, reused). Without a taxpayer there is nothing to export.
import { View } from "nsh";
import { app } from "../../shell";
import { AppButton, Card, Dialog, SettingRow, Text } from "../../ui";
import { ProfileExportCard } from "../taxpayer";
import { Labeled } from "./parts";
import { askImport, cancelImport, confirmImport, importConfirming, importResultLine, importing, importUndoAvailable, undoImport } from "./importState";
import { EbirFormsImport } from "./EbirFormsImport";
import { safetyCopyLine, safetyCopyStatus } from "../auth/migrationNote";

export function TransferSection(props: { rows: string[] }) {
  const has = (id: string) => props.rows.includes(id);
  const showExport = () => has("export") && app.taxpayer() !== null;
  return (
    <>
      <If when={has("import")}>
        <Labeled label="Import">
          <Card testID="settings-data">
            <SettingRow testID="settings-import" title="Import data" hint="Restore a taxpayer or database export (.zip)">
              <AppButton
                testID="settings-import-btn"
                label={importing() ? "Importing…" : "Import"}
                size="sm"
                icon="upload"
                disabled={importing()}
                onPress={() => askImport()}
              />
            </SettingRow>
            <Text variant="meta" tone="fg3" testID="settings-import-help">
              Importing a backup replaces this account's tax profiles with the backup's. Returns sent after this backup was made will not be in it.
            </Text>
            <If when={importResultLine() !== null}>
              <Text variant="meta" tone="fg2" testID="settings-import-result">{importResultLine() ?? ""}</Text>
            </If>
            {/* #523: Undo this import — while a safety copy is on this device. */}
            <If when={importUndoAvailable()}>
              <SettingRow testID="settings-import-undo" title="Undo this import" hint="Puts back the data from before the last import; what is here now is kept as a copy first">
                <AppButton
                  testID="settings-import-undo-btn"
                  label="Undo this import"
                  size="sm"
                  onPress={() => undoImport()}
                />
              </SettingRow>
            </If>
            <Dialog testID="settings-import-confirm" width={430} open={importConfirming()} onOpenChange={(open) => !open && cancelImport()}>
              <View class="gap-3 p-5">
                <Text variant="title" testID="settings-import-confirm-title">Restore this backup?</Text>
                <Text variant="body" tone="fg2" testID="settings-import-confirm-copy">
                  Restore it only if you made it with this account. A backup made by another account can replace this account's profiles and returns.
                </Text>
                <View class="flex-row justify-end gap-2">
                  <AppButton testID="settings-import-confirm-cancel" label="Cancel" size="sm" onPress={() => cancelImport()} />
                  <AppButton testID="settings-import-confirm-restore" label="Restore" variant="primary" size="sm" onPress={() => void confirmImport()} />
                </View>
              </View>
            </Dialog>
            <EbirFormsImport />
          {/* The safety copy of the move to this account, while it is kept (§A.3.4). */}
          <If when={safetyCopyStatus() !== null}>
            {(() => {
              const row = safetyCopyStatus();
              return row === null ? null : (
                <SettingRow testID="settings-safety-copy" title="Safety copy" hint="">
                  <Text variant="meta" tone="fg2" testID="settings-safety-copy-line">{safetyCopyLine(row)}</Text>
                </SettingRow>
              );
            })()}
          </If>
          </Card>
        </Labeled>
      </If>
      <If when={showExport()}>
        <Labeled label="Export">
          <ProfileExportCard />
        </Labeled>
      </If>
      <If when={!has("import") && !showExport()}>
        <Text testID="settings-transfer-empty" tone="fg3">Add a taxpayer before exporting a profile.</Text>
      </If>
    </>
  );
}
