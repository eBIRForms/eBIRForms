//! Proving that the device's owner is present, through the OS's own prompt and never a password box of ours.
//!
//! The interface is fixed in features/accounts-and-lock/OS-LOGIN-INTERFACE.md (PLAN.md §A.3.1, §B.6, §E.1–E.3).
//! - The Apple half (`apple.rs`) is ios-submission's.
//! - The Windows half (`windows.rs`) is ms-store-submission's.
//!
//! The module is inert until A3a-2 registers the host verbs `owner_check` and `prove_owner` and calls it.
//!
//! Rules:
//! - Every call blocks. The caller runs it on a fresh thread of its own, as `mac_login` does, so the engine
//!   thread never waits.
//! - In a test environment every call answers `None` / `Unavailable` without asking the OS.
//! - One `info!` line per call.

use nsh_core::prelude::*;

// The Windows half's pure rules (window choice, answer mapping) are tested on every OS; its OS calls are
// `#[cfg(windows)]` inside it.
#[cfg(any(windows, test))]
mod windows;

// The same for the Apple half: its LAError mapping is tested on every OS; its OS calls are macOS and iOS only, the
// targets that link objc2-local-authentication.
#[cfg(any(target_os = "macos", target_os = "ios", test))]
mod apple;

/// The app's main window title: nsh/nsh.json `window.title`, the value the kit gives the window, set by the build
/// script (build.rs), which stops the build unless it is a non-empty, one-line string. Never a second copy of the
/// string (PLAN W4). A3a-2 passes it to `prove_owner`, so the sheet belongs to the main window and never to a print
/// preview (titled with the taxpayer).
pub const APP_WINDOW_TITLE: &str = env!("APP_WINDOW_TITLE");

/// What this device can do to prove its owner, checked without prompting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)] // variants are constructed only on their OS targets
pub enum OwnerCheck {
    /// macOS, iOS, iPadOS: LAContext `.deviceOwnerAuthentication` can be evaluated
    /// (Touch ID, Face ID or the device's password/passcode, in the system's own sheet).
    DeviceOwner,
    /// Windows: `UserConsentVerifier::CheckAvailabilityAsync` answered `Available`.
    WindowsHello,
    /// Nothing usable: Linux, Android (until its kit route), Windows without Hello,
    /// an Apple device with no passcode set, or the test environment.
    None,
}

/// Which biometric unlock this device can offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)] // variants are constructed only on their OS targets
pub enum BiometricKind {
    FaceId,
    TouchId,
    WindowsHello,
    None,
}

/// The biometric offer, checked without prompting. Apple's policy-domain state is opaque bytes: the app stores
/// them when the switch is turned on and compares them before every later offer, so a newly enrolled face or
/// fingerprint never widens unlock.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BiometricCheck {
    pub kind: BiometricKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apple_domain_state: Option<Vec<u8>>,
}

impl BiometricCheck {
    pub fn none() -> Self {
        Self {
            kind: BiometricKind::None,
            apple_domain_state: None,
        }
    }
}

/// The answer to one prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)] // variants are constructed only on their OS targets
pub enum OwnerCheckResult {
    /// The OS says the device's owner is present.
    Verified,
    /// The person cancelled the system sheet. The caller shows nothing new.
    Cancelled,
    /// Too many tries at the OS level (Apple biometry lockout, Hello RetriesExhausted).
    LockedOut,
    /// Not available after all (it changed since `owner_check()`, no window to own the
    /// prompt, a device busy, or any other error). The caller falls back to its page's
    /// own path: support text on the legacy unlock, the email code for Forgot PIN.
    Unavailable,
}

/// What `prove_owner` would use on this device, with no prompt.
///
/// Blocking, and not cheap on Windows: `CheckAvailabilityAsync` loads the credential providers (tens of ms, over a
/// second when cold). The caller runs it on a fresh thread and reads it once per page visit, never per render.
pub fn owner_check() -> OwnerCheck {
    let answer = owner_check_with(!os_prompts_allowed(), platform_owner_check);
    tracing::info!(?answer, "os_login owner_check");
    answer
}

/// Asks the OS to prove the device's owner is present, once, with `reason` as the sheet's text. Blocks until the
/// person answers.
///
/// `window_title` is the exact title of the window that owns the sheet: the app's main window, [`APP_WINDOW_TITLE`]. Windows: `RequestVerificationForWindowAsync`, owned by our NSH window with that title, never the print
/// preview (`windows.rs`); no such window, no prompt. Other targets ignore it.
pub fn prove_owner(reason: &str, window_title: &str) -> OwnerCheckResult {
    let answer = prove_owner_with(!os_prompts_allowed(), || {
        platform_prove_owner(reason, window_title)
    });
    tracing::info!(?answer, "os_login prove_owner");
    answer
}

/// What biometric unlock this device can offer, with no prompt. Blocking, as `owner_check` is; never call it on
/// the engine thread.
pub fn biometric_check() -> BiometricCheck {
    let answer = if !os_prompts_allowed() {
        BiometricCheck::none()
    } else {
        platform_biometric_check()
    };
    tracing::info!(kind = ?answer.kind, has_domain_state = answer.apple_domain_state.is_some(), "os_login biometric_check");
    answer
}

/// Ask only for the device's enrolled biometry, never its passcode. This is the unlock path; Forgot PIN uses
/// [`prove_owner`], which may use the passcode where the OS offers it.
pub fn prove_biometric(reason: &str, window_title: &str) -> OwnerCheckResult {
    let answer = if !os_prompts_allowed() {
        OwnerCheckResult::Unavailable
    } else {
        platform_prove_biometric(reason, window_title)
    };
    tracing::info!(?answer, "os_login prove_biometric");
    answer
}

/// Explicit proof-only opt-in inside the otherwise safe test environment. Without it every OS prompt is inert;
/// with `EBIR_TEST_OS_LOGIN=1` a simulator/device proof can exercise the real OS sheet while every filing safety
/// setting stays on. This is never read as permission outside `EBIR_TEST_ENV`.
fn test_os_prompts_enabled(value: Option<&str>) -> bool {
    matches!(value, Some("1" | "true" | "yes" | "on"))
}

fn os_prompts_allowed() -> bool {
    !crate::door::test_environment()
        || test_os_prompts_enabled(std::env::var("EBIR_TEST_OS_LOGIN").ok().as_deref())
}

/// The test-environment rule, apart from the OS: a test environment never reaches `ask`.
fn owner_check_with(test_environment: bool, ask: impl FnOnce() -> OwnerCheck) -> OwnerCheck {
    if test_environment {
        OwnerCheck::None
    } else {
        ask()
    }
}

fn prove_owner_with(
    test_environment: bool,
    ask: impl FnOnce() -> OwnerCheckResult,
) -> OwnerCheckResult {
    if test_environment {
        OwnerCheckResult::Unavailable
    } else {
        ask()
    }
}

#[cfg(windows)]
fn platform_biometric_check() -> BiometricCheck {
    if matches!(self::windows::owner_check(), OwnerCheck::WindowsHello) {
        BiometricCheck {
            kind: BiometricKind::WindowsHello,
            apple_domain_state: None,
        }
    } else {
        BiometricCheck::none()
    }
}

#[cfg(windows)]
fn platform_prove_biometric(reason: &str, window_title: &str) -> OwnerCheckResult {
    self::windows::prove_owner(reason, window_title)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn platform_biometric_check() -> BiometricCheck {
    self::apple::biometric_check()
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn platform_prove_biometric(reason: &str, _window_title: &str) -> OwnerCheckResult {
    self::apple::prove_biometric(reason)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "ios")))]
fn platform_biometric_check() -> BiometricCheck {
    BiometricCheck::none()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "ios")))]
fn platform_prove_biometric(_reason: &str, _window_title: &str) -> OwnerCheckResult {
    OwnerCheckResult::Unavailable
}

#[cfg(windows)]
fn platform_owner_check() -> OwnerCheck {
    self::windows::owner_check()
}

#[cfg(windows)]
fn platform_screen_locked() -> bool {
    self::windows::screen_locked()
}

#[cfg(not(windows))]
fn platform_screen_locked() -> bool {
    false
}

#[cfg(windows)]
fn platform_prove_owner(reason: &str, window_title: &str) -> OwnerCheckResult {
    self::windows::prove_owner(reason, window_title)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn platform_owner_check() -> OwnerCheck {
    self::apple::owner_check()
}

// The sheet is the system's own on Apple: it needs no window of ours.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn platform_prove_owner(reason: &str, _window_title: &str) -> OwnerCheckResult {
    self::apple::prove_owner(reason)
}

// Every other target: Linux, Android (until its kit route).
#[cfg(not(any(windows, target_os = "macos", target_os = "ios")))]
fn platform_owner_check() -> OwnerCheck {
    OwnerCheck::None
}

#[cfg(not(any(windows, target_os = "macos", target_os = "ios")))]
fn platform_prove_owner(_reason: &str, _window_title: &str) -> OwnerCheckResult {
    OwnerCheckResult::Unavailable
}

/// The OS-owner proof the legacy unlock page calls. Both methods are async at the module boundary: the OS prompt never
/// waits on the app's main thread, and neither prompt nor result names an account or a TIN.
#[module]
pub struct OsLogin;

fn owner_check_word(check: OwnerCheck) -> &'static str {
    match check {
        OwnerCheck::DeviceOwner => "device_owner",
        OwnerCheck::WindowsHello => "windows_hello",
        OwnerCheck::None => "none",
    }
}

fn owner_result_word(result: OwnerCheckResult) -> &'static str {
    match result {
        OwnerCheckResult::Verified => "verified",
        OwnerCheckResult::Cancelled => "cancelled",
        OwnerCheckResult::LockedOut => "locked_out",
        OwnerCheckResult::Unavailable => "unavailable",
    }
}

#[module]
impl OsLogin {
    /// What this device can use for "Use this computer's login", without prompting.
    pub async fn owner_check() -> String {
        owner_check_word(owner_check()).to_owned()
    }

    /// Ask the system once. `reason` is shown by the OS sheet; the window title owns the sheet on Windows.
    pub async fn prove_owner(reason: String) -> String {
        owner_result_word(prove_owner(&reason, APP_WINDOW_TITLE)).to_owned()
    }

    /// Whether Windows says this session is locked now; false everywhere else. This is a state query, never an OS prompt.
    pub async fn screen_locked() -> bool {
        platform_screen_locked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_environment_never_asks_the_os() {
        let mut asked = false;
        assert_eq!(
            owner_check_with(true, || {
                asked = true;
                OwnerCheck::WindowsHello
            }),
            OwnerCheck::None
        );
        assert_eq!(
            prove_owner_with(true, || {
                asked = true;
                OwnerCheckResult::Verified
            }),
            OwnerCheckResult::Unavailable
        );
        assert!(!asked);
    }

    #[test]
    fn the_test_prompt_override_is_exact_and_off_by_default() {
        assert!(!test_os_prompts_enabled(None));
        for yes in ["1", "true", "yes", "on"] {
            assert!(test_os_prompts_enabled(Some(yes)), "{yes}");
        }
        for no in ["", "0", "false", "TRUE", "2"] {
            assert!(!test_os_prompts_enabled(Some(no)), "{no:?}");
        }
    }

    #[test]
    fn outside_a_test_environment_the_os_answer_is_the_answer() {
        assert_eq!(
            owner_check_with(false, || OwnerCheck::WindowsHello),
            OwnerCheck::WindowsHello
        );
        assert_eq!(
            prove_owner_with(false, || OwnerCheckResult::LockedOut),
            OwnerCheckResult::LockedOut
        );
    }

    #[test]
    fn the_page_reads_snake_case_words() {
        let word = |value: serde_json::Value| value.as_str().unwrap_or_default().to_owned();
        assert_eq!(
            word(serde_json::json!(OwnerCheck::WindowsHello)),
            "windows_hello"
        );
        assert_eq!(
            word(serde_json::json!(OwnerCheck::DeviceOwner)),
            "device_owner"
        );
        assert_eq!(word(serde_json::json!(OwnerCheck::None)), "none");
        assert_eq!(
            word(serde_json::json!(OwnerCheckResult::Verified)),
            "verified"
        );
        assert_eq!(
            word(serde_json::json!(OwnerCheckResult::Cancelled)),
            "cancelled"
        );
        assert_eq!(
            word(serde_json::json!(OwnerCheckResult::LockedOut)),
            "locked_out"
        );
        assert_eq!(
            word(serde_json::json!(OwnerCheckResult::Unavailable)),
            "unavailable"
        );
    }

    #[test]
    fn the_main_window_title_comes_from_nsh_json() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../nsh.json")).expect("nsh.json is JSON");
        assert_eq!(
            config
                .pointer("/window/title")
                .and_then(serde_json::Value::as_str),
            Some(APP_WINDOW_TITLE)
        );
        assert!(!APP_WINDOW_TITLE.is_empty());
    }

    #[test]
    fn os_login_has_no_password_input() {
        // The module draws no text field and never takes a password: none of the Windows password-box calls, and
        // not the old crate that made them. Comment lines may name them; code may not.
        let banned = [
            ["Cred", "UI"].concat(),
            ["Logon", "User"].concat(),
            ["robius", "_authentication"].concat(),
            ["Text", "Field"].concat(),
            ["Secure", "Text"].concat(),
            // WinRT's own user name and password prompt, in the same Security_Credentials_UI feature as Hello.
            ["Credential", "Picker"].concat(),
            ["Cred", "Pack"].concat(),
            // Apple: `.deviceOwnerAuthentication` is the owner proof, and the exact
            // `DeviceOwnerAuthenticationWithBiometrics` policy is the biometric-only unlock. No other `With` policy
            // (watch or companion) is allowed. AppKit's and UIKit's password fields are caught by "TextField" above.
        ];
        let apple_with = ["DeviceOwnerAuthentication", "With"].concat();
        let biometric_only = ["DeviceOwnerAuthentication", "With", "Biometrics"].concat();
        for source in [
            include_str!("os_login.rs"),
            include_str!("os_login/windows.rs"),
            include_str!("os_login/apple.rs"),
        ] {
            for line in source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
            {
                for word in &banned {
                    assert!(
                        !line.contains(word.as_str()),
                        "os_login code must not use {word}: {line}"
                    );
                }
                let without_biometric = line.replace(biometric_only.as_str(), "");
                assert!(
                    !without_biometric.contains(apple_with.as_str()),
                    "os_login code must not use an Apple companion or password-owner policy: {line}"
                );
            }
        }
    }
}
