# Redrive pre3 99b37820

Exact checkout `99b378203571fff76b1f8e7a7f4c7754ff3678a2`, tree `37686ebc65b29edadfe61c8c4578bd504a25d326`; warm target `target-1070afterc139`; gpui-agent, loopback mock accounts, no auth-bypass override, dry-run/no-send, scratch data/devices. These are comparison captures, not replacement public evidence except where a difference is noted.

## Runtime rows

1. macOS Add owner-PIN-first: passed. First hit `owner-lock-pin`; correct PIN reached `migration-offer`; Add reached `frame`/Home; Home semantic listing had `home-tp-000123453`, `home-tp-111111114`, and `home-tp-123456788`.
2. iPhone Add owner-PIN-first: passed. Same hits and all three Home taxpayers.
3. macOS real display sleep: passed. After wake `owner-lock-pin`; correct PIN returned to `migration-offer`.
4. macOS Lock key: passed. Cmd+L produced `owner-lock-pin`; correct PIN returned to `migration-offer`.
5. macOS help-desk room with older file: passed. First hit `owner-lock-page`; correct PIN reached `migration-offer`; Add hit `frame` directly. No `sign-in`/`auth-card` appeared after Add. Home/frame listing included client `000123453` and legacy `111111114`/`123456788`; the room remained as help-desk admin without a second sign-in. This matches the conductor's #1079 expectation.

## Picture comparison against approved final 2c88 media

- macOS Add owner-first: same page and wording as the picture
- macOS Add offer: same page and wording as the picture
- macOS Add Home: retake: macos-add-home.png because the redrive shows time-of-day wording `Good afternoon` instead of `Good morning` and still includes the transient `Restored 6 items.` toast
- iPhone Add owner-first: same page and wording as the picture
- iPhone Add offer: same page and wording as the picture
- iPhone Add Home: same page and wording as the picture
- macOS lock owner: same page and wording as the picture
- macOS lock offer: same page and wording as the picture
- macOS lock-key owner: same page and wording as the picture
- macOS lock-key offer: same page and wording as the picture

Hash note: every comparison rated same except macOS Add Home was also byte-identical to the approved PNG. macOS owner/offer and all four lock pictures were byte-identical too. macOS Home was not byte-identical only for the dynamic greeting/toast noted above; the taxpayer rows/page structure were otherwise the same.

## Exact help-desk evidence

- First page IDs: `owner-lock-page`, `owner-lock-pin`; no `migration-offer`, `sign-in`, `auth-card`, `frame`, or `home`.
- After PIN: `migration-offer`, `migration-offer-add`; text `Tax profiles from an older version of eBIRForms were found on this device.` / `Add them to this account`.
- After Add: `frame`, `nav-home`, `home`; no `auth-card` and no `auth-owner-pin-return`.

Harnesses were informal copied evidence harnesses, not formal committed recipes. No control was hidden or bypassed; the help-desk automation limitation from the 2c88 diagnostic did not matter on pre3 because no second sign-in appeared.

## Artifacts

- `macos-rowA-ownerfirst/row-meta.json`
- `ios-rowA-ownerfirst/row-meta.json`
- `macos-rowC-offerlock/row-meta.json`
- `macos-rowD-offerlock/row-meta.json`
- `helpdesk-pre3/row-meta.json`
- `helpdesk-pre3/16-home-after-add.png`
- `matrix.json`
