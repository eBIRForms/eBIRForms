//! The host's own refusal of an agent batch, as its gate reports it.
//!
//! This type lives outside the `agent` feature because the NSH app's lock
//! admission names it in signatures that compile with or without the feature.

/// The host's own refusal of a waiting batch. The sign-in lock still answers
/// the redacted launch-guard probe — it does no host work and touches no
/// data, and a launch's guard must be checkable before anyone has signed in.
/// A taxpayer's session answers nothing at all: the probe is metadata about
/// the launch the owner asked for, not a taxpayer's, and the taxpayer never
/// asked for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostLock {
    /// The sign-in lock is up, with its refusal sentence.
    Locked(String),
    /// A taxpayer is signed in, with its refusal sentence.
    TaxpayerSession(String),
}

impl HostLock {
    /// The refusal sentence either kind carries.
    pub fn message(&self) -> &str {
        match self {
            HostLock::Locked(message) | HostLock::TaxpayerSession(message) => message,
        }
    }
}
