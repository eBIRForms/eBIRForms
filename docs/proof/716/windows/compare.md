# Windows at cd2d8dafb — the driver's pictures against a camera on the screen

This table was made at cd2d8dafb, before the review's changes, and is the evidence #1174 cites. The driver's pictures
are the suite runner's own captures. The camera's frames are frames of a screen recording of the same steps, run as
scratch twins of the recipes with pauses between the steps, taken in the middle of the pause that stands for each
screenshot and cropped to the app's windows. The twins and the frames are not kept in this folder; the recording is
`media/pr1160-windows.mp4` on the proof-media/1160 branch.

Read before the table:

- The pauses are small drags on the main window's form page, which send the preview nothing. They raise the main
  window in front of the preview for part of each pause, so each camera frame is the one inside its pause in which the
  preview is most visible.
- In the p718 camera run the sheet never visibly changes scale or theme on screen after the first fit draw, while in
  the toolbar-and-keys camera run the sheet visibly repaints after every press and key.

## p718-proof

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-fit-light | paper at fit width, light | paper at fit width, light | yes |
| shot-100-light | paper narrowed to 100% (794 px against 908) | paper still at fit width, no visible repaint | no |
| shot-fit-dark | the same bytes as shot-fit-light (light) | light, sheet unchanged | yes (both light) |
| shot-100-dark | the same bytes as shot-fit-light | light, sheet unchanged | yes (both light) |

## p716 toolbar-and-keys

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-fit | fit width, the fit button lit | fit width, the fit button lit | yes |
| shot-100 | 100% | narrower paper | yes |
| shot-120 | 120% | wider paper | yes |
| shot-80 | 80% | narrower paper | yes |
| shot-key-100 | 100% after ctrl-0 | paper visibly narrowed (794 px) | yes |
| shot-key-120 | 120% after ctrl-= | paper visibly widened | yes |
| shot-key-80 | 80% after ctrl-- | paper visibly narrowed | yes |
| shot-key-fit | fit after ctrl-shift-0, the fit button lit | fit width, the fit button lit | yes |

## p716 form-guide, outline and info

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-off | sheet at 100%, no outline, guide off | sheet at 100%, guide switch off | yes |
| shot-info | the info popover open over the sheet | the info popover open over the sheet | yes |

The camera twins of the form-guide and outline recipes did not reach their later pictures: with the pauses in, the press
on Item 17 was refused ("node 1976 is offscreen at (653, 589): the point is outside its visible area") and the outline
step timed out ("node print-hover-box not found"). The recipes as committed pass those steps in the driver suite.

## p716-other (another form)

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-fit | fit width | fit width | yes |
| shot-100 | narrower | visibly narrower, repaint on screen | yes |
| shot-110 | wider | visibly wider, repaint on screen | yes |

## The theme

That picture run started with the theme label reading "system", set through the driver. After p718-suite the label
read "Light", and the dark pictures were light in the driver's pictures and on the screen alike. The run at f34a98432
(`README.md`) started the same way and took its dark pictures in the dark appearance.
