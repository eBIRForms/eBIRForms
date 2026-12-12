//! Client half of the account server's forgotten-owner-PIN reset (`buwiz-com` 03a6d6e0):
//! `POST /api/pin-reset/start` and `/verify` with the signed-in account's bearer token.
//! The PIN itself is never part of either request or answer.

use serde_json::{Value, json};

use crate::cloud_account::{CloudError, Http, HttpRequest};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinResetStarted {
    pub request_id: String,
    pub expires_in: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinResetVerified {
    pub device: String,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinResetError {
    /// The route is absent, not implemented, unreachable, unintelligible, or the credential is not accepted.
    Unavailable,
    /// The server refused with its contract's JSON error.
    Refused {
        code: String,
        message: String,
        retry_after: Option<i64>,
    },
}

impl PinResetError {
    pub fn sentence(&self) -> String {
        match self {
            Self::Unavailable => "PIN reset is not available yet. Try again later.".into(),
            Self::Refused {
                message,
                retry_after,
                ..
            } => {
                let message = message.trim();
                if !message.is_empty() {
                    return message.to_owned();
                }
                match retry_after {
                    Some(seconds) if *seconds > 0 => format!(
                        "Too many tries. Try again in {} minutes.",
                        ((seconds + 59) / 60).max(1)
                    ),
                    _ => "PIN reset is not available yet. Try again later.".into(),
                }
            }
        }
    }
}

fn post(
    http: &mut dyn Http,
    server_url: &str,
    path: &str,
    bearer: &str,
    body: Value,
) -> Result<(u16, Value), PinResetError> {
    let request = HttpRequest {
        method: "POST",
        url: format!("{}{}", server_url.trim_end_matches('/'), path),
        content_type: "application/json",
        bearer: Some(bearer.to_owned()),
        body: body.to_string(),
    };
    let response = http.exchange(&request).map_err(|error| match error {
        CloudError::Network(_)
        | CloudError::InvalidGrant
        | CloudError::TimedOut
        | CloudError::Url(_) => PinResetError::Unavailable,
        _ => PinResetError::Unavailable,
    })?;
    if response.status == 404 || response.status == 501 {
        return Err(PinResetError::Unavailable);
    }
    let value: Value =
        serde_json::from_str(&response.body).map_err(|_| PinResetError::Unavailable)?;
    if (400..=599).contains(&response.status) {
        let error = value.get("error").unwrap_or(&Value::Null);
        return Err(PinResetError::Refused {
            code: error
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            retry_after: error.get("retry_after").and_then(Value::as_i64),
        });
    }
    if response.status != 200 {
        return Err(PinResetError::Unavailable);
    }
    Ok((response.status, value))
}

/// Ask the account server to mail a reset code. `device_name` is presentation text only; it is never an identifier.
pub fn start(
    http: &mut dyn Http,
    server_url: &str,
    bearer: &str,
    device_name: Option<&str>,
) -> Result<PinResetStarted, PinResetError> {
    let body = match device_name.filter(|name| !name.trim().is_empty()) {
        Some(name) => json!({"device_name": name.trim()}),
        None => json!({}),
    };
    let (_, value) = post(http, server_url, "/api/pin-reset/start", bearer, body)?;
    let request_id = value
        .get("request_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let expires_in = value
        .get("expires_in")
        .and_then(Value::as_i64)
        .unwrap_or_default();
    if request_id.is_empty() || expires_in <= 0 {
        return Err(PinResetError::Unavailable);
    }
    Ok(PinResetStarted {
        request_id: request_id.to_owned(),
        expires_in,
    })
}

/// Check the mailed code. `verified` is true only for the contract's exact success answer.
pub fn verify(
    http: &mut dyn Http,
    server_url: &str,
    bearer: &str,
    request_id: &str,
    code: &str,
) -> Result<PinResetVerified, PinResetError> {
    let (_, value) = post(
        http,
        server_url,
        "/api/pin-reset/verify",
        bearer,
        json!({"request_id": request_id, "code": code}),
    )?;
    if value.get("verified").and_then(Value::as_bool) != Some(true) {
        return Err(PinResetError::Unavailable);
    }
    Ok(PinResetVerified {
        device: value
            .get("device")
            .and_then(Value::as_str)
            .unwrap_or("this device")
            .to_owned(),
        at: value.get("at").and_then(Value::as_i64).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud_account::HttpResponse;

    struct Fake {
        status: u16,
        body: String,
        seen: Option<HttpRequest>,
    }
    impl Http for Fake {
        fn exchange(&mut self, request: &HttpRequest) -> Result<HttpResponse, CloudError> {
            self.seen = Some(request.clone());
            Ok(HttpResponse {
                status: self.status,
                body: self.body.clone(),
            })
        }
    }

    #[test]
    fn start_posts_the_contract_without_a_device_identifier() {
        let mut http = Fake {
            status: 200,
            body: r#"{"request_id":"r1","expires_in":600}"#.into(),
            seen: None,
        };
        let started = start(
            &mut http,
            "http://server.test/",
            "access-secret",
            Some("Maya's Mac"),
        )
        .unwrap();
        assert_eq!(
            started,
            PinResetStarted {
                request_id: "r1".into(),
                expires_in: 600
            }
        );
        let seen = http.seen.unwrap();
        assert_eq!(
            (seen.method, seen.url.as_str()),
            ("POST", "http://server.test/api/pin-reset/start")
        );
        assert_eq!(
            serde_json::from_str::<Value>(&seen.body).unwrap(),
            json!({"device_name":"Maya's Mac"})
        );
        assert!(seen.bearer.is_some());
    }

    #[test]
    fn verify_requires_verified_true_and_posts_only_request_and_code() {
        let mut http = Fake {
            status: 200,
            body: r#"{"verified":true,"device":"Maya's Mac","at":12}"#.into(),
            seen: None,
        };
        let verified = verify(
            &mut http,
            "http://server.test",
            "access-secret",
            "r1",
            "246810",
        )
        .unwrap();
        assert_eq!(
            verified,
            PinResetVerified {
                device: "Maya's Mac".into(),
                at: 12
            }
        );
        assert_eq!(
            serde_json::from_str::<Value>(&http.seen.unwrap().body).unwrap(),
            json!({"request_id":"r1","code":"246810"})
        );

        let mut wrong_shape = Fake {
            status: 200,
            body: r#"{"verified":false}"#.into(),
            seen: None,
        };
        assert_eq!(
            verify(&mut wrong_shape, "http://server.test", "a", "r1", "1"),
            Err(PinResetError::Unavailable)
        );
    }

    #[test]
    fn a_missing_route_is_unavailable_and_a_refusal_keeps_plain_words() {
        let mut missing = Fake {
            status: 404,
            body: "{}".into(),
            seen: None,
        };
        assert_eq!(
            start(&mut missing, "http://server.test", "a", None),
            Err(PinResetError::Unavailable)
        );
        assert_eq!(
            PinResetError::Unavailable.sentence(),
            "PIN reset is not available yet. Try again later."
        );

        let mut limited = Fake { status: 429, body: r#"{"error":{"code":"rate_limited","message":"Too many reset codes were asked for. Try again later."}}"#.into(), seen: None };
        let error = start(&mut limited, "http://server.test", "a", None).unwrap_err();
        assert_eq!(
            error.sentence(),
            "Too many reset codes were asked for. Try again later."
        );
    }
}
