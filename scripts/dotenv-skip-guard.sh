# Sourced (never executed) by the test-launch recipes after their own pins and
# removals. `just` loads the repository .env into the recipe environment
# (justfile: `set dotenv-load`), and the app reads .env again at startup
# through bir_core::env_file::load_dotenv: a key a recipe removed would come
# back. This names every safety variable in BIR_DOTENV_SKIP (names only, never
# values), so that read skips them. A caller's own names are kept.
# GPUI_AGENT_ALLOW_REMOTE widens the headless control plane's bind; NSH_DESKTOP_TEST_MODE,
# EBIR_RELAXED_VALIDATION and BIR_PRINT_OVERRIDES change what the app validates and prints,
# so a .env must never smuggle them into a test either (#751).
_bir_dotenv_skip="$(printf '%s' "${BIR_DOTENV_SKIP:-}" | tr ',[:space:]' ' ')"
for _bir_name in \
    BUWIZ_NO_KEYCHAIN EBIR_TEST_ENV BIR_AUTH_BYPASS BIR_SFTP_DRY_RUN \
    GPUI_AGENT GPUI_AGENT_TOKEN GPUI_AGENT_ADDR BIR_DATABASE_PATH \
    BIR_SFTP_LIVE BIR_SFTP_HOST BIR_SFTP_PORT BIR_SFTP_USERNAME \
    BIR_SFTP_PASSWORD BIR_SFTP_ACCEPT_ANY_HOST_KEY BIR_SFTP_USER \
    BIR_SFTP_FOLDER BIR_SFTP_HOST_KEY_SHA256 BIR_RELAY_URL \
    BUWIZ_RELAY_SEND BUWIZ_SERVER_URL BUWIZ_ACCOUNT_URL \
    SIMCTL_CHILD_BIR_SFTP_LIVE SIMCTL_CHILD_BIR_SFTP_HOST SIMCTL_CHILD_BIR_SFTP_PORT \
    SIMCTL_CHILD_BIR_SFTP_USERNAME SIMCTL_CHILD_BIR_SFTP_PASSWORD \
    SIMCTL_CHILD_BIR_SFTP_ACCEPT_ANY_HOST_KEY SIMCTL_CHILD_BIR_SFTP_USER \
    SIMCTL_CHILD_BIR_SFTP_FOLDER SIMCTL_CHILD_BIR_SFTP_HOST_KEY_SHA256 \
    SIMCTL_CHILD_BIR_RELAY_URL \
    SIMCTL_CHILD_BUWIZ_RELAY_SEND SIMCTL_CHILD_BUWIZ_SERVER_URL \
    SIMCTL_CHILD_BUWIZ_ACCOUNT_URL SIMCTL_CHILD_BIR_AUTH_BYPASS \
    SIMCTL_CHILD_BIR_DATABASE_PATH SIMCTL_CHILD_BUWIZ_NO_KEYCHAIN \
    SIMCTL_CHILD_EBIR_TEST_ENV SIMCTL_CHILD_BIR_SFTP_DRY_RUN \
    GPUI_AGENT_ALLOW_REMOTE NSH_DESKTOP_TEST_MODE EBIR_RELAXED_VALIDATION \
    BIR_PRINT_OVERRIDES SIMCTL_CHILD_GPUI_AGENT_ALLOW_REMOTE \
    SIMCTL_CHILD_NSH_DESKTOP_TEST_MODE SIMCTL_CHILD_EBIR_RELAXED_VALIDATION \
    SIMCTL_CHILD_BIR_PRINT_OVERRIDES
do
    case " $_bir_dotenv_skip " in
        *" $_bir_name "*) ;;
        *) _bir_dotenv_skip="$_bir_dotenv_skip $_bir_name" ;;
    esac
done
BIR_DOTENV_SKIP="$(printf '%s' "$_bir_dotenv_skip" | tr -s '[:space:]' ',' | sed 's/^,*//; s/,*$//')"
export BIR_DOTENV_SKIP
unset _bir_dotenv_skip _bir_name
