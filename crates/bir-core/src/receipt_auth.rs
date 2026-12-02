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
    let without_comments = strip_rfc_comments(&first);
    let Some((authserv, clauses)) = without_comments.split_once(';') else {
        return ReceiptAuthenticationVerdict::default();
    };
    if !trusted_authserv_id(imap_host, authserv.trim()) {
        return ReceiptAuthenticationVerdict::default();
    }

    let mut verdict = ReceiptAuthenticationVerdict {
        trusted_header: true,
        ..ReceiptAuthenticationVerdict::default()
    };
    for clause in clauses.split(';') {
        let mut tokens = clause.split_whitespace();
        let Some(method) = tokens.next() else {
            continue;
        };
        let Some((name, result)) = method.split_once('=') else {
            continue;
        };
        let result = result.trim().to_ascii_lowercase();
        let mut properties = std::collections::BTreeMap::new();
        for token in tokens {
            if let Some((key, value)) = token.split_once('=') {
                properties.insert(
                    key.trim().to_ascii_lowercase(),
                    normalize_domain(value.trim()),
                );
            }
        }
        match name.trim().to_ascii_lowercase().as_str() {
            "dkim" => {
                let domain = properties.get("header.d").cloned();
                verdict.dkim_aligned = domain
                    .as_deref()
                    .is_some_and(aligned_with_bir_receipt_domain);
                verdict.dkim_domain = domain;
                verdict.dkim_result = Some(result);
            }
            "spf" => {
                let domain = properties
                    .get("smtp.mailfrom")
                    .or_else(|| properties.get("smtp.helo"))
                    .cloned();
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
fn strip_rfc_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0usize;
    let mut escaped = false;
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
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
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
    out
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
}
