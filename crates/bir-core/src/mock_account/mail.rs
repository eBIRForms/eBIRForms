//! Mail of the mock account server: the boxes of an account's TINs, the letters in them, the mail an owner lends, and
//! the read marks. Off, the mock is a server from before Mail ([`MockOptions::mail`]).

use chrono::{DateTime, FixedOffset};

use super::*;

/// `GET /api/mail/boxes` and `POST /api/mail/read` calls per sign-in in 10 minutes.
const MAIL_CALLS_PER_SIGN_IN: usize = 60;
/// The most letters one `POST /api/mail/read` marks.
const READ_AT_ONCE: usize = 100;
const HEAD_OFFICE: &str = "00000";
const DAY: i64 = 86_400;

/// A TIN row whose letters an account reads: its own, or one whose owner lends it the mail.
#[derive(Clone, Copy)]
struct Readable<'a> {
    /// The row the letters are kept under.
    holder: &'a Claim,
    /// The reader's own row of that TIN and branch.
    row: &'a Claim,
    /// Since when the mail is lent. Letters from before count as read.
    lent_since: Option<i64>,
}

impl Readable<'_> {
    fn access(&self) -> &'static str {
        if self.lent_since.is_some() {
            "lent"
        } else {
            "own"
        }
    }
}

pub(super) fn is_test_tin(root: &str) -> bool {
    TEST_ROOTS.contains(&root)
}

/// Whether the account is shown Mail at all.
fn is_on(state: &State, email: &str) -> bool {
    !is_banned(state, email)
        && match state.options.tin_mail {
            TinMail::Off => false,
            TinMail::Test => is_practice(state, email),
            TinMail::Staff => is_practice(state, email) || tin_mail_sees(state, email),
            TinMail::On => true,
        }
}

fn readable<'a>(state: &'a State, account: &str, email: &str) -> Vec<Readable<'a>> {
    if !is_on(state, email) {
        return Vec::new();
    }
    let practice = is_practice(state, email);
    let verified = |claim: &&Claim| matches!(claim.state, TinState::Approved | TinState::Paused);
    let has_box = |claim: &&Claim| {
        if is_test_tin(&claim.root) {
            // The mock puts both test TINs on every account, Buwiz on few. One has a box here once it holds a letter.
            state
                .confirmations
                .iter()
                .any(|mail| mail.profile_id == claim.id)
        } else {
            !practice
        }
    };
    let mut rows: Vec<Readable> = state
        .claims
        .iter()
        .filter(|claim| claim.account == account)
        .filter(verified)
        .filter(has_box)
        .map(|claim| Readable {
            holder: claim,
            row: claim,
            lent_since: None,
        })
        .collect();
    for share in &state.shares {
        if share.grantee_account != account || practice || is_test_tin(&share.root) {
            continue;
        }
        let row_of = |of: &str| {
            state.claims.iter().find(|claim| {
                claim.account == of && claim.root == share.root && claim.branch == share.branch
            })
        };
        let owner_has_mail =
            account_email(state, &share.owner_account).is_some_and(|owner| is_on(state, owner));
        if let (true, Some(since), Some(holder), Some(row)) = (
            owner_has_mail,
            share.mail_since,
            row_of(&share.owner_account).filter(verified),
            row_of(account),
        ) {
            rows.push(Readable {
                holder,
                row,
                lent_since: Some(since),
            });
        }
    }
    rows
}

/// The letters an account reads, the newest stored first, each as the feed gives it with `mail=1`; with `profile_id`
/// those of that row alone.
pub(super) fn letters<'a>(
    state: &'a State,
    account: &str,
    email: &str,
    profile_id: Option<&str>,
) -> Vec<(&'a BirConfirmation, Value)> {
    let mut found = Vec::new();
    for from in readable(state, account, email) {
        if profile_id.is_some_and(|wanted| wanted != from.row.id) {
            continue;
        }
        let owner = account_email(state, &from.holder.account).unwrap_or_default();
        for mail in state
            .confirmations
            .iter()
            .filter(|mail| mail.profile_id == from.holder.id)
        {
            let read = (account.to_owned(), mail.id.clone());
            let from_before = from
                .lent_since
                .is_some_and(|since| confirmation_stored_at(mail) < since);
            let mut item = confirmation_json(mail, email, owner);
            item["profile_id"] = json!(from.row.id);
            item["access"] = json!(from.access());
            item["test"] = json!(is_test_tin(&mail.root));
            item["new"] = json!(!from_before && !state.mail_read.contains(&read));
            found.push((mail, item));
        }
    }
    found.sort_by(|(a, _), (b, _)| {
        (confirmation_stored_at(b), &b.id).cmp(&(confirmation_stored_at(a), &a.id))
    });
    found
}

/// The account of a call about its boxes, within the limit of its sign-in.
fn reader(r: &Request, state: &mut State) -> Result<(String, String), Response> {
    if !state.options.mail {
        return Err(oauth(404, "not_found", "no such endpoint"));
    }
    let (session, account, email) = confirmation_account(r, state)?;
    match per_sign_in(
        &mut state.mail_calls,
        &session,
        MAIL_CALLS_PER_SIGN_IN,
        CONFIRMATION_READS_WINDOW,
    ) {
        Some(refused) => Err(refused),
        None => Ok((account, email)),
    }
}

/// `GET /api/mail/boxes`: the reader's own boxes first, then the lent ones, both by name.
pub(super) fn boxes(r: &Request, state: &mut State) -> Response {
    let (account, email) = match reader(r, state) {
        Ok(reader) => reader,
        Err(refused) => return refused,
    };
    let mut rows = readable(state, &account, &email);
    rows.sort_by(|a, b| (&a.row.root, &a.row.branch).cmp(&(&b.row.root, &b.row.branch)));
    let mut boxes: Vec<&[Readable]> = rows.chunk_by(|a, b| a.row.root == b.row.root).collect();
    boxes.sort_by_key(|rows| {
        (
            rows.iter().all(|row| row.lent_since.is_some()),
            rows[0].row.registered_name.to_lowercase(),
        )
    });
    let letters = letters(state, &account, &email, None);
    let unread: Vec<&str> = letters
        .iter()
        .filter(|(_, item)| item["new"] == true)
        .map(|(mail, _)| mail.id.as_str())
        .collect();
    json_response(
        200,
        json!({
            "on": is_on(state, &email),
            "boxes": boxes.into_iter().map(box_json).collect::<Vec<_>>(),
            "unread": unread,
            "newest_stored_at": letters.first().map(|(mail, _)| confirmation_stored_at(mail)),
        }),
    )
}

/// The rows of one TIN, by branch, as its box. The first one names it: the head office, when it is there.
fn box_json(rows: &[Readable]) -> Value {
    let first = rows[0].row;
    let branches: Vec<Value> = rows
        .iter()
        .map(|from| {
            let row = from.row;
            let name = match row.trade_name.as_str() {
                "" => row.registered_name.as_str(),
                trade_name => trade_name,
            };
            // A branch mostly has the taxpayer's own name, which tells it from no other.
            let label = match row.branch.as_str() {
                HEAD_OFFICE => "Head office".to_owned(),
                code if name == first.registered_name || name == first.trade_name => {
                    format!("Branch {code}")
                }
                _ => name.to_owned(),
            };
            json!({"profile_id": row.id, "code": row.branch, "name": name, "label": label, "access": from.access()})
        })
        .collect();
    json!({
        "tin": dashed_tin(&first.root, "").trim_end_matches('-'),
        "name": first.registered_name,
        "address": format!("{}@buwiz.com", first.root),
        "test": is_test_tin(&first.root),
        "branches": branches,
    })
}

/// `POST /api/mail/read`: `204`, and an id the account does not read is passed over.
pub(super) fn mark_read(r: &Request, state: &mut State, value: &Value) -> Response {
    let (account, email) = match reader(r, state) {
        Ok(reader) => reader,
        Err(refused) => return refused,
    };
    let ids: Option<Vec<String>> = value["ids"].as_array().and_then(|ids| {
        ids.iter()
            .map(|id| Some(Uuid::parse_str(id.as_str()?).ok()?.to_string()))
            .collect()
    });
    let Some(ids) = ids.filter(|ids| (1..=READ_AT_ONCE).contains(&ids.len())) else {
        return api_error(
            400,
            "bad_request",
            "Send a JSON object with ids: 1 to 100 letters.",
        );
    };
    let read: Vec<(String, String)> = letters(state, &account, &email, None)
        .into_iter()
        .filter(|(mail, _)| ids.contains(&mail.id))
        .map(|(mail, _)| (account.clone(), mail.id.clone()))
        .collect();
    state.mail_read.extend(read);
    Response {
        status: 204,
        kind: "application/json",
        body: String::new(),
        body_bytes: None,
        headers: vec![],
    }
}

/// The owner of a shared TIN lets the other account read its mail from `since` on, or takes that back (`None`). False
/// when nobody shares it.
pub(super) fn lend(
    state: &mut State,
    grantee_account: &str,
    root: &str,
    branch: &str,
    since: Option<i64>,
) -> bool {
    let Some(share) = state.shares.iter_mut().find(|share| {
        share.grantee_account == grantee_account && share.root == root && share.branch == branch
    }) else {
        return false;
    };
    share.mail_since = since.map(|since| share.mail_since.unwrap_or(since));
    true
}

/// Lend the mail of a TIN when the server starts. One that is not shared yet is shared for viewing with it.
pub(super) fn seed_lent(
    state: &mut State,
    owner: &str,
    root: &str,
    branch: &str,
    grantee: &str,
    since: i64,
) {
    let root: String = root.chars().filter(char::is_ascii_digit).collect();
    let grantee_account = user(state, &grantee.to_ascii_lowercase()).id;
    if !lend(state, &grantee_account, &root, branch, Some(since)) {
        seed_share(state, owner, &root, branch, "view", grantee);
        lend(state, &grantee_account, &root, branch, Some(since));
    }
}

/// The mail of a letter for one return, in the words of the BIR's. One for a test TIN says first that it is none.
pub(super) fn written(root: &str, file_name: &str, got: i64) -> Vec<u8> {
    let manila = FixedOffset::east_opt(8 * 3600).expect("UTC+08:00 is a valid offset");
    let got = DateTime::from_timestamp(got, 0)
        .unwrap_or_default()
        .with_timezone(&manila);
    let first = if is_test_tin(root) {
        "This is a test letter. The BIR did not send it.\r\n\r\n"
    } else {
        ""
    };
    format!(
        "From: BIR <noreply@bir.example.test>\r\n\
         To: <{root}@buwiz.com>\r\n\
         Subject: Tax Return Receipt Confirmation\r\n\
         Date: {}\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n\
         {first}This confirms receipt of your submission with the following details subject to validation by BIR:\r\n\r\n\
         File name: {file_name}\r\n\
         Date received by BIR: {}\r\n\
         Time received by BIR: {}\r\n\r\n\
         Penalties may be imposed for any violation of the provisions of the NIRC and issuances thereof.\r\n",
        got.to_rfc2822(),
        got.format("%-d %B %Y"),
        got.format("%I:%M %p"),
    )
    .into_bytes()
}

/// A letter for a return the BIR got at `got`: of the month before, or of the quarter before for a quarterly form.
fn put_letter(state: &mut State, id: Uuid, account: &str, tin: &str, form: &str, got: i64) {
    let (root, branch) = parse_combined_tin(tin).expect("a TIN of 9, 12 or 14 digits");
    let day = DateTime::from_timestamp(got + 8 * 3600, 0).unwrap_or_default();
    let (year, month) = (day.year(), day.month0() as i32);
    let period = if form.ends_with('Q') {
        let quarters = year * 4 + month / 3 - 1;
        format!(
            "12{}Q{}",
            quarters.div_euclid(4),
            quarters.rem_euclid(4) + 1
        )
    } else {
        let months = year * 12 + month - 1;
        format!("{:02}{}", months.rem_euclid(12) + 1, months.div_euclid(12))
    };
    let form_type = format!("{form}v2018");
    let file_name = format!("{root}{branch}-{form_type}-{period}.xml");
    let profile_id = state
        .claims
        .iter()
        .find(|claim| claim.account == account && claim.root == root && claim.branch == branch)
        .expect("the TIN is on the account")
        .id
        .clone();
    state.confirmations.push(BirConfirmation {
        id: id.to_string(),
        account: account.to_owned(),
        profile_id,
        raw: written(&root, &file_name, got),
        root,
        branch,
        file_name: Some(file_name),
        form_type: Some(form_type),
        period: Some(period),
        bir_received_at: Some(got),
        received_at: got + 60,
        stored_at_micros: (got + 61) * 1_000_000,
        ticket: None,
        ticket_account_email: None,
    });
}

/// The three letters every practice account has in the box of its test TIN.
pub(super) fn put_practice_letters(state: &mut State, account: &str) {
    for (form, days) in [("1601C", 2), ("0619E", 8), ("2551Q", 40)] {
        let got = unix_now() - days * DAY;
        put_letter(state, Uuid::new_v4(), account, TEST_ROOTS[0], form, got);
    }
}

/// `--mail-demo`: made-up mail on the account of `email`. Its own TIN with two branches, one of its own that is not
/// verified, a client's TIN whose mail has been lent for 30 days, and a test letter. Made once: a restart with
/// `--state` finds it as it was left. The letters have the same ids in every run, so that a recipe can name them.
pub(super) fn seed_demo(state: &mut State, email: &str) {
    const SANTOS: &str = "000-123-453";
    const CEBU: &str = "000-123-453-00003";
    const REYES: &str = "000-123-461";
    let account = user(state, &email.to_ascii_lowercase()).id;
    let (santos, _) = parse_combined_tin(SANTOS).expect("nine digits");
    if state
        .claims
        .iter()
        .any(|claim| claim.account == account && claim.root == santos)
    {
        return;
    }
    let client = "client@example.com";
    for (email, tin, name, standing) in [
        (email, SANTOS, "Santos Bakery", TinState::Approved),
        (email, CEBU, "Santos Bakery", TinState::Approved),
        (email, "000-123-479", "Lim Trading", TinState::Unverified),
        (client, REYES, "Reyes Hardware", TinState::Approved),
        (email, REYES, "Reyes Hardware", TinState::Unverified),
    ] {
        upsert_claim(state, email, tin, name, standing);
    }
    for claim in &mut state.claims {
        if claim.root == santos && claim.branch == "00003" {
            claim.trade_name = "Cebu branch".into();
        }
    }
    let since = unix_now() - 30 * DAY;
    seed_lent(state, client, REYES, HEAD_OFFICE, email, since);
    let client = user(state, client).id;
    let letters = [
        (&account, TEST_ROOTS[0], "1601C", 0, false),
        (&account, SANTOS, "0619E", 13, false),
        (&account, SANTOS, "1601C", 13, false),
        (&account, CEBU, "1601C", 43, true),
        (&account, SANTOS, "0619E", 44, true),
        (&account, SANTOS, "1601C", 44, true),
        (&account, SANTOS, "2551Q", 60, true),
        (&client, REYES, "1601C", 14, false),
        (&client, REYES, "1601C", 43, false),
        (&client, REYES, "2550Q", 61, false),
    ];
    for (number, (holder, tin, form, days, read)) in (1..).zip(letters) {
        let id = Uuid::from_u128(0xc0a80001_0000_4000_8000_000000000000 + number);
        let got = unix_now() - days * DAY - 3600;
        put_letter(state, id, holder, tin, form, got);
        if read {
            state.mail_read.insert((account.clone(), id.to_string()));
        }
    }
}
