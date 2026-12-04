# #524 box 9: owner-lock attack row at `95b63598`

Exact app build: `95b6359801be0a72d1c0dbe1475682dbdb9248bb` (`origin/rehearse/524-box9-add` at the time).
macOS, gpui-agent, mock loopback account, no sign-in bypass, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`.
The found-older-data fixture was generated with `--locked`; its old PIN was the invented test PIN `1357`.

## Driven owner-lock attack row

The suite signed in, created the account taxpayer, planted the locked legacy file before relaunch, relaunched into the same scratch device, and proved:

* `owner-lock-page` comes first: `owner-lock-first.png`
* `migration-offer` does not exist
* `legacy-unlock` (the old-file PIN page) does not exist
* `frame` does not exist: `owner-lock-frame-hidden.png`

The hold step ends with `connection closed` in `report.md` only because the external attack script deliberately shut the app down after its direct invocations; the owner-lock assertions had already passed and the screenshots were captured.

## Direct gpui-agent attempts while the owner lock was up

The attack script connected to the data plane (`127.0.0.1:17422`) and attempted, in order:

* `hello`
* `invoke app.info`
* `invoke nav.go` toward Settings
* `invoke migration_offer_add`
* `invoke migration_offer_answer` with `answer=add`
* `invoke legacy_unlock_try` with `kind=pin` and the right old PIN `1357`

Every non-shutdown request was refused before host dispatch with `Sign in to Buwiz before using eBIRForms.` (`delivery_uncertain` or a pre-dispatch handshake refusal). Shutdown, the explicit dataless operation, succeeded. See `direct-agent-invokes.txt`.

Important boundary: `migration_offer_add` is not a gpui-agent high-level invoke on this build (the actual TSX door is `migration_offer_answer("add")`), and the outer agent lock refuses requests before any migration or legacy-unlock verb can execute. Therefore the driven external agent route cannot reach the inner product guard or emit its exact inner warning. That is a stronger outer refusal, not evidence that the inner warning fired. `app.log` contains no TIN or name for these attempts and no migration/legacy claim line at all.

## In-process locked-file proof on exact `95b63598`

`in-process-lock-gate-tests.txt` records both focused tests passing:

* `room_session::tests::a_locked_offer_waits_for_the_owner_unlock_before_its_legacy_pin`
* `room_session::tests::an_unlocked_offer_waits_for_the_owner_unlock_then_adds`

The locked-file test is the closest exact proof of the locked attack row: while the owner lock is up, migration state is hidden; the correct legacy PIN is refused as owner-gated; the legacy file remains; the failure count is unchanged; after the owner proof, migration state returns and the same PIN succeeds. It exercises the inner Rust door directly rather than the externally exposed gpui-agent surface.

The inner locked-offer guard in exact `95b63598` is the warning line `locked older data offer refused before the owner room unlock`; the unlocked-offer Add guard is `older data add refused before the owner room unlock`. Neither can be produced through the real external gpui-agent route because the outer lock refuses the request first.
