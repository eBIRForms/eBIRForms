// The one shell seam to the kit's system camera. Screens import this shell helper,
// never `nsh-extra` directly.
import { Camera } from "nsh-extra";
import type { PickedImage, TakePhotoOptions } from "nsh-extra";

/** Whether the system camera can take a photo on this device. */
export function systemCameraAvailable(): Promise<boolean> {
  return Camera.available();
}

/** Show the system's camera UI and answer the photo the person took, or null when cancelled. */
export function takeSystemCameraPhoto(options?: TakePhotoOptions | null): Promise<PickedImage | null> {
  return Camera.takePhoto(options);
}
