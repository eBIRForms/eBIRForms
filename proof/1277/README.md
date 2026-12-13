# Windows dense-page fidelity diagnosis

Blank-form WebView2 baseline versus the native Windows Print-to-PDF raster, after best integer shift. Images are rendered at 150 dpi unless noted; crop composites are 300-dpi captures.

## Pooled attribution, failing pages only

The classifier assigns each over-threshold pixel to the nearest native op class, with shaded-region residue inspected manually. The broad gray fills themselves match; the residue inside them is glyph-edge difference, so it is counted as text.

| source | over16 pixels |
|---|---:|
| text glyphs | 44.55% |
| rules and borders | 51.77% |
| fills or shading | ~0% |
| images | 2.38% |
| other or unclassified | 1.29% |

Per page:

| page | text | rules/borders | images | other |
|---|---:|---:|---:|---:|
| 0605 p1 | 88.12% | 9.91% | 0.84% | 1.12% |
| 1702RT p1 | 42.81% | 53.20% | 2.95% | 1.04% |
| 1702RT p2 | 42.07% | 54.81% | 2.48% | 0.65% |
| 1702RT p3 | 29.32% | 65.22% | 3.24% | 2.22% |
| 1702RT p4 | 30.92% | 65.35% | 2.26% | 1.48% |
| 2551Q p1 | 45.72% | 50.48% | 2.28% | 1.51% |
| 2307 p1 | 36.02% | 60.20% | 2.59% | 1.19% |

## Painter separation

All comparisons are against the same blank WebView2 baseline after padding the sheet-height native PDF render to the physical A4 raster; best shifts remain `(0,0)`.

| comparison, failing pages only | mean-diff range | over16 range | threshold passes |
|---|---:|---:|---:|
| printed raster vs WebView2 | 10.12–17.03 | 6.65–11.36% | 2/7 |
| direct lane-C raster at 150 dpi vs WebView2 | 10.46–16.93 | 8.84–14.06% | 0/7 |
| krilla PDF rendered at 150 dpi vs WebView2 | 7.43–10.11 | 5.74–8.02% | 6/7 |
| krilla PDF render vs direct lane-C raster | 11.20–16.30 | 7.70–11.40% | 1/7 |
| direct lane-C raster vs printed raster | 12.70–20.30 | 8.20–12.50% | 0/7 |

The krilla PDF painter is therefore much closer to the WebView2 baseline than the raster print path. The raster painter itself is the largest fidelity gap, and the Windows print pipeline adds further resampling/rasterization difference.

## Measurements

At x=1000 in the 300-dpi 0605 page render, representative horizontal rules measure:

| rule centre | WebView2 | native print |
|---|---:|---:|
| y≈190 | 7 px | 6 px |
| y≈440 | 8 px | 7 px |
| y≈520 | 8 px | 8 px |
| y≈665 | 8 px | 7 px |
| y≈810 | 8 px | 7 px |
| hairline y≈722 | 4 px | 2 px |
| hairline y≈792 | 4 px | 3 px |

The repeated rules are usually one device pixel thinner in the native print raster and sit about 2 px lower at 300 dpi (1 px at 150 dpi). This is local raster rounding, not a global page translation: whole-page best shifts remain zero.

For the `Payment Form` caption on 0605 at 300 dpi, the WebView2 glyph box is 561×72 px; native print is about 560×70–71 px, starts 2 px lower, and has about 8–13% fewer thresholded ink pixels depending on threshold. At 150 dpi the krilla/direct-native box is about 280×35 px versus 281×37 px for WebView2. Sampled HTML and ops both use Arimo, matching size and weight metadata, so this is primarily a rasterization/antialiasing/hinting difference rather than missing text or an obviously wrong face.

## Visual finding

The crops show the same pattern throughout: native text occupies nearly the same position and width but has lighter/thinner cores; horizontal rules and grid hairlines are thinner; gray shading is visually unchanged. No missing or extra elements were found in the inspected worst regions.

A separate page-size observation: the lane-C krilla proof PDF pages are 595.28×840.89 pt (the sheet box), not physical A4 595.32×841.92 pt. The comparisons above pad that sheet render onto the A4 raster instead of rescaling it.

## Images

- [Diff heatmap contact sheet](diff-heatmap-contact-sheet.png)
- [0605 p1 heatmap](0605-12312025090203-p1-diff-heatmap.png) / [0605 p1 crops](0605-12312025090203-p1-worst-crops.png)
- [1702RT p1 heatmap](1702RT-122025-p1-diff-heatmap.png) / [1702RT p1 crops](1702RT-122025-p1-worst-crops.png)
- [1702RT p2 heatmap](1702RT-122025-p2-diff-heatmap.png) / [1702RT p2 crops](1702RT-122025-p2-worst-crops.png)
- [1702RT p3 heatmap](1702RT-122025-p3-diff-heatmap.png) / [1702RT p3 crops](1702RT-122025-p3-worst-crops.png)
- [1702RT p4 heatmap](1702RT-122025-p4-diff-heatmap.png) / [1702RT p4 crops](1702RT-122025-p4-worst-crops.png)
- [2551Q p1 heatmap](2551Q-122025Q1-p1-diff-heatmap.png) / [2551Q p1 crops](2551Q-122025Q1-p1-worst-crops.png)
- [2307 p1 heatmap](2307-sample-p1-diff-heatmap.png) / [2307 p1 crops](2307-sample-p1-worst-crops.png)

## PostScript hard-margin rerun at f0d5ba1b

Only the Microsoft PS Class Driver FILE: lane was rerun for 0605, 2551Q and 2307. All jobs completed at 600×600 dpi. The driver reported a 4958×7017 device-pixel page, 300 px hard-margin offsets and a 4358×6417 printable area. Every placement used scale 0.8785109528289208, size 4358×6157 device px, and printable-origin offset `(0,130)`, which centres the scaled page on the physical page.

Ghostscript renders at 150 dpi were compared with a same-scale centred rendering of the WebView2 baseline. Observed content boxes matched the predicted boxes within 0–1 px at the top/left and within 2–4 px at the bottom/right:

| page | predicted content box | observed content box |
|---|---|---|
| 0605 p1 | (148,155)-(1063,1532) | (148,156)-(1062,1533) |
| 2551Q p1 | (163,161)-(1082,1592) | (164,161)-(1078,1594) |
| 2551Q p2 | (163,187)-(1082,594) | (164,188)-(1078,594) |
| 2307 p1 | (156,152)-(1092,1532) | (156,153)-(1089,1535) |

No top clipping remains in these renders. See [hard-margin before/after](hard-margin-before-after.png).
