driver: gpui-agent-cli 0.5.0

# Issue #682 amount-box leave verification

Head verified: `ce0dc25212c4469217efcfaddd2dc544ce36307d` (`fix/682-amount-commit-on-leave`). Every app run used the runner's fresh scratch database in the dry-run test environment; the runner verified `database: test` and removed the database.

- macOS real window: `macos/report.md` — amount-open pass, amount-leave pass, amount-click-end known gap. The remaining desktop gap is the gpui-agent-cli 0.5.0 caret-centering limitation; the exact click-at-end behavior is covered headlessly. `macos/macos-window.mp4` is the full-window recording.
- iPhone 17 Pro Simulator: `iphone/report.md` — amount-open pass, amount-leave pass, amount-click-end pass. One recording per recipe is under the recipe folders.

The amount-leave recipe covers slow typing, burst typing, leaving by another box, Check while focused, and the refused 20-digit amount. The click-at-end recipe covers the driver-representable end-caret case.
