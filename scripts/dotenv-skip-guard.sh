# Sourced (never executed) by the test-launch recipes after their own pins. `just` loads the
# repository .env into the recipe environment (justfile: `set dotenv-load`), and the app reads
# .env again at startup through bir_core::env_file::load_dotenv. Two doors, one list
# (scripts/test-guard-names.txt, shared with the Windows prologue):
#  1. every name on the list is UNSET here, so a value dotenv-load exported from .env never
#     reaches the test processes — a key already in the environment would make the app's own
#     read skip it, so the skip list alone was never enough (#751);
#  2. every name is listed in BIR_DOTENV_SKIP (names only, never values), so the app's own
#     .env read cannot put a removed key back or replace a pin. A caller's own names are kept.
# The four pins are re-applied here after the removals, so a .env cannot smuggle EBIR_TEST_ENV=0
# or BIR_SFTP_DRY_RUN=0 past a recipe either. A recipe that manages a listed name of its own
# (nsh-run-agent's mode-dependent BIR_AUTH_BYPASS, its GPUI_AGENT_TOKEN, a database path) names it
# in BIR_GUARD_KEEP before sourcing; kept names are left exactly as the recipe set them.
_bir_keep=" ${BIR_GUARD_KEEP:-} "
_bir_names=""
while IFS= read -r _bir_line || [ -n "$_bir_line" ]; do
    case "$_bir_line" in ''|\#*) continue ;; esac
    for _bir_name in $_bir_line; do
        _bir_names="$_bir_names $_bir_name"
        case "$_bir_keep" in
            *" $_bir_name "*) ;;
            *) unset "$_bir_name" ;;
        esac
    done
done < "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/test-guard-names.txt"
for _bir_pin in EBIR_TEST_ENV BIR_AUTH_BYPASS BIR_SFTP_DRY_RUN BUWIZ_NO_KEYCHAIN; do
    case "$_bir_keep" in
        *" $_bir_pin "*) ;;
        *) export "$_bir_pin=1" ;;
    esac
done
_bir_dotenv_skip="$(printf '%s' "${BIR_DOTENV_SKIP:-}" | tr ',[:space:]' ' ')"
for _bir_name in $_bir_names; do
    case " $_bir_dotenv_skip " in
        *" $_bir_name "*) ;;
        *) _bir_dotenv_skip="$_bir_dotenv_skip $_bir_name" ;;
    esac
done
BIR_DOTENV_SKIP="$(printf '%s' "$_bir_dotenv_skip" | tr -s '[:space:]' ',' | sed 's/^,*//; s/,*$//')"
export BIR_DOTENV_SKIP
unset _bir_dotenv_skip _bir_name _bir_names _bir_keep _bir_line _bir_pin BIR_GUARD_KEEP
