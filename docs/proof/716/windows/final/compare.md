# Windows compare, final head cd2d8dafb — driver pictures vs camera frames

Driver pictures are the suite runner's own captures (offscreen draw). Camera frames
are full-resolution frames of the screen recording, taken in the middle of the
pause that stands for each screenshot, cropped to the app's windows. The pause is a
chain of small drags on the main window's form page, which sends the preview nothing;
the scratch twins are under `camera/recipes/`.

Caveats read before the table:

- The pause drags raise the main window in front of the preview for part of each
  pause. Each camera frame here is the frame inside the middle of its pause in which
  the preview is most visible; where the preview stayed covered, the frame is the
  best available and says so.
- In the p718 camera run the sheet never visibly changes scale or theme on screen
  after the first fit draw (paper width constant, chrome light throughout), while in
  the p716 toolbar-and-keys camera run the sheet visibly repaints after the key
  presses. Read the per-picture rows with that split.

## p718-proof

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-fit-light | paper at fit width, light chrome | paper at fit width, light chrome | yes |
| shot-100-light | paper narrowed to 100% (794 px vs 908) | paper still at fit width, no visible repaint | no |
| shot-fit-dark | byte-identical to shot-fit-light (light) | light chrome, sheet unchanged | yes (both light, both wrong vs dark intent) |
| shot-100-dark | byte-identical to shot-fit-light | light chrome, sheet unchanged | yes (both light) |

Byte-identical driver pictures: shot-fit-light = shot-fit-dark = shot-100-dark.

## p716 toolbar-and-keys

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-fit | fit width, fit box filled | fit width, fit box filled | yes |
| shot-100 | 100% width | narrower paper visible | yes |
| shot-120 | 120% width | wider paper visible | yes |
| shot-80 | 80% width | narrower paper visible | yes |
| shot-key-100 | 100% after ctrl-0 | paper visibly narrowed (794 px) | yes |
| shot-key-120 | 120% after ctrl-= | paper visibly widened | yes |
| shot-key-80 | 80% after ctrl-- | paper visibly narrowed | yes |
| shot-key-fit | fit after ctrl-shift-0, fit box filled | fit width, fit box filled | yes |

## p716 form-guide

camera coverage is partial: the twin fails at press-item17 with
"`node 1976` is offscreen at (653, 589): the point is outside its visible area"
in every camera attempt (the same steps pass in the driver suite; the screenshot
ops themselves appear load-bearing for that press). One camera frame exists:

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-off | sheet at 100%, no hover box, guide off | sheet at 100%, guide switch off | yes |

Byte-identical driver pictures: shot-on = shot-preview = shot-tin-preview
(the preview picture does not change across the guide-on, item-lit and tin-lit steps;
the lit item shows on the form page, not in the preview window).

## p716 outline (hover twin)

no camera frames: the twin fails at step `outline` with
"wait_until timed out: node `print-hover-box` not found" (the same steps pass in
the driver suite).

## p716 info

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-info | info popover open over the sheet | info popover open over the sheet | yes |

## p716-other (other form)

| picture | driver shows | camera shows | agree |
| --- | --- | --- | --- |
| shot-fit | fit width | fit width | yes |
| shot-100 | narrower | visibly narrower, repaint on screen | yes |
| shot-110 | wider | visibly wider, repaint on screen | yes |

## Theme note

The picture run started with the theme label reading "system" (set through the
driver; the settling write landed). After p718-suite the persisted label reads
"Light": of the recipe's three tb-theme presses (system→light→dark→system) the
visible state never left light on screen, and the dark shots are light in both the
driver pictures and the camera frames.
