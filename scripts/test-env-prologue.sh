# Sourced (never executed) by the TEST recipes before anything else: the opposite of a deny list.
# Everything in the environment that is not on scripts/test-env-passthrough.txt is REMOVED, so a
# developer's .env — loaded into every recipe by just's `set dotenv-load` — cannot reach the test
# processes whether the name is known-dangerous or not (#751). Then this prologue sets what every
# test recipe shares: the four safety pins, and a fresh temporary home and data folder on every
# platform, so a test can neither read nor write the developer's real data. BIR_TEST_REAL_HOME keeps
# the real home for the recipe's own toolchain paths; it is a path, never a secret.
_bir_real_home="$HOME"
_bir_pass=""
_bir_prefixes=""
while IFS= read -r _bir_line || [ -n "$_bir_line" ]; do
    case "$_bir_line" in ''|\#*) continue ;; esac
    _bir_name="${_bir_line%% *}"
    case "$_bir_name" in
        *\*) _bir_prefixes="$_bir_prefixes ${_bir_name%\*}" ;;
        *) _bir_pass="$_bir_pass $_bir_name" ;;
    esac
done < "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/test-env-passthrough.txt"
_bir_pass="$_bir_pass "
for _bir_var in $(env | cut -d= -f1); do
    case "$_bir_pass" in
        *" $_bir_var "*) continue ;;
    esac
    _bir_drop=1
    for _bir_prefix in $_bir_prefixes; do
        case "$_bir_var" in
            "$_bir_prefix"*) _bir_drop=0 ;;
        esac
    done
    if [ "$_bir_drop" = 1 ]; then unset "$_bir_var" 2>/dev/null || true; fi
done
_bir_tmp="$(mktemp -d)"
export HOME="$_bir_tmp" XDG_DATA_HOME="$_bir_tmp/.local/share"
export BIR_TEST_REAL_HOME="$_bir_real_home"
[ -n "${CARGO_HOME:-}" ] || export CARGO_HOME="$_bir_real_home/.cargo"
[ -n "${RUSTUP_HOME:-}" ] || export RUSTUP_HOME="$_bir_real_home/.rustup"
export EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 BUWIZ_NO_KEYCHAIN=1
# A test binary that spawns the app must never pick .env names up from disk either: the skip list names
# everything the guard owns, so the app's own load_dotenv skips them even where EBIR_TEST_ENV is absent.
_bir_skip=""
while IFS= read -r _bir_line; do
    case "$_bir_line" in ''|\#*) continue ;; esac
    _bir_skip="$_bir_skip $_bir_line"
done < "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/test-guard-names.txt"
export BIR_DOTENV_SKIP="$(printf '%s' "$_bir_skip" | tr -s '[:space:]' ',' | sed 's/^,*//; s/,*$//')"
unset _bir_drop _bir_line _bir_name _bir_pass _bir_prefix _bir_prefixes _bir_tmp _bir_var _bir_real_home
