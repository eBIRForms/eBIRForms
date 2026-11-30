//! Log masking for filenames this leaf crate writes.
//!
//! bir-core depends on bir-submit, so bir-submit cannot use
//! `bir_core::logging`. Keep these filename rules in step with the matching
//! helpers in `crates/bir-core/src/logging.rs`.

use std::sync::OnceLock;

use regex::Regex;

/// Mask a typed TIN as the core log masker does.
fn tin_for_log(tin: &str) -> String {
    let digits: String = tin.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if digits.len() < 9 {
        return "***".to_string();
    }
    let root_end = &digits[6..9];
    let branch = &digits[9..];
    if branch.is_empty() {
        format!("***-***-{root_end}")
    } else {
        format!("***-***-{root_end}-{branch}")
    }
}

/// Mask a leading TIN in a submission-style filename.
fn submission_filename_tin_for_log(filename: &str) -> String {
    static LEADING_TIN: OnceLock<Regex> = OnceLock::new();
    let pattern = LEADING_TIN.get_or_init(|| {
        Regex::new(r"^([0-9]{9}(?:[0-9]{3,5})?)-").expect("static filename TIN regex")
    });
    let Some(captures) = pattern.captures(filename) else {
        return filename.to_string();
    };
    let tin = captures
        .get(1)
        .expect("the leading TIN capture exists")
        .as_str();
    format!("{}{}", tin_for_log(tin), &filename[tin.len()..])
}

fn email_candidate() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?-u:\b)([A-Za-z0-9._%+-]+)@([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.([A-Za-z]{2,}))(?-u:\b)")
            .expect("static email regex")
    })
}

/// Mask the local part of an email address, as the core log masker does.
fn mask_emails(text: &str) -> String {
    email_candidate()
        .replace_all(text, |captures: &regex::Captures<'_>| {
            let local = &captures[1];
            let tld = captures[3].to_ascii_lowercase();
            if matches!(
                tld.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp"
            ) {
                return captures[0].to_owned();
            }
            let visible: String = local.chars().take(2).collect();
            format!("{visible}•••@{}", &captures[2])
        })
        .into_owned()
}

/// `filename` with taxpayer identifiers masked for a log line.
pub(crate) fn submission_filename_for_log(filename: &str) -> String {
    mask_emails(&submission_filename_tin_for_log(filename))
}

#[cfg(test)]
mod tests {
    use super::submission_filename_for_log;

    #[test]
    fn a_filename_masks_a_leading_tin_and_email() {
        assert_eq!(
            submission_filename_for_log("123456789000-2551Q-012026#person@example.com#.xml"),
            "***-***-789-000-2551Q-012026#pe•••@example.com#.xml"
        );
    }

    #[test]
    fn an_ordinary_filename_is_unchanged() {
        assert_eq!(
            submission_filename_for_log("buwiz_submit_device-key.txt"),
            "buwiz_submit_device-key.txt"
        );
    }
}
