# Buwiz account

Settings → Account signs this computer in to the Buwiz account server
([buwiz-com](https://github.com/buwiz-com/buwiz-com)). It is separate
from the PIN that unlocks a taxpayer on this computer. Preparing and filing
returns does not wait on the server. With `EBIR_TEST_ENV=1` and
`BIR_SFTP_DRY_RUN=1` the app never contacts BIR.

## Server address

The person using the app never types the server address. Settings → Account
shows the API origin and does not edit it. An older `buwiz_server_url`
setting is deleted on startup and is not read.

The address is an origin, with no path, query, or password. Precedence, for
the API and for the account site separately:

1. The process environment: `BUWIZ_SERVER_URL` for the API,
   `BUWIZ_ACCOUNT_URL` for the browser pages. For a dev or test run.
2. The same names compiled into the binary (`option_env!` at build time).
   Neither value is a secret.
3. The build's own default:
   - Release: API `https://api.buwiz.com`, account pages
     `https://account.buwiz.com`.
   - Debug: both `http://localhost:3008`.

Signing in and every token call go to the API origin. The account origin is
for the pages the app opens in the browser. A different address from a saved
session drops that session.

## Sign in

The app signs in by itself with an email address and a six-digit code, as
the public client `buwiz-desktop` (`crates/bir-core/src/email_sign_in.rs`).
There is no password.

1. `POST /auth/email/start` with the address. The app makes a secret for the
   request and sends only its hash.
2. The server mails a six-digit code and answers how long it works
   (`expires_in`) and when a new one can be asked for (`resend_after`).
   `POST /auth/email/resend` asks for a new one; only the newest code works.
   The code page says both. Half a minute after a code was sent, and with
   nothing typed, it also says where the mail may be.
3. `POST /auth/email/verify` with the code, the request's id and the secret
   returns the tokens.
4. `GET /me` records the email.
5. Later, `POST /oauth/token` with `grant_type=refresh_token` renews the
   access token. `invalid_grant` signs out. A network failure keeps the
   tokens and shows the account as offline.

The device keeps the request until its code is accepted, so the app opens on
the code page after a restart. When the code ran out while the app was closed,
within the last day, the app opens on the email page with the address filled
in and says so, once. A sign-out and a change of server forget the request.

The request body is also sent in `x-buwiz-request-body` (`b64`), which is
how the account server reads small posts on the current Spin host.

`bir-mcp login` uses the server's device flow instead: `POST
/auth/device/start`, approval on the account pages in the browser, then
`POST /auth/device/poll` until the tokens come.

Sign out deletes the local copy first, then calls `POST /api/auth/logout`
with the old access token in the background. Its answer is ignored, so an
unreachable server never keeps the session on this device.

## Local mock account server

Run `just mock-account` in a separate terminal before the NSH app. Debug builds
already use `http://localhost:3008`; no URL override is needed. For an
installed release build, set both `BUWIZ_SERVER_URL` and `BUWIZ_ACCOUNT_URL`
to `http://localhost:3008` in the app's environment before launching it.
Setting only `BUWIZ_ACCOUNT_URL` points the browser at the mock, but the app
still signs in against the production API.

All accounts, device codes and tokens live in memory and disappear when the
server stops. Use only development emails. This is not the real account
server and must never be exposed publicly.

In the app, choose Continue with email, type any development address, then the
six-digit code the server prints in its terminal. The server logs requests and
codes to stdout, not tokens. `bir-mcp login` opens its device page in the
browser: continue with the prefilled `dev@buwiz.local`, then Approve the
device; Deny exercises the refusal path. `just mock-account --auto-approve`
skips that approval for headless runs. Refresh tokens rotate and sign-out
revokes the grant.

`--bind IP` / `MOCK_ACCOUNT_HOST` and `--port N` / `MOCK_ACCOUNT_PORT` change
the default `127.0.0.1:3008`. Flags override the environment. `0.0.0.0` is
allowed only for isolated development networks; it permits unauthenticated
development sign-in from other machines. Prefer loopback and port forwarding.

- Android: `adb reverse tcp:3008 tcp:3008` before launch (also for the browser).
- iOS Simulator: shares the host's localhost; no forwarding is needed.
- Linux NSH Docker sidecar: use `--network host` so localhost reaches the host.

The real `buwiz-com` server uses passwordless **email-code** sign-in and requires
PostgreSQL, `DATABASE_URL` and `DOCUMENT_KEY`; see its `docs/development.md`.
It has no in-memory mock mode. The local mock does not implement TIN claims,
licensing, agent filing pickup or the submission relay; keep using `mock-bir`
and `mock-relay` for filing tests.

## Where the tokens live

The refresh token is not shown in Settings and is not written to the page.

- OS keychain, service `com.buwiz.bir`, account `desktop-refresh`.
- Always also a mode-0600 file `buwiz-cloud-account.json` next to the
  database. `BUWIZ_CLOUD_ACCOUNT_FILE` overrides that path. The file exists
  because a keyring build without a real backend can report success and then
  forget the secret when the process exits.

`bir-mcp` on stdio reads this same account for its tool gate and refreshes
it in place. `bir-mcp login` runs the device flow and writes this store. It
does not keep a second keychain. `BUWIZ_ACCESS_TOKEN` still selects an agent
token instead of this account.

`bir-mcp --http` does not read this account. It is an OAuth protected
resource. `GET /.well-known/oauth-protected-resource` names the account
origin as the authorization server (`https://account.buwiz.com` in a release
build, `http://localhost:3008` in a debug build, with the same
`BUWIZ_ACCOUNT_URL` / `BUWIZ_SERVER_URL` / `option_env!` precedence). A
request without a bearer token for that MCP URL gets 401 and
`WWW-Authenticate: Bearer resource_metadata=…`. The token is checked at the
authorization server's introspection endpoint, and a token minted for
another resource is refused. A tool still runs only when that account can
see a taxpayer profile with a working pass.

## Offline

Local taxpayer setup, drafts, and dry-run filing do not call these functions.
After the first successful sign-in, an unreachable server leaves the session
in place and the app stays open. The gate returns only when the person signs
out, or when the server is reachable and says the refresh token is revoked
or invalid.
