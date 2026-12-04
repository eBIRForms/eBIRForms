# Linux proof for #524 boxes 1, 2, 3 and 6

Base `62e82f8b` (`origin/test/linux-windows/batch-1040`, main `26455b3b` + #1040), narrow Linux gpui-agent, mock accounts without `BIR_AUTH_BYPASS`; `EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1`.

- Box 1: NOT MET exactly. The unlock page offered old PIN, authenticator, recovery key and Not mine. Three wrong PINs gave `That did not open the older data.` and no wait; the wait appeared only after six wrong PINs as `Too many wrong tries. Try again in 1 minutes.` The wait survived Ctrl+Q and relaunch.
- Box 2: MET. Not mine opened an empty New tax profile room; the legacy file hash was unchanged (`notmine-before.sha256` = `notmine-after.sha256`).
- Box 3 Linux: MET. No computer-login button or password box appeared; the visible support sentence was `If the old lock is not yours or cannot be opened, write to support@buwiz.com.`
- Box 6: MET. Account A saw the claimed legacy fixture; account B on the same device saw an empty room with no legacy unlock page or fixture row.

`linux-proof.mp4` is the single recording. The other files are key frames. Caveat: the stock locked fixture seeded only a PIN; the throwaway scratch fixture was augmented outside the repo with test TOTP/recovery data so those conditional offers could be shown.
