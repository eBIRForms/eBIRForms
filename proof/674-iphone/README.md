driver: gpui-agent-cli 0.5.0

# PR #674 iPhone BEFORE/AFTER proof

Device: iPhone 17 Pro simulator, iOS 26.5, light appearance. Every run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; scratch databases only; no Queue, Send or Submit was pressed. `cargo --version` was `cargo 1.99.0 (5f94df478 2026-08-27)`; `RUSTC_WRAPPER` was empty. No separate iOS runtime stamp is exposed beyond the sibling-kit build stamped in each `app.log`.

## Builds

| side | app sha | sibling nsh sha | nsh CLI | iOS runtime stamp |
|---|---|---|---|---|
| BEFORE | `608d51bfe19336607e4469a70df2a3c7b1f07436` | `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf` | `nsh 0.6.1 (8c78cfd)` | no separate stamp exposed; host built from sibling |
| AFTER | `e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4` | `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` | `nsh 0.6.1 (c47f05e)` | no separate stamp exposed; host built from sibling |

## Recipes

Suite `agent-recipes/e2e/674-iphone.json`, validated by `gpui-agent-cli 0.5.0` with 7 recipes and 0 problems. It uses `setup-start.wants`, `674-signup-caret-phone.json`, `674-tax-year-phone.wants`, `674-open-2551q-phone.wants`, `674-amount-caret-phone.json`, `674-back-home-phone.wants`, and `navigate-phone.wants`. The suite never uses simctl input; `recordVideo` is observation only.

`amount-caret` is intentionally non-blocking in the suite so a caret/value failure does not suppress the later layout screenshots. No step is marked `known_gap`.

## Results

BEFORE: 7/7 recipes passed. Signup paste/type ended exactly `1 TEST ST`; amount paste/type ended exactly `500.25` in txt16 and `1234.56` in txt15, then txt15 blurred/formatted to `1,234.56`.

AFTER: 6/7 recipes passed. Signup paste/type also ended exactly `1 TEST ST`. Amount paste/type failed reproducibly in two consecutive runs: after pasting `500.` and typing `25`, txt16 read `52500.` instead of `500.25` (`after/05-amount-caret/failure.png`, receipt and recording). The recipe stopped at that assertion, so txt15 was not reached in AFTER.

## Layout comparison

Exact RGB comparison of the matching screenshots after cropping the status-bar time/antenna area:

| screen | result |
|---|---|
| first-run setup | identical, 0.000% differing pixels |
| signup paste, typed and saved states | identical, 0.000% |
| taxpayer Forms tab | identical, 0.000% |
| Home after the form | identical, 0.000% |
| Library | identical, 0.000% |
| Filings | identical, 0.000% |
| Calendar | identical, 0.000% |
| final Home tab | identical, 0.000% |
| initial 2551Q form | 6.649% differing pixels, bbox x16-1192 y361-554; this is the transient “2026 forms updated” toast/title area in BEFORE, not evidence of a persistent Taffy layout shift |
| amount paste/typed screens | 0.012% / 0.133% differing pixels, concentrated in the amount-field text/value region caused by the AFTER caret result |

No persistent pixel-level layout shift was shown on the compared stable screens.

## Files

`before/` and `after/` each contain `app.log`, `run.log`, `report.md`, `report.json`, and one folder per recipe. Each recipe folder has its own `recording.mp4`; PNG names correspond to recipe steps. In particular:

- `01-setup-start/001-s1.png`: first-run setup screen.
- `02-signup-caret/009-s8b.png` through `011-s8d.png`: paste/type caret proof in the registered-address text field; `029-s21.png` is the saved taxpayer state.
- `03-tax-year/017-s17.png`: taxpayer Forms tab after 2551Q was added.
- `04-open-2551q/005-s5.png`: initial 2551Q form screen.
- `05-amount-caret/*.png`, `receipt.json`, `recording.mp4`: amount paste/type flow. BEFORE reaches the final formatted assertion; AFTER fails at the txt16 exact-value assertion.
- `06-back-home/004-s4.png`: Home after leaving the form.
- `07-navigate/002-s2.png`, `004-s4.png`, `006-s6.png`, `008-s8.png`: Library, Filings, Calendar and final Home.
