#!/bin/sh
# Stands in for `cargo` while nsh builds the guarded e2e agent host, so it carries the app's
# `agent` feature and `test-support` feature (agent control and the recipes' test-only invokes).
#
# The generated workspace (nsh/.nsh/rust) lists this crate with no features and nsh's CLI has no flag for one, but it runs the
# program named by $CARGO, and cargo takes `--features <dependency>/<feature>` for a dependency of the host it builds. Only a
# `cargo build` in that generated workspace is changed (the build of the crate itself, and every other command, pass through).
# Used by `just nsh-run-agent`; nothing else sets $CARGO. NSH_AGENT_PATCH_ONLY=1 only mirrors the
# generated workspace's NSH patch, for CI's cargo-tree proof.
real="${NSH_REAL_CARGO:-cargo}"
if [ "$1" = "build" ]; then
    for arg in "$@"; do
        # On Windows nsh names the manifest with either slash, even both (...\nsh\.nsh/rust\Cargo.toml): compare and
        # open it with forward slashes only, which every system's tools take.
        # shellcheck disable=SC1003
        case "$(printf '%s' "$arg" | tr '\\' '/')" in
            */.nsh/rust/Cargo.toml)
                # shellcheck disable=SC1003
                manifest="$(printf '%s' "$arg" | tr '\\' '/')"
                # The plug's crates name hexuria/nsh as Git dependencies. The generated workspace is its own workspace
                # root, so it has to redirect them to the app's checkout itself, or the host links a second NSH and the
                # window's listener never starts (no error). Upstream 0.8 does not carry the app crate's own [patch]
                # tables over; mirror the generated crates-io patch (already absolute paths to the one checkout) under
                # the plug's Git source.
                if ! grep -q '^\[patch\."https://github.com/hexuria/nsh"\]' "$manifest"; then
                    if ! grep -q '^\[patch\.crates-io\]' "$manifest"; then
                        echo "cargo-with-agent: $manifest has no [patch.crates-io] NSH table to mirror." >&2
                        exit 1
                    fi
                    awk '
                        /^\[patch\.crates-io\]/ { inpatch=1; print ""; print "[patch.\"https://github.com/hexuria/nsh\"]"; next }
                        inpatch && /^\[/ { inpatch=0 }
                        inpatch && /^nsh-/ { print }
                    ' "$manifest" >> "$manifest"
                fi
                shift
                if [ "${NSH_AGENT_PATCH_ONLY:-}" = 1 ]; then
                    exit 0
                fi
                exec "$real" build "$@" --features app_nsh_app_ebirforms/agent,app_nsh_app_ebirforms/test-support
                ;;
        esac
    done
fi
exec "$real" "$@"
