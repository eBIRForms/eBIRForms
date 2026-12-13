# Windows canvas e2e proof for PR #1282

Tested commit `cf3f5b5330857d1a42fad1bdcd38977471c7eb94` on Windows with gpui-agent recipes. These are proof artifacts only; the lane branch was not modified.

## Recording

- [2307 canvas print preview recording](lane-e-2307-canvas-proof.mp4) — trimmed to the segment where the recipe-driven preview is visible, including the scrolled sheet position.

## Passing canvas sheet captures

- [1702RT fit](1702rt-fit.png)
- [1702RT page 4 bottom](1702rt-page4-bottom.png)
- [1702EX fit](1702ex-fit.png)
- [1702EX page 3 bottom](1702ex-page3-bottom.png)
- [2307 fit](2307-fit.png)
- [2307 bottom](2307-bottom.png)
- [2551Q fit](2551q-fit.png)

## Form-guide failure captures

- [1702RT guide failure](1702rt-guide-failure.png)
- [1702EX guide failure](1702ex-guide-failure.png)

Both dedicated 1702 guide recipes failed at `lit-amend`: `wait_until timed out: node fp-highlight-0:2 not found`.
