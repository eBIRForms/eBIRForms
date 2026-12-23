//! Host verbs of the forgotten-owner-PIN email reset. The request id stays host-side;
//! the page sees only the code step, plain refusal words, and the verified answer.

use std::sync::Mutex;

use bir_core::account_session::TokenError;
use bir_core::cloud_account::{self, BlockingHttp};
use bir_core::pin_reset::{self, PinResetError};
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostResult, HostValue};

pub const DECLARATIONS: &str = r#"
export interface CloudPinResetStep {
    step: "code" | "unavailable";
    expires_in: number;
    message: string | null;
}
export interface CloudPinResetCheck {
    outcome: "verified" | "wrong" | "expired" | "unavailable";
    message: string | null;
}
export function cloud_pin_reset_start(device_name: string | null): Promise<CloudPinResetStep>;
export function cloud_pin_reset_verify(code: string): Promise<CloudPinResetCheck>;
export function cloud_pin_reset_cancel(): null;
"#;

#[derive(Clone)]
struct PendingReset {
    server_url: String,
    user_id: String,
    request_id: String,
    expires_at_unix: i64,
}

static PENDING: Mutex<Option<PendingReset>> = Mutex::new(None);

fn pending_lock() -> std::sync::MutexGuard<'static, Option<PendingReset>> {
    PENDING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn register(module: HostModule) -> HostModule {
    module
        .async_function("cloud_pin_reset_start", start_verb)
        .async_function("cloud_pin_reset_verify", verify_verb)
        .function("cloud_pin_reset_cancel", |_| {
            *pending_lock() = None;
            Ok(HostValue::Null)
        })
}

fn start_verb(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let device_name = arguments
        .value(0)
        .ok()
        .and_then(|value| value.as_str())
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned);
    crate::cloud_account::spawn_account("buwiz-pin-reset-start", move || {
        start_now(
            &mut BlockingHttp::new(),
            device_name.as_deref(),
            cloud_account::unix_now(),
        )
    })
}

fn verify_verb(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let code = arguments.string(0)?.to_owned();
    crate::cloud_account::spawn_account("buwiz-pin-reset-verify", move || {
        verify_now(&mut BlockingHttp::new(), &code, cloud_account::unix_now())
    })
}

fn bearer(
    http: &mut dyn cloud_account::Http,
    now: i64,
) -> Result<(String, String, String), PinResetError> {
    let stored = crate::cloud_account::load_stored()
        .map_err(|_| PinResetError::Trouble)?
        .ok_or(PinResetError::SignedOut)?;
    let owner = bir_core::account_session::OwnerKey::of(&stored).ok_or(PinResetError::SignedOut)?;
    let (token, _credential) = bir_core::account_session::access_token_with_credential(
        http, now, false, &owner,
    )
    .map_err(|error| match error {
        TokenError::Offline(_) => PinResetError::Offline,
        TokenError::SignedOut => PinResetError::SignedOut,
        TokenError::Other(_) => PinResetError::Trouble,
    })?;
    Ok((stored.server_url, stored.user_id, token))
}

fn step_value(step: &str, expires_in: i64, error: Option<&PinResetError>) -> HostResult {
    Ok(HostObject::new()
        .field("step", step)
        .field("expires_in", HostValue::Number(expires_in as f64))
        .field(
            "message",
            error.map_or(HostValue::Null, |error| HostValue::Str(error.sentence())),
        )
        .into())
}

pub(crate) fn start_now(
    http: &mut dyn cloud_account::Http,
    device_name: Option<&str>,
    now: i64,
) -> HostResult {
    let (server_url, user_id, token) = match bearer(http, now) {
        Ok(found) => found,
        Err(error) => return step_value("unavailable", 0, Some(&error)),
    };
    if let Some(pending) = pending_lock().as_ref()
        && pending.expires_at_unix > now
        && pending.server_url == server_url
        && pending.user_id == user_id
    {
        return step_value("code", pending.expires_at_unix - now, None);
    }
    match pin_reset::start(http, &server_url, &token, device_name) {
        Ok(started) => {
            *pending_lock() = Some(PendingReset {
                server_url,
                user_id,
                request_id: started.request_id,
                expires_at_unix: now.saturating_add(started.expires_in),
            });
            step_value("code", started.expires_in, None)
        }
        Err(error) => step_value("unavailable", 0, Some(&error)),
    }
}

fn check_value(outcome: &str, error: Option<&PinResetError>) -> HostResult {
    Ok(HostObject::new()
        .field("outcome", outcome)
        .field(
            "message",
            error.map_or(HostValue::Null, |error| HostValue::Str(error.sentence())),
        )
        .into())
}

pub(crate) fn verify_now(http: &mut dyn cloud_account::Http, code: &str, now: i64) -> HostResult {
    let pending = pending_lock().clone();
    let Some(pending) = pending else {
        return check_value("unavailable", Some(&PinResetError::CodeSpent));
    };
    let (server_url, user_id, token) = match bearer(http, now) {
        Ok(found) => found,
        Err(error) => return check_value("unavailable", Some(&error)),
    };
    if server_url != pending.server_url || user_id != pending.user_id {
        return check_value("unavailable", Some(&PinResetError::CodeSpent));
    }
    match pin_reset::verify(http, &server_url, &token, &pending.request_id, code) {
        Ok(_verified) => {
            *pending_lock() = None;
            // Invalidate any unlock already in flight before touching the client truth; the room
            // database write lock then serializes the clear with a client sign-in, and only the new
            // lock generation receives the reset proof.
            crate::account_gate::lock_room_unlocked();
            crate::bir_module::with_account_database(|db| {
                crate::client_session::clear_taxpayer_sign_in(db)
            })?;
            crate::owner_lock_module::record_pin_reset_proof();
            check_value("verified", None)
        }
        Err(error @ PinResetError::Refused { .. }) => {
            let outcome = match error {
                PinResetError::Refused { ref code, .. }
                    if code == "code_invalid" || code == "invalid_code" =>
                {
                    "wrong"
                }
                PinResetError::Refused { ref code, .. } if code == "code_expired" => "expired",
                PinResetError::Refused { ref code, .. }
                    if code == "too_many_tries" || code == "too_many_attempts" =>
                {
                    "expired"
                }
                _ => "unavailable",
            };
            if outcome != "wrong" {
                *pending_lock() = None;
            }
            check_value(outcome, Some(&error))
        }
        Err(error) => check_value("unavailable", Some(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_words_are_plain() {
        let error = PinResetError::Refused {
            code: "rate_limited".into(),
            message: "Too many reset codes were asked for.".into(),
            retry_after: None,
        };
        assert_eq!(error.sentence(), "Too many reset codes were asked for.");
    }
}
