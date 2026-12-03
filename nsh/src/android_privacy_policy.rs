//! Android app-switcher privacy policy: normal and release runs secure the window. A test environment
//! keeps that protection too unless it explicitly asks for captures.

/// Whether `FLAG_SECURE` belongs on the activity window. `EBIR_TEST_ENV` alone does not ask for captures;
/// `BIR_ANDROID_CAPTURES` does. Every other run is protected.
pub(crate) fn secure_window_wanted(test_environment: bool, captures: bool) -> bool {
    !(test_environment && captures)
}

#[cfg(test)]
mod tests {
    use super::secure_window_wanted;

    #[test]
    fn only_an_explicit_capture_test_leaves_the_window_capturable() {
        assert!(secure_window_wanted(false, false));
        assert!(secure_window_wanted(false, true));
        assert!(secure_window_wanted(true, false));
        assert!(!secure_window_wanted(true, true));
    }
}
