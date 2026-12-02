// When the filing chrome may show (chrome_gate.js). The menu row and the window controls stay up for the whole life of the
// window. Everything that needs a finished account or profile (the toolbar, the taxpayer picker, the sidebar and its
// account switcher, and the filing menu commands) waits until first-run setup is done and the sign-in screen is not
// in front. The cloud account gate uses the same rule. Pure.

/** What the shell knows about its state. */
export interface ChromeState {
  booted: boolean;
  cloudLocked: boolean;
  appLocked: boolean;
}

/** Whether the filing chrome may show in this state. */
export function shellChromeVisible(state: ChromeState): boolean {
  return state.booted && !state.cloudLocked && !state.appLocked;
}
