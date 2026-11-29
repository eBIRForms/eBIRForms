driver: gpui-agent-cli 0.5.0

# PR 674 iPhone amount-caret diagnosis

Diagnosis only: no product or kit code was edited, merged or pushed.

## Exact sides

- BEFORE green control: app `608d51bfe19336607e4469a70df2a3c7b1f07436`, sibling nsh `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`, CLI `nsh 0.6.1 (8c78cfd)`; no separate iOS runtime stamp exposed.
- AFTER red case: app `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4`, sibling nsh `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`, CLI `nsh 0.6.1 (c47f05e)`; no separate iOS runtime stamp exposed.

## Reproduction

iPhone 17 Pro simulator, iOS 26.5, light appearance, scratch database and demo values only. The amount recipe pastes `500.` into form 2551Q item 16, then types `25` as the software keyboard does.

Green BEFORE readback: `500.25`; the later second amount/blur case read `1234.56` then `1,234.56`.

Red AFTER readback: `52500.` reproducibly in two consecutive full runs. `after/amount-after-paste.png` shows the paste itself correct (`500.`, caret after it). `after/amount-after-type.png` is after typing `25` and shows `52500.`. The videos beside them are the same flows.

A split-digit diagnostic recipe (`recipes/674-amount-caret-split-phone.json`) was prepared to assert after `2` and again after `5`; its fresh run output is under `diagnostic-run/` when present. In this publication the split run reached the form but stopped before typing because the copied recipe still declared unused suite params; the original two consecutive red runs remain the evidence.

## Source diagnosis

`analysis/nsh-input-history.txt` lists the input/caret commits in the exact pin range. The only shared input-machine changes affecting iOS are `bf52b6fe7` and its public-shape follow-through `9cc550366`: counted selection writes (`SetSelection` / hidden `SetSelectionAt`) and iOS dropping a selection write when its count is older than the native input count. The amount control is `noLiveFormat`; while focused it does not intentionally format or move the caret except through controlled text/selection synchronization. The failure shape is consistent with this synchronization path: the paste is correct, then typed digits are inserted as if the caret were after the first digit of `500.`, yielding `52500.`.

`c47f05efb` itself changes only headless testing and Windows input; it is not the direct iOS execution path. `6f2afaa8e` is OTP/desktop-menu work and does not change iOS platform input. Therefore the responsible range narrows to the shared counted-selection/input synchronization introduced by `bf52b6fe7` and carried in final form by `9cc550366`, with the exact faulty ordering still inside that path.

## Pin-bump verdict

No pin-bump candidate exists. `origin/buwiz-next` was still `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` when inspected. `97db81be5494cfb1c63a67f3c1a6bacaf4c6b7f4` is not a descendant of `c47f05ef` (merge-base `07313d52f622e5f5d18ab244a42532d8c6b82b8f`) and lacks later buwiz-next commits, so it cannot be used as the next pin. No later upstream commit clearly fixes this iPhone regression.

## Files

- `before/amount-after-paste.png`, `before/amount-after-type.png`, `before/amount-recording.mp4`: green control.
- `after/amount-after-paste.png`, `after/amount-after-type.png`, `after/amount-recording.mp4`: red pin-move case.
- `recipes/`: split-digit diagnostic recipes.
- `diagnostic-run/`: output of the split-digit run when the run completed before publication.
- `analysis/nsh-input-history.txt`: commit-range inspection notes.
