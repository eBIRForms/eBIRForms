// A test page's text at a device's larger text setting. A page test cannot set the system's own: a demo that takes `textScale` makes the
// type scale that many times bigger before it draws, and the test gives the app the same `fontScale()`.
import { TYPE } from "../theme/tokens";

export function scaleText(times: number): void {
  for (const role of Object.values(TYPE)) {
    Object.assign(role, { cls: role.cls.replace(/^text-\w+/, `text-[${Math.round(role.size * times)}px]`) });
  }
}
