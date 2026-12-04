//! Sender-authentication evidence on a BIR receipt mail.
//!
//! Only the top-most `Authentication-Results` header can be the receiving provider's own:
//! the provider adds its header above everything the sender supplied. A lower header is
//! attacker-controlled and is never evidence.

use serde::{Deserialize, Serialize};

/// The domain the owner is measuring on real BIR confirmation mail (#850). Keep the
/// acceptance rule keyed to this one constant so the measurement can change the rule in
/// exactly one place.
pub const BIR_RECEIPT_AUTHENTICATED_DOMAIN: &str = "bir.gov.ph";

/// Version of the parser/provider/policy shape used to evaluate receipt mail.
/// Bump it whenever a fix can change the verdict of an already stored unverified mail;
/// the poll then allows one fresh re-read even inside its ordinary backoff.
pub const RECEIPT_AUTHENTICATION_RULE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Authenticity {
    Verified,
    NotVerified,
    NoEvidence,
}

/// The normalized facts of the one trusted `Authentication-Results` header.
/// Absent method fields mean the trusted header did not report that method.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptAuthenticationVerdict {
    pub trusted_header: bool,
    pub dkim_result: Option<String>,
    pub dkim_domain: Option<String>,
    pub dkim_aligned: bool,
    pub spf_result: Option<String>,
    pub spf_domain: Option<String>,
    pub spf_aligned: bool,
    pub dmarc_result: Option<String>,
    pub dmarc_domain: Option<String>,
    pub dmarc_aligned: bool,
}

/// The single policy point. The conservative default until the owner's measurement:
/// a mail is verified only by DMARC pass for the BIR domain, or by a DKIM pass whose
/// signing domain aligns with the BIR domain.
pub fn receipt_is_authenticated(verdict: &ReceiptAuthenticationVerdict) -> Authenticity {
    if !verdict.trusted_header {
        return Authenticity::NoEvidence;
    }
    let dmarc_pass = verdict.dkim_or_dmarc_pass(true);
    let dkim_pass = verdict.dkim_or_dmarc_pass(false);
    if dmarc_pass || dkim_pass {
        Authenticity::Verified
    } else {
        Authenticity::NotVerified
    }
}

impl ReceiptAuthenticationVerdict {
    fn dkim_or_dmarc_pass(&self, dmarc: bool) -> bool {
        let (result, aligned) = if dmarc {
            (&self.dmarc_result, self.dmarc_aligned)
        } else {
            (&self.dkim_result, self.dkim_aligned)
        };
        aligned && result.as_deref().is_some_and(|result| result == "pass")
    }
}

#[cfg(test)]
pub(crate) fn verified_bir_authentication_for_tests() -> ReceiptAuthenticationVerdict {
    ReceiptAuthenticationVerdict {
        trusted_header: true,
        dkim_result: Some("pass".to_string()),
        dkim_domain: Some(BIR_RECEIPT_AUTHENTICATED_DOMAIN.to_string()),
        dkim_aligned: true,
        spf_result: Some("pass".to_string()),
        spf_domain: Some(BIR_RECEIPT_AUTHENTICATED_DOMAIN.to_string()),
        spf_aligned: true,
        dmarc_result: Some("pass".to_string()),
        dmarc_domain: Some(BIR_RECEIPT_AUTHENTICATED_DOMAIN.to_string()),
        dmarc_aligned: true,
    }
}

/// The plain reason shown beside a receipt that cannot confirm a return.
pub fn receipt_authentication_reason(verdict: &ReceiptAuthenticationVerdict) -> &'static str {
    match receipt_is_authenticated(verdict) {
        Authenticity::Verified => "the mailbox provider verified the sender",
        Authenticity::NotVerified => "the mailbox provider did not verify the sender",
        Authenticity::NoEvidence => {
            "the mailbox provider did not leave usable sender-authentication evidence"
        }
    }
}

/// Read the top-most provider-owned `Authentication-Results` of a raw RFC 822 message.
/// `imap_host` identifies the receiving provider; an unknown provider has no trusted header.
pub fn authentication_verdict_for_message(
    raw_message: &[u8],
    imap_host: &str,
) -> ReceiptAuthenticationVerdict {
    let Some(first) = authentication_results_values(raw_message)
        .into_iter()
        .next()
    else {
        return ReceiptAuthenticationVerdict::default();
    };
    let (without_comments, invalid_comments) = strip_rfc_comments(&first);
    let Some((authserv, clauses)) = without_comments.split_once(';') else {
        return ReceiptAuthenticationVerdict::default();
    };
    if !trusted_authserv_id(imap_host, authserv.trim()) {
        return ReceiptAuthenticationVerdict::default();
    }

    let unusable_trusted_header = || ReceiptAuthenticationVerdict {
        trusted_header: true,
        ..ReceiptAuthenticationVerdict::default()
    };
    if invalid_comments {
        return unusable_trusted_header();
    }
    let mut verdict = unusable_trusted_header();
    let mut seen_methods = std::collections::BTreeSet::new();
    for clause in split_auth_clauses(clauses) {
        let tokens = split_auth_tokens(&clause);
        let mut tokens = tokens.iter().map(String::as_str);
        let Some(method) = tokens.next() else {
            continue;
        };
        let Some((name, result)) = method.split_once('=') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        if !matches!(name.as_str(), "dkim" | "spf" | "dmarc") {
            continue;
        }
        if !seen_methods.insert(name.clone()) {
            // One method twice is ambiguous evidence, never something to combine.
            return unusable_trusted_header();
        }
        let result = result.trim().to_ascii_lowercase();
        if result.contains(['"', ';']) {
            return unusable_trusted_header();
        }
        let mut properties = std::collections::BTreeMap::new();
        let mut invalid = false;
        for token in tokens {
            if let Some((key, value)) = token.split_once('=') {
                let Some(value) = unquote_auth_value(value) else {
                    invalid = true;
                    break;
                };
                if properties
                    .insert(key.trim().to_ascii_lowercase(), normalize_domain(&value))
                    .is_some()
                {
                    invalid = true;
                    break;
                }
            }
        }
        if invalid {
            return unusable_trusted_header();
        }
        match name.as_str() {
            "dkim" => {
                let domain = properties
                    .get("header.d")
                    .or_else(|| properties.get("header.i"))
                    .map(|domain| mailbox_domain_part(domain));
                verdict.dkim_aligned = domain
                    .as_deref()
                    .is_some_and(aligned_with_bir_receipt_domain);
                verdict.dkim_domain = domain;
                verdict.dkim_result = Some(result);
            }
            "spf" => {
                let domain = properties
                    .get("smtp.mailfrom")
                    .map(|domain| mailbox_domain_part(domain))
                    .or_else(|| properties.get("smtp.helo").cloned());
                verdict.spf_aligned = domain
                    .as_deref()
                    .is_some_and(aligned_with_bir_receipt_domain);
                verdict.spf_domain = domain;
                verdict.spf_result = Some(result);
            }
            "dmarc" => {
                let domain = properties.get("header.from").cloned();
                verdict.dmarc_aligned = domain
                    .as_deref()
                    .is_some_and(aligned_with_bir_receipt_domain);
                verdict.dmarc_domain = domain;
                verdict.dmarc_result = Some(result);
            }
            _ => {}
        }
    }
    verdict
}

/// Split clauses only on semicolons outside quoted strings.
fn split_auth_clauses(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quoted {
            current.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            quoted = !quoted;
            current.push(ch);
            continue;
        }
        if ch == ';' && !quoted {
            out.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

/// Split whitespace without splitting inside a quoted string.
fn split_auth_tokens(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && quoted {
            current.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            quoted = !quoted;
            current.push(ch);
            continue;
        }
        if ch.is_whitespace() && !quoted {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// RFC 8601 quoted-string awareness. Quoting delimiters are fine; a quote or
/// semicolon inside the value itself makes the whole header unusable evidence.
fn unquote_auth_value(value: &str) -> Option<String> {
    let value = value.trim();
    if !value.starts_with('"') {
        return (!value.contains(['"', ';'])).then(|| value.to_string());
    }
    let mut out = String::new();
    let mut escaped = false;
    let mut ended = false;
    for ch in value[1..].chars() {
        if ended {
            if !ch.is_whitespace() {
                return None;
            }
            continue;
        }
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            ended = true;
        } else {
            out.push(ch);
        }
    }
    if !ended || out.contains(['"', ';']) {
        return None;
    }
    Some(out)
}

fn mailbox_domain_part(value: &str) -> String {
    normalize_domain(value.rsplit('@').next().unwrap_or(value))
}

fn aligned_with_bir_receipt_domain(domain: &str) -> bool {
    domain_matches_or_subdomain(domain, BIR_RECEIPT_AUTHENTICATED_DOMAIN)
}

fn normalize_domain(domain: &str) -> String {
    domain
        .trim()
        .trim_end_matches('.')
        .trim_matches(|c| c == '"' || c == '\'')
        .to_ascii_lowercase()
}

fn domain_matches_or_subdomain(domain: &str, base: &str) -> bool {
    let domain = normalize_domain(domain);
    let base = normalize_domain(base);
    domain == base || domain.ends_with(&format!(".{base}"))
}

fn trusted_authserv_id(imap_host: &str, authserv_id: &str) -> bool {
    let host = normalize_domain(imap_host);
    let authserv = normalize_domain(authserv_id);
    #[cfg(test)]
    if host == "localhost" || host == "127.0.0.1" {
        return authserv == "mx.google.com";
    }
    if host == "imap.gmail.com" || host.ends_with(".gmail.com") {
        return authserv == "mx.google.com";
    }
    if host == "outlook.office365.com"
        || host == "outlook.com"
        || host.ends_with(".outlook.com")
        || host.ends_with(".office365.com")
    {
        return authserv == "outlook.com"
            || authserv == "protection.outlook.com"
            || authserv.ends_with(".outlook.com");
    }
    if host == "yahoo.com" || host.ends_with(".yahoo.com") {
        return authserv == "yahoo.com" || authserv.ends_with(".yahoo.com");
    }
    false
}

/// Unfolded `Authentication-Results` header values in their physical order.
fn authentication_results_values(raw_message: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(raw_message);
    let mut values = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.is_empty() {
            break;
        }
        if line.starts_with([' ', '\t']) {
            if let Some(value) = current.as_mut() {
                value.push(' ');
                value.push_str(line.trim());
            }
            continue;
        }
        if let Some(value) = current.take() {
            values.push(value);
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("authentication-results")
        {
            current = Some(value.trim().to_string());
        }
    }
    if let Some(value) = current {
        values.push(value);
    }
    values
}

/// Remove RFC 5322 comments, including nested comments, while keeping the tokens apart.
/// A quote inside a comment is marked invalid: a provider echo can use one with an
/// unescaped closing parenthesis to smuggle attacker-controlled clauses into the header.
fn strip_rfc_comments(input: &str) -> (String, bool) {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    let mut escaped = false;
    let mut quoted = false;
    let mut invalid = false;
    let mut last_was_space = false;
    for ch in input.chars() {
        if escaped {
            escaped = false;
            if depth == 0 {
                out.push(ch);
                last_was_space = false;
            }
            continue;
        }
        if ch == '\\' {
            escaped = true;
            if depth == 0 {
                out.push(ch);
            }
            continue;
        }
        if ch == '"' {
            if depth == 0 {
                quoted = !quoted;
                out.push(ch);
                last_was_space = false;
            } else {
                invalid = true;
            }
            continue;
        }
        match ch {
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            _ if depth == 0 => {
                if ch.is_whitespace() {
                    if !last_was_space {
                        out.push(' ');
                        last_was_space = true;
                    }
                } else {
                    out.push(ch);
                    last_was_space = false;
                }
            }
            _ => {}
        }
    }
    (out, invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(headers: &str) -> Vec<u8> {
        format!("{headers}\r\n\r\nbody").into_bytes()
    }

    #[test]
    fn gmail_top_most_dmarc_pass_is_verified() {
        let raw = message(
            "Authentication-Results: mx.google.com; dkim=pass header.d=bir.gov.ph; spf=pass smtp.mailfrom=bir.gov.ph; dmarc=pass header.from=bir.gov.ph\r\n\
             Authentication-Results: evil.example; dmarc=fail header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::Verified);
        assert!(verdict.trusted_header);
        assert_eq!(verdict.dmarc_result.as_deref(), Some("pass"));
        assert_eq!(verdict.dmarc_domain.as_deref(), Some("bir.gov.ph"));
        assert!(verdict.dmarc_aligned);
    }

    #[test]
    fn folding_and_comments_are_parsed() {
        let raw = message(
            "Authentication-Results: mx.google.com;\r\n\
             \tdkim=pass (1024-bit key) header.d=mail.bir.gov.ph;\r\n\
             \tdmarc=none header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::Verified);
        assert_eq!(verdict.dkim_domain.as_deref(), Some("mail.bir.gov.ph"));
        assert!(verdict.dkim_aligned);
    }

    #[test]
    fn a_lower_forged_pass_is_never_used() {
        let raw = message(
            "Authentication-Results: evil.example; dmarc=fail header.from=bir.gov.ph\r\n\
             Authentication-Results: mx.google.com; dmarc=pass header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::NoEvidence);
        assert!(!verdict.trusted_header);
    }

    #[test]
    fn a_trusted_header_without_a_pass_is_not_verified() {
        let raw = message(
            "Authentication-Results: mx.google.com; dkim=fail header.d=evil.example; spf=softfail smtp.mailfrom=evil.example; dmarc=fail header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(
            receipt_is_authenticated(&verdict),
            Authenticity::NotVerified
        );
        assert!(verdict.trusted_header);
        assert!(!verdict.dkim_aligned);
    }

    #[test]
    fn unknown_providers_have_no_trusted_header() {
        let raw =
            message("Authentication-Results: mx.google.com; dmarc=pass header.from=bir.gov.ph");
        let verdict = authentication_verdict_for_message(&raw, "imap.example.test");
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::NoEvidence);
    }

    #[test]
    fn provider_matching_is_by_imap_host_family() {
        let raw = message(
            "Authentication-Results: protection.outlook.com; dmarc=pass header.from=bir.gov.ph",
        );
        assert_eq!(
            receipt_is_authenticated(&authentication_verdict_for_message(
                &raw,
                "outlook.office365.com"
            )),
            Authenticity::Verified
        );
        let yahoo =
            message("Authentication-Results: mta1.yahoo.com; dmarc=pass header.from=bir.gov.ph");
        assert_eq!(
            receipt_is_authenticated(&authentication_verdict_for_message(
                &yahoo,
                "imap.mail.yahoo.com"
            )),
            Authenticity::Verified
        );
    }

    #[test]
    fn a_quoted_mailfrom_cannot_inject_a_dkim_clause() {
        let raw = message(
            "Authentication-Results: mx.google.com; spf=pass smtp.mailfrom=\"evil@example.com\"; dkim=pass header.d=bir.gov.ph\"",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_ne!(receipt_is_authenticated(&verdict), Authenticity::Verified);
    }

    #[test]
    fn quoted_strings_are_honoured_while_comments_are_stripped() {
        let raw = message(
            "Authentication-Results: mx.google.com (provider comment); spf=pass smtp.mailfrom=\"user@example(comment).com\"; dkim=pass header.i=@bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(verdict.spf_domain.as_deref(), Some("example(comment).com"));
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::Verified);
    }

    #[test]
    fn duplicate_methods_are_rejected() {
        let raw = message(
            "Authentication-Results: mx.google.com; dkim=fail header.d=evil.example; dkim=pass header.d=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_ne!(receipt_is_authenticated(&verdict), Authenticity::Verified);
    }

    #[test]
    fn a_quote_inside_a_comment_cannot_hide_an_injected_dkim_clause() {
        let raw = message(
            "Authentication-Results: mx.google.com; spf=pass (smtp.mailfrom=\"evil@example.com); dkim=pass header.d=bir.gov.ph; ) smtp.mailfrom=evil.example; dmarc=fail header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(
            receipt_is_authenticated(&verdict),
            Authenticity::NotVerified
        );
    }

    #[test]
    fn duplicate_property_keys_are_rejected_instead_of_overwritten() {
        let raw = message(
            "Authentication-Results: mx.google.com; dkim=pass header.d=evil.example header.d=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(
            receipt_is_authenticated(&verdict),
            Authenticity::NotVerified
        );
    }

    #[test]
    fn dkim_header_i_and_spf_mailfrom_domain_align() {
        let raw = message(
            "Authentication-Results: mx.google.com; dkim=pass header.i=@bir.gov.ph; spf=pass smtp.mailfrom=ebirforms-noreply@bir.gov.ph; dmarc=fail header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&raw, "imap.gmail.com");
        assert_eq!(verdict.dkim_domain.as_deref(), Some("bir.gov.ph"));
        assert_eq!(verdict.spf_domain.as_deref(), Some("bir.gov.ph"));
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::Verified);
    }

    #[test]
    fn outlook_and_yahoo_documented_shapes_verify_with_aligned_dkim() {
        // Microsoft Learn's Microsoft 365 Authentication-Results shape: protection.outlook.com,
        // SPF with a parenthesized reason and smtp.mailfrom, DKIM with header.d, and DMARC
        // action/header.from. https://learn.microsoft.com/en-us/defender-office-365/message-headers-eop-mdo
        let outlook = message(
            "Authentication-Results: protection.outlook.com; spf=pass (sender IP is 192.0.2.10) smtp.mailfrom=ebirforms-noreply@bir.gov.ph; dkim=pass (signature was verified) header.d=bir.gov.ph; dmarc=pass action=none header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&outlook, "outlook.office365.com");
        assert_eq!(verdict.dkim_domain.as_deref(), Some("bir.gov.ph"));
        assert_eq!(verdict.spf_domain.as_deref(), Some("bir.gov.ph"));
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::Verified);

        // Yahoo's compact public shape: mta*.mail.yahoo.com, spf smtp.mailfrom as a mailbox,
        // DKIM as header.i=@domain, and dmarc header.from.
        // https://inboxguard.io/guides/authentication-results-header-quirks-gmail-yahoo-outlook
        let yahoo = message(
            "Authentication-Results: mta1234.mail.yahoo.com; spf=pass smtp.mailfrom=bounce@bir.gov.ph; dkim=pass header.i=@bir.gov.ph; dmarc=pass header.from=bir.gov.ph",
        );
        let verdict = authentication_verdict_for_message(&yahoo, "imap.mail.yahoo.com");
        assert_eq!(verdict.dkim_domain.as_deref(), Some("bir.gov.ph"));
        assert_eq!(verdict.spf_domain.as_deref(), Some("bir.gov.ph"));
        assert_eq!(receipt_is_authenticated(&verdict), Authenticity::Verified);
    }
}
