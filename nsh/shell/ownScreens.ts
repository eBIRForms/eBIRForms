// The other apps' screens that this app opens and waits for: the camera, the photo picker, the file picker, the folder picker and the
// share sheet.
// Every one is here, behind the one rule that keeps the app open meanwhile on Android (lib/ownScreen.ts). A new button uses one of
// these, or adds its own here: scripts/tests/test_own_screens.py refuses the system's calls anywhere else, and ownScreens.test.tsx
// walks through every entry.
import { Picker, platform, type PickFilesOptions, type PickImagesOptions } from "nsh";
import { Camera, Share, type ShareContent, type ShareResult, type TakePhotoOptions } from "nsh-extra";
import { bir, type ImportResult, type LegacyScanAnswer } from "../bir";
import { createOwnScreenRule } from "../lib/ownScreen";
import { app } from "./app";
import { store } from "./store";

/** Shell tells it each lifecycle change and each lock, and keeps the cover while it says so. */
export const ownScreenRule = createOwnScreenRule({
  android: () => platform.os === "android",
  lock: () => void app.lockOwnerNow(),
});

export const ownScreens = {
  /** The system's camera: the photo the person took, or null when they cancelled. */
  takePhoto: (options?: TakePhotoOptions | null) => ownScreenRule.through(() => Camera.takePhoto(options), null),
  /** The system's photo picker: the pictures picked, none when they cancelled. */
  pickImages: (options?: PickImagesOptions | null) => ownScreenRule.through(() => Picker.pickImages(options), []),
  /** The system's file picker: the files picked, none when they cancelled. */
  pickFiles: (options?: PickFilesOptions | null) => ownScreenRule.through(() => Picker.pickFiles(options), []),
  /** The host's file dialog, then its import of the file picked. */
  importArchive: () => ownScreenRule.through<ImportResult>(() => store.writeAsync("import_archive"), { kind: "cancelled" }),
  /** The host's folder dialog, then its scan of the old eBIRForms folder picked. */
  scanLegacyFolder: () => ownScreenRule.through<LegacyScanAnswer>(() => bir.legacy_scan_folder(), { kind: "cancelled" }),
  /** The system's share sheet: "shared" once the person chose where it goes, "dismissed" when they closed it. */
  share: (content: ShareContent) => ownScreenRule.through<ShareResult>(() => Share.show(content), { action: "dismissed", target: null }),
};

/** Whether the system's camera can take a photo on this device. */
export function systemCameraAvailable(): Promise<boolean> {
  return Camera.available();
}

/** Whether this is a phone or tablet with the system's share sheet. A computer copies the text instead. */
export async function shareSheetAvailable(): Promise<boolean> {
  return (platform.os === "ios" || platform.os === "android") && (await Share.available());
}
