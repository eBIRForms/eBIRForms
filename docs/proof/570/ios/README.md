# Issue #570 iOS store-shot proof

App `5ed1361b`; NSH `88cc9f24`; tool `nsh 0.6.1 (88cc9f2)`; mock accounts, scratch rooms/device data and invented taxpayer data only. No store page was opened and nothing was submitted.

App Store Connect reference used: <https://developer.apple.com/help/app-store-connect/reference/screenshot-specifications/>. For 6.9-inch iPhone the accepted large-display sizes include 1320x2868 portrait / 2868x1320 landscape; for iPad 13-inch the accepted sizes include 2064x2752 portrait / 2752x2064 landscape.

## iphone-light

Run result: **5 pass, 1 fail, 8 not run**.

| capture | pixels | accepted | file |
|---|---:|---|---|
| sign-in | 1320x2868 | yes | [001-shot01.png](iphone-light/01-store-00-sign-in-shot/001-shot01.png) |
| form library | 1320x2868 | yes | [006-shot03.png](iphone-light/06-store-06-library-form/006-shot03.png) |

The run stopped at `store-06-library-form` step s5: `new-return-2551Q` never appeared after the delivered `nb-new` click. Failure screenshot, tree and receipt are in the run folder.

## iphone-dark

Run result: **5 pass, 1 fail, 8 not run**.

| capture | pixels | accepted | file |
|---|---:|---|---|
| sign-in | 1320x2868 | yes | [001-shot01.png](iphone-dark/01-store-00-sign-in-shot/001-shot01.png) |
| form library | 1320x2868 | yes | [006-shot03.png](iphone-dark/06-store-06-library-form/006-shot03.png) |

The run stopped at `store-06-library-form` step s5: `new-return-2551Q` never appeared after the delivered `nb-new` click. Failure screenshot, tree and receipt are in the run folder.

## ipad-light

Run result: **14 pass**.

| capture | pixels | accepted | file |
|---|---:|---|---|
| sign-in | 2064x2752 | yes | [001-shot01.png](ipad-light/01-store-00-sign-in-shot/001-shot01.png) |
| form library | 2064x2752 | yes | [006-shot03.png](ipad-light/06-store-06-library-form/006-shot03.png) |
| form filled | 2064x2752 | yes | [020-s16.png](ipad-light/07-store-07-fill-form/020-s16.png) |
| totals | 2064x2752 | yes | [007-shot05.png](ipad-light/08-store-08-totals/007-shot05.png) |
| print preview | 2064x2752 | yes | [005-shot06.png](ipad-light/09-store-09-print/005-shot06.png) |
| home | 2064x2752 | yes | [003-shot02.png](ipad-light/11-store-05-home/003-shot02.png) |
| profile | 2064x2752 | yes | [005-shot07.png](ipad-light/12-store-10-profile/005-shot07.png) |
| settings | 2064x2752 | yes | [004-shot08.png](ipad-light/13-store-11-settings/004-shot08.png) |
| home landscape | 2752x2064 | yes | [003-shot09.png](ipad-light/14-store-12-home-landscape/003-shot09.png) |
## ipad-dark

Run result: **14 pass**.

| capture | pixels | accepted | file |
|---|---:|---|---|
| sign-in | 2064x2752 | yes | [001-shot01.png](ipad-dark/01-store-00-sign-in-shot/001-shot01.png) |
| form library | 2064x2752 | yes | [006-shot03.png](ipad-dark/06-store-06-library-form/006-shot03.png) |
| form filled | 2064x2752 | yes | [020-s16.png](ipad-dark/07-store-07-fill-form/020-s16.png) |
| totals | 2064x2752 | yes | [007-shot05.png](ipad-dark/08-store-08-totals/007-shot05.png) |
| print preview | 2064x2752 | yes | [005-shot06.png](ipad-dark/09-store-09-print/005-shot06.png) |
| home | 2064x2752 | yes | [003-shot02.png](ipad-dark/11-store-05-home/003-shot02.png) |
| profile | 2064x2752 | yes | [005-shot07.png](ipad-dark/12-store-10-profile/005-shot07.png) |
| settings | 2064x2752 | yes | [004-shot08.png](ipad-dark/13-store-11-settings/004-shot08.png) |
| home landscape | 2752x2064 | yes | [003-shot09.png](ipad-dark/14-store-12-home-landscape/003-shot09.png) |

## Defect table

| simulator | appearance | suite result | capture pixels | App Store Connect size verdict |
|---|---|---|---|---|
| iPhone 17 Pro Max (6.9-inch) | light | 5 pass, 1 fail, 8 not run | 1320x2868 | all captures accepted |
| iPhone 17 Pro Max (6.9-inch) | dark | 5 pass, 1 fail, 8 not run | 1320x2868 | all captures accepted |
| iPad Pro 13-inch (M5) | light | 14 pass | 2064x2752, 2752x2064 | all captures accepted |
| iPad Pro 13-inch (M5) | dark | 14 pass | 2064x2752, 2752x2064 | all captures accepted |
