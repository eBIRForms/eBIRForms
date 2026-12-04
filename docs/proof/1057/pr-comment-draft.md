Recorded macOS gpui-agent proof for `1044-server-ending-save` on the #1057 branch.

Result: **14/14 passing**. The pending amount `1234567.895` stayed in its focused box through the server-side session end, the account gate appeared without another click, the mock relay count stayed 0, sign-in again succeeded, and the room readback showed `1,234,567.90`.

![short recorded proof GIF](1044-server-ending-save-short.gif)

| moment | before (`docs/proof/1044`) | after (`docs/proof/1057/after`) |
|---|---|---|
| pending amount | ![pending before](../1044/pending-before.png) | ![pending after](after/09-type-pending-amount/006-s6.png) |
| gate after server-side end | ![gate before](../1044/gate-after.png) | ![gate after](after/11-gate-over-form/001-s1.png) |
| readback | ![readback before](../1044/readback-after.png) | ![readback after](after/14-readback-saved-amount/005-s5.png) |

The newly recorded run's corresponding after screenshots are byte-identical to the after screenshots above.

Full recording: [1044-server-ending-save-visible.mp4](1044-server-ending-save-visible.mp4) (to be uploaded on `proof-media/<PR number>`; never merged).

<details>
<summary>Run details</summary>

- Report: `docs/proof/1057/recorded/report.md`
- Run log: `docs/proof/1057/recorded/run.log`
- MP4: 45.433 s, 3.5 MB, SHA256 `48465c74c506c8ef4f2346fb7e8e3e6eed1167d90006638c0a00fc4db40cc72c`
- GIF: 12 s, 977K, SHA256 `634068fb34d1f9a1fec32aa069efa837b22f8db754badd6ca50d4c0fb8eb8caa`
- Safety: loopback mock account `127.0.0.1:3008`, loopback mock relay, relay count unchanged at 0; `BIR_AUTH_BYPASS` unset; `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1` set.

Recording caveat: an already-open iPhone Simulator window overlaps part of the desktop in portions of the MP4/GIF. The macOS app and proof states remain visible, and the gpui-agent screenshots above are clean authoritative captures.

</details>
