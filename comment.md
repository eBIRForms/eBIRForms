## Android keyboard evidence, before and after

Before, on the kit alone: opening the ZIP code sheet raises the keyboard, and the sheet stands a little low — the search field and the list are visible, but the sheet sits closer to the keyboard and fewer rows fit. A person can still search and pick, but the sheet feels squeezed.

![ZIP sheet before](https://raw.githubusercontent.com/eBIRForms/eBIRForms/proof-media/1054/android/zip-sheet-before.png)

After, with this change: the same sheet stands taller above the keyboard, with more rows in view and nothing clipped or double-lifted. The search field is fully visible the whole time, and the sheet's rows stay reachable by thumb. The TIN page is unchanged — the field was already fully visible with the keyboard up, and it still is.

![ZIP sheet after](https://raw.githubusercontent.com/eBIRForms/eBIRForms/proof-media/1054/android/zip-sheet-after.png)
![TIN page before](https://raw.githubusercontent.com/eBIRForms/eBIRForms/proof-media/1054/android/tin-page-before.png)
![TIN page after](https://raw.githubusercontent.com/eBIRForms/eBIRForms/proof-media/1054/android/tin-page-after.png)

Checked by hand on the Android emulator on the 0.8.1 kit, the same script on both builds: open the sheet, type in the search, close the keyboard, scroll the list. A 22-second screen recording of each run: [before](https://github.com/eBIRForms/eBIRForms/blob/proof-media/1054/android/before-zip.mp4?raw=true), [after](https://github.com/eBIRForms/eBIRForms/blob/proof-media/1054/android/after-zip.mp4?raw=true). All data invented.
