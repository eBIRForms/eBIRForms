# Help-desk admin after claim — iPhone and iPad proof

Tree `5efbd4e3f19c6dac97f4835ef2150057d77b6ffc` (`ab8ad65bf` fix), gpui-agent, mock accounts, no auth bypass.

## iPhone

| step | page | sentence | verdict |
|---|---|---|---|
| 1 upgrade, kill, relaunch | owner PIN page, then Home | `1357` opens Home as admin; no Sign in page. Admin PIN/Security and New tax profile evidence captured. PASS 3/3 (upgrade runs 1,2,3; final full run `iphone-upgrade-4`) | PASS |
| 2 client handoff | Sign in, client Home, owner PIN return | client `423456788/5000` saw only `423456788`; non-own `123456788` absent; `000-000-000/1357` refused `Wrong TIN or PIN. Try again.`; owner `1357` returned Home | PASS |
| 3 Face ID | lock page, Face ID, Home | `lock-biometric` appeared; matching Face opened Home as admin | PASS |
| 4 fresh help-desk control | owner PIN page, Sign in, client Home | relaunch and row 2 behaved the same | PASS 12/12 |

Row 1 recording: [iphone-row1.mp4](iphone-row1.mp4). Full evidence: `iphone-upgrade-4/`, `iphone-fresh/`.

## iPad

| step | page | sentence | verdict |
|---|---|---|---|
| 1 upgrade, kill, relaunch | owner PIN page, then Home | `1357` opens Home as admin; no Sign in page. PASS 3/3 (`ipad-upgrade-3`, `ipad-row1-2`, `ipad-row1-3`) | PASS |
| 2 client handoff | Sign in, client Home, owner PIN return | client `423456788/5000` saw only its own taxpayer; `000-000-000/1357` refused; owner returned Home | PASS |
| 3 Face ID | lock page, Face ID, Home | matching Face opened Home as admin | PASS |
| 4 fresh help-desk control | owner PIN page, Sign in, client Home | relaunch and row 2 behaved the same | PASS 12/12 |

Row 1 recording: [ipad-row1.mp4](ipad-row1.mp4). Full evidence: `ipad-upgrade-3/`, `ipad-fresh/`.

Fixture note: the planted locked fixture itself contains `111111114` and `123456788` (`123456788` PIN `2222`), not the requested client `423456788/5000`. After the admin proof the recipe seeded exactly `423456788/5000` through the data plane, then proved its scope against the pre-existing non-own `123456788`.
