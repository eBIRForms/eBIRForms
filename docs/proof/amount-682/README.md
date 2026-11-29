driver: gpui-agent-cli 0.5.0

# Issue #682 amount-box leave verification

Head verified: `ce0dc25212c4469217efcfaddd2dc544ce36307d` (`fix/682-amount-commit-on-leave`). Every app run used the runner's fresh scratch database in the dry-run test environment; the runner verified `database: test` and removed the database.

- macOS real window: `macos/report.md` — amount-open pass, amount-leave pass, amount-click-end known gap. The remaining desktop gap is the gpui-agent-cli 0.5.0 caret-centering limitation; the exact click-at-end behavior is covered headlessly. `macos/macos-window.mp4` is the full-window recording.
- iPhone 17 Pro Simulator: `iphone/report.md` — amount-open pass, amount-leave pass, amount-click-end pass. One recording per recipe is under the recipe folders.
- iPhone smoke money-boxes proof: `iphone-smoke-money-boxes/report.md` — the paced smoke money-boxes recipe passes after the phone recipe was corrected to open Part II; this run used the data-plane form open plus the same form-page synchronization the smoke open recipe provides.

The amount-leave recipe covers slow typing, burst typing, leaving by another box, Check while focused, and the refused 20-digit amount. The click-at-end recipe covers the driver-representable end-caret case.

## Smoke recipe metadata

The paced phone recipe keeps `needs_feature: software_keyboard`, `needs_host: hexuria/nsh-gpui-agent#11`, and the two `system-keyboard` waits out for these reasons: the corrected recipe opens Part II before using Item 16, so the keyboard waits are no longer its synchronization points; the driver types into the native amount boxes directly once they are visible; and the passing run above proves the recipe without depending on keyboard visibility. The earlier host feature remains useful for keyboard-driven recipes, but requiring it here would exclude a host that can complete this amount recipe without exposing the keyboard. The old gap was therefore closed as a recipe defect, not moved into a host requirement.
