# Independent real-mshta capture set B

These `<stem>.mshta.xml` files are independent pre-encryption plaintext
captures produced by the official Offline eBIRForms Package v7.9.6.2.1 in
real 32-bit Windows `mshta.exe` 11.00.20348.1 on Windows Server 2022 build
20348.5622. Captured on 2026-12-01 with fictitious taxpayer data only.

## Method

Each fixture was driven in a scratch copy of the official runtime using the
PR #819 capture-driver protocol and that fixture's `.steps.json` inputs. The
driver fired the form's own keyup/change/blur/click handlers, drove radios by
`checked` plus click/change events, recorded dialogs, required the official
`Validation successful` dialog, then copied the exact plaintext staged before
`Encrypt.exe` encryption. Copies are LF-normalized for repository storage;
comparison is positional records, not raw bytes.

Network access was blocked before any capture mshta started by enabled
Windows Firewall outbound-block rules:

- `DEVIN-MSHTA-OUTBOUND-BLOCK-X64`
- `DEVIN-MSHTA-OUTBOUND-BLOCK-X86`

The block was proved by an mshta HTTP probe that failed with status 12029.
Inside the copy, the upload helper and HTTP objects were logged no-ops. No
online submit or validate step was driven; nothing was sent to the BIR or any
relay.

## Clean captures in this directory

- `1601FQ-2025Q2`
- `1604C-2025`
- `1606-06152025_T123456`
- `1700-2025-others`
- `1701-122025-joint`
- `1701-122025`
- `1702Q-2025Q2`
- `1706-03152025_T123456`
- `2000-062025`
- `2200A-03142025`
- `2200M-03132025`
- `2200M-03142025`
- `2200P-03132025`
- `2200P-03142025`
- `2200T-03142025`

## Required fixtures without a clean capture

- `1702RT-122025-more`: the official page stuck after the initial calendar-radio click; no capture result in three attempts
- `1702RT-122025`: validation/save was reached in attempt 3, but the official page raised repeated Out-of-stack-space script errors, so it is not a clean capture
