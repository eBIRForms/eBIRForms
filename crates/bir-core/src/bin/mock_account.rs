//! In-memory account server for local development; never expose it publicly.

use bir_core::mock_account::{MockAccount, MockOptions, TinState};
use std::net::{IpAddr, SocketAddr};
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "mock_account: local development accounts (no passwords, no persistence)
  --bind IP            listening IP (MOCK_ACCOUNT_HOST, default 127.0.0.1; allows 0.0.0.0)
  --port N             listening port (MOCK_ACCOUNT_PORT, default 3008)
  --auto-approve       approve device codes immediately as dev@buwiz.local
  --approve-added-tins approve a TIN added through the app at once, as if staff approved it,
                       unless another account already holds it approved or paused
  --code DIGITS        the first email sign-in code; each later one (a new request or a Resend) counts up (default 246810)
  --random-codes       a new random code each time instead
  --code-ttl SECONDS   how long a code works (default 300)
  --resend-wait SECONDS  how long until Resend is allowed (default: the code's life)
  --wrong-codes        every code is wrong (to see the wrong-code answer)
  --expired-codes      every code has expired when it is checked
  --no-email           the email sign-in is not offered (404): the app uses the browser
  --ban EMAIL          that address's account is banned (repeatable)
  --practice EMAIL     that address's account is the app-store review practice account (repeatable)
  --seed-tin EMAIL TIN NAME  start with this invented TIN approved on EMAIL's account (repeatable)
  --seed-tin-as STATE EMAIL TIN NAME  the same, but unverified, pending, needs-fix or paused (repeatable)
  --tin-mail off|test|staff|on  who the TIN's Buwiz address shows for, and Mail (default off; test: Mail for
                       practice accounts alone)
  --copy off|on|waiting      the copy state eligible rows carry (default off)
  --staff EMAIL              that address's account holds a staff role (repeatable)
  --share EMAIL ROOT BRANCH ROLE EMAIL  a live TIN share (owner root branch file|view grantee)
  --mail               the server has Mail (default: a server from before it, 404)
  --lend-mail EMAIL ROOT BRANCH EMAIL  the owner lets the grantee read that TIN's mail (repeatable)
  --mail-demo EMAIL    made-up boxes and letters on EMAIL's account, with --mail and --tin-mail on
  --html               the email sign-in answers a challenge page (HTML), as a rule in front of a server can
  --html-429           the email sign-in answers the outer rate limit's HTML 429
  --busy-verify        the code check answers 503 busy (the server's waiting places are full)
  --network-starts N   start and resend calls one network may make in an hour (default 40)
  --network-verifies N code checks one network may make in an hour (default 60)
  --state DIR          keep accounts, sessions, grants, devices and TIN claims in DIR/state.json
                       across restarts, so a later run signs in as the same user and a live
                       session's tokens still answer. Refused without EBIR_TEST_ENV=1 and
                       refused on any listening IP that is not loopback.
  -h, --help           this text
Never expose this server publicly or use real credentials.";

fn seconds(text: Option<String>, flag: &str) -> Result<Duration, String> {
    text.ok_or(format!("{flag} needs a number of seconds"))?
        .parse::<u64>()
        .map(Duration::from_secs)
        .map_err(|_| format!("{flag} needs a number of seconds"))
}

fn count(text: Option<String>, flag: &str) -> Result<usize, String> {
    text.and_then(|t| t.parse::<usize>().ok())
        .ok_or(format!("{flag} needs a number"))
}

fn args() -> Result<Option<(SocketAddr, MockOptions)>, String> {
    let mut host =
        bir_core::test_env::var("MOCK_ACCOUNT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mut port = bir_core::test_env::var("MOCK_ACCOUNT_PORT").unwrap_or_else(|_| "3008".into());
    let mut options = MockOptions::default();
    let mut resend_wait = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" => host = args.next().ok_or("--bind needs an IP")?,
            "--port" => port = args.next().ok_or("--port needs a number")?,
            "--auto-approve" => options.auto_approve = true,
            "--approve-added-tins" => options.approve_added_tins = true,
            "--code" => {
                let code = args.next().ok_or("--code needs six digits")?;
                if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
                    return Err("--code needs six digits".into());
                }
                options.code = Some(code);
            }
            "--random-codes" => options.code = None,
            "--code-ttl" => options.code_ttl = seconds(args.next(), "--code-ttl")?,
            "--resend-wait" => resend_wait = Some(seconds(args.next(), "--resend-wait")?),
            "--wrong-codes" => options.wrong_codes = true,
            "--expired-codes" => options.expired_codes = true,
            "--no-email" => options.no_email = true,
            "--ban" => options
                .banned
                .push(args.next().ok_or("--ban needs an email")?),
            "--practice" => options
                .practice
                .push(args.next().ok_or("--practice needs an email")?),
            "--seed-tin" => {
                let email = args.next().ok_or("--seed-tin needs an email")?;
                let tin = args.next().ok_or("--seed-tin needs a TIN")?;
                let name = args.next().ok_or("--seed-tin needs a registered name")?;
                options
                    .seed_tins
                    .push((email, tin, name, TinState::Approved));
            }
            "--seed-tin-as" => {
                let mut next = || {
                    args.next()
                        .ok_or("--seed-tin-as needs a state, an email, a TIN and a registered name")
                };
                let state = match next()?.as_str() {
                    "unverified" => TinState::Unverified,
                    "pending" => TinState::Pending,
                    "paused" => TinState::Paused,
                    "needs-fix" => TinState::NeedsFix {
                        reasons: vec![(
                            "blurry".into(),
                            "The photo is too blurry to read. Retake it in daylight.".into(),
                        )],
                        note: None,
                    },
                    other => return Err(format!("--seed-tin-as: unknown state {other}")),
                };
                options.seed_tins.push((next()?, next()?, next()?, state));
            }
            "--html" => options.html = true,
            "--html-429" => options.html_429 = true,
            "--busy-verify" => options.busy_verify = true,
            "--network-starts" => {
                options.start_per_network = count(args.next(), "--network-starts")?
            }
            "--network-verifies" => {
                options.verify_per_network = count(args.next(), "--network-verifies")?
            }
            "--tin-mail" => {
                let raw = args
                    .next()
                    .ok_or("--tin-mail needs off, test, staff or on")?;
                options.tin_mail = match raw.as_str() {
                    "off" => bir_core::mock_account::TinMail::Off,
                    "test" => bir_core::mock_account::TinMail::Test,
                    "staff" => bir_core::mock_account::TinMail::Staff,
                    "on" => bir_core::mock_account::TinMail::On,
                    other => return Err(format!("--tin-mail: unknown setting {other}")),
                };
            }
            "--copy" => {
                let raw = args.next().ok_or("--copy needs off, on or waiting")?;
                options.copy = match raw.as_str() {
                    "off" => bir_core::mock_account::ConfirmationCopy::Off,
                    "on" => bir_core::mock_account::ConfirmationCopy::On,
                    "waiting" => bir_core::mock_account::ConfirmationCopy::Waiting,
                    other => return Err(format!("--copy: unknown setting {other}")),
                };
            }
            "--mail" => options.mail = true,
            "--lend-mail" => {
                let mut next = || {
                    args.next()
                        .ok_or("--lend-mail needs owner root branch grantee")
                };
                options.lend_mail.push((next()?, next()?, next()?, next()?));
            }
            "--mail-demo" => {
                options.mail_demo = Some(args.next().ok_or("--mail-demo needs an email")?);
                options.mail = true;
                options.tin_mail = bir_core::mock_account::TinMail::On;
            }
            "--staff" => options
                .staff
                .push(args.next().ok_or("--staff needs an email")?),
            "--share" => {
                let owner = args
                    .next()
                    .ok_or("--share needs owner root branch role grantee")?;
                let root = args
                    .next()
                    .ok_or("--share needs owner root branch role grantee")?;
                let branch = args
                    .next()
                    .ok_or("--share needs owner root branch role grantee")?;
                let role = args
                    .next()
                    .ok_or("--share needs owner root branch role grantee")?;
                let grantee = args
                    .next()
                    .ok_or("--share needs owner root branch role grantee")?;
                options
                    .seed_shares
                    .push((owner, root, branch, role, grantee));
            }
            "--state" => {
                let dir = args.next().ok_or("--state needs a directory")?;
                options.state_dir = Some(dir.into());
            }
            "-h" | "--help" => return Ok(None),
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    options.resend_wait = resend_wait.unwrap_or(options.code_ttl);
    let host: IpAddr = host.parse().map_err(|_| "invalid listening IP")?;
    let port: u16 = port.parse().map_err(|_| "invalid listening port")?;
    if options.state_dir.is_some() {
        if std::env::var("EBIR_TEST_ENV").ok().as_deref() != Some("1") {
            return Err("--state is a test-build seam: set EBIR_TEST_ENV=1".into());
        }
        if !host.is_loopback() {
            return Err("--state is loopback only: bind 127.0.0.1 or ::1".into());
        }
    }
    Ok(Some((SocketAddr::new(host, port), options)))
}

#[tokio::main]
async fn main() -> ExitCode {
    let (addr, options) = match args() {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!(
                "{}\n{USAGE}",
                bir_core::logging::redact_secrets(&error.to_string())
            );
            return ExitCode::FAILURE;
        }
    };
    let summary = format!(
        "auto-approve: {}, email sign-in: {}, code: {}, code life: {}s, resend after: {}s",
        options.auto_approve,
        if options.no_email { "off (404)" } else { "on" },
        options
            .code
            .as_deref()
            .map_or("random".to_owned(), |first| format!(
                "{first} and up, one per request"
            )),
        options.code_ttl.as_secs(),
        options.resend_wait.as_secs()
    );
    let server = match MockAccount::start_with(addr, options).await {
        Ok(server) => server,
        Err(error) => {
            eprintln!(
                "mock_account: {}",
                bir_core::logging::redact_secrets(&error.to_string())
            );
            return ExitCode::FAILURE;
        }
    };
    println!("[mock-account] listening on {} ({summary})", server.url());
    println!(
        "[mock-account] each email sign-in code is printed below as it is sent (\"sign-in code for <email>: <code>\")"
    );
    println!("[mock-account] DEVELOPMENT ONLY: no passwords; all state disappears on exit");
    let _ = tokio::signal::ctrl_c().await;
    ExitCode::SUCCESS
}
