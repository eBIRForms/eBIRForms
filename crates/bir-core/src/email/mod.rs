//! Email tracking module — fetches BIR confirmation emails via IMAP.
//!
//! Supports two authentication strategies:
//! - **App Password**: Standard IMAP `LOGIN` (works with any provider).
//! - **Google OAuth2**: IMAP `XOAUTH2` SASL (Gmail only, modern UX).

mod auth_oauth;
mod auth_password;
pub(crate) mod fetcher;
pub mod gmail_api;
pub(crate) mod google_error;
mod inbox;
pub(crate) mod oauth_server;

/// How far back the inbox is searched for the BIR's confirmation emails (IMAP `SINCE`), and so how long after its send a
/// return counts as waiting for one: a return sent earlier could not be found by the search anyway. One number for both,
/// so "waiting" never claims more than the search can look at.
pub const BIR_EMAIL_WINDOW_DAYS: i64 = 30;

pub use auth_oauth::{
    GOOGLE_NOT_IN_THIS_VERSION, GoogleOAuthAuth, get_oauth_email, google_sign_in_available,
    start_oauth_flow,
};
pub use auth_password::AppPasswordAuth;
pub use fetcher::{
    ImapAuthenticator, MailProbeError, MailProbeFailureKind, fetch_and_process_emails,
    fetch_and_process_emails_for_address, fetch_and_process_emails_for_address_until,
    test_connection,
};
pub use google_error::{BROWSER_NOT_OPENED_MESSAGE, BrowserNotOpened};
pub use inbox::{
    EmailPollPlan, plan_email_poll_for_address, plan_email_poll_for_address_scoped,
    resolve_inbox_fetch_profile, select_imap_auth_profile,
};

/// Mask IMAP/TLS/server detail carried by a mail error for the alert or other
/// person-facing copy. A caller that writes the same failure to the log applies
/// the full external log mask to this text.
pub fn masked_external_error_text(error: &anyhow::Error) -> String {
    crate::logging::redact_external_text_for_note(&format!("{error:#}"))
}

pub(crate) fn masked_external_error(error: anyhow::Error) -> anyhow::Error {
    anyhow::anyhow!("{}", masked_external_error_text(&error))
}

pub(crate) fn masked_external_result<T>(
    result: Result<T, anyhow::Error>,
) -> Result<T, anyhow::Error> {
    result.map_err(masked_external_error)
}

#[cfg(test)]
mod tests {

    #[test]
    fn mail_alert_text_masks_secrets_and_tins_but_keeps_prose_and_addresses() {
        let error = anyhow::anyhow!(
            "Wrong password: please reset it; write payroll.team@example.com; password=hunter2; TIN 1234567890000"
        );
        let text = super::masked_external_error_text(&error);
        assert!(text.contains("Wrong password: please reset it"), "{text}");
        assert!(text.contains("payroll.team@example.com"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
        assert!(!text.contains("1234567890000"), "{text}");
    }

    /// IMAP/TLS/server detail returned by a mail check is external text. The mail
    /// boundary masks it before cron logs or stores it as the job's output log.
    #[test]
    fn mail_error_text_is_masked_in_the_log_file() {
        let error =
            anyhow::anyhow!("IMAP refused TIN 1234567890000; write payroll.team@example.com");
        let error = super::masked_external_error_text(&error);
        let text = crate::logging::log_text_after(|| {
            tracing::warn!(
                "mail check failed: {}",
                crate::logging::redact_external_text_for_log(&error)
            );
        });
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(!text.contains("payroll.team@example.com"), "{text}");
        assert!(text.contains("***-***-789-0000"), "{text}");
        assert!(text.contains("pa•••@example.com"), "{text}");
    }
}
/// F4: cancel every OAuth loopback listener waiting now — called when the room a consent was
/// started in closes, so the grant cannot complete into the next sign-in.
pub use oauth_server::cancel_listeners as cancel_oauth_listeners;
