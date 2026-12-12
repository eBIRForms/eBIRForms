// A test fixture, not a screen: the migration pages (screens/auth/migration.tsx) for migration.test.tsx and
// shots/migration.test.tsx. `open(entry, { host: { params: { page } } })` picks the page:
//   moving | transient | transient-copy | moved | offered | unlock   (transient-copy: the copy-saved line after step 3 passed)
import { host, mount, signal, Text } from "nsh";
import { OsLogin } from "ebirforms/native";
import "./theme/fonts";
import { bir } from "./bir";
import { DeviceStorePage, LegacyUnlockPage, migrationPage, MovedNotOpenedPage, MovingPage, OfferPage, rereadMigration, TransientPage } from "./screens/auth/migration";
import { View } from "nsh";

const params = (host.params ?? {}) as { page?: string; computer?: boolean };
const page = params.page ?? "moving";
const legacyCalls = signal<string[]>([]);

if (page === "unlock" && params.computer === true) {
  let legacyState = { offered: true, pin: false, authenticator: false, recovery_key: false, computer_login: true };
  let migrationKind = "legacy_unlock";
  const hostRecord = bir as unknown as Record<string, unknown>;
  hostRecord.legacy_unlock_state = () => legacyState;
  hostRecord.legacy_unlock_try = async (kind: string, secret: string) => {
    legacyCalls.set([...legacyCalls(), `${kind}:${secret}`]);
    legacyState = { ...legacyState, offered: false };
    migrationKind = "none";
    return { kind: "ok", wait_secs: 0, profiles: 1, restored: 1, kept: 0, skipped: 0 };
  };
  hostRecord.legacy_unlock_not_now = async () => {
    legacyCalls.set([...legacyCalls(), "not_now"]);
    migrationKind = "none";
  };
  hostRecord.migration_state = () => ({ kind: migrationKind, copy_saved: false, detail: "" });
  const osLogin = OsLogin as unknown as Record<string, unknown>;
  osLogin.ownerCheck = async () => "device_owner";
  osLogin.proveOwner = async () => "verified";
  rereadMigration();
}

function Demo() {
  return (
    <View class="min-h-full w-full bg-background">
      {page === "moving" ? <MovingPage /> : null}
      {page === "transient" ? <TransientPage copySaved={false} detail="Could not reach the device folder." /> : null}
      {page === "transient-copy" ? <TransientPage copySaved detail="The move was interrupted." /> : null}
      {page === "moved" ? <MovedNotOpenedPage detail="The database did not pass its check." /> : null}
      {page === "device-store" ? <DeviceStorePage detail="the device store cannot be read" /> : null}
      {page === "offered" ? <OfferPage /> : null}
      {page === "unlock" && params.computer === true ? (
        <If when={migrationPage() !== null}>
          <LegacyUnlockPage />
        </If>
      ) : null}
      {page === "unlock" && params.computer !== true ? <LegacyUnlockPage /> : null}
      {page === "unlock" && params.computer === true ? <Text testID="demo-legacy-calls">{`legacy calls: ${legacyCalls().join(",") || "none"}; migration page: ${migrationPage()?.kind ?? "none"}`}</Text> : null}
    </View>
  );
}

mount(Demo);
