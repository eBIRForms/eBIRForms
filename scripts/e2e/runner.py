"""End-to-end suites for the app, run through gpui-agent recipes, the same on every platform.

    python3 scripts/e2e <target> [suite] [options]      (or: just e2e <target> [suite] [options])
    python3 scripts/e2e check [suite|all]               (no app: every recipe of the suite is checked)

<target> is macos, linux, windows, ios (the Simulator) or android (the emulator). A run:

1. checks the suite (every recipe file parses, its params are supplied, the safety rules below hold);
2. starts the app with `just nsh-run-agent <target> <scratch db>` (a debug build, dry run, no keychain), a token it
   makes itself unless GPUI_AGENT_TOKEN is set, never printed;
3. waits for the window's control plane (GPUI_AGENT_ADDR, default 127.0.0.1:17421); a plain run proves the data plane
   at once, while a mock run proves it after sign-in and before the first recipe outside that boundary;
4. runs each recipe of the suite with `gpui-agent recipe run`, the variant for the form factor the app reports
   (phone or desktop; the target's own variant, e.g. linux or android, where one exists), its generated ids read
   from a snapshot first;
5. writes OUT/report.json, OUT/report.md and OUT/run.log: per recipe pass / fail, time, the failing step and its
   error, a screenshot and the tree on failure. OUT is ~/BuwizNsh/evidence/e2e/<target>-<time> unless --out.

Everything goes through gpui-agent: no OS input, no fixed coordinates. Typing at a person's pace is the recipe's own
`key_delay_ms` (gpui-agent-cli 0.4.1); the software keyboard is the `system-keyboard` node a host with feature
`software_keyboard` puts in the tree. A recipe that needs either runs its `fallback` on an older client or host, or
is reported as "needs ...", never silently passed.

Safety, enforced here (on every word of a step, camelCase split, and again on ids resolved from the tree):
- a recipe whose steps press Queue / Send / Submit / File (or invoke a send) must be marked "send" in its suite, and
  runs only with --allow-send (without it, it is "skipped (needs --allow-send)", never failed), in a dry-run test
  environment (EBIR_TEST_ENV=1, BIR_SFTP_DRY_RUN=1, no BIR_SFTP_LIVE), against an app whose app.info says
  "database": "test"; with --no-launch no recipe runs against any other app;
- no step types, sets, pastes or keys into a password, PIN, passcode, secret, token, OTP / TOTP or code box, or
  presses the software keyboard's keys; the exceptions are mock mode's exact runner-generated `$code_N` typed into
  exactly `gate-code-boxes`, its invented PIN fixtures in their pinned boxes, and its invented legacy recovery key
  in exactly the two legacy recovery-key boxes;
- Continue / Resend on a sign-in screen only in a recipe marked "sign_in", in an app this run launched, against an
  account server on this machine (a debug build's default is the local mock);
- the app's environment has none of the live SFTP or relay variables (BIR_SFTP_HOST, _PASSWORD, ... BIR_RELAY_URL);
- the token is masked in run.log, the receipts, the failure trees and app.log;
- afterwards the app is stopped (on the Simulator or emulator too), the scratch database removed, a mock run's own
  pinned sign-in files removed, and a mock-written Android dev.env restored or removed.
"""
import argparse
import base64
import datetime as dt
from contextlib import contextmanager
import hashlib
import importlib.util
import json
import math
import os
import re
import secrets
import shlex
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import unicodedata
import urllib.error
import urllib.request
from pathlib import Path, PurePosixPath, PureWindowsPath

if __package__:
    from . import proof_checks  # noqa: E402
    from . import wait_hints  # noqa: E402
else:
    def sibling_module(name):
        """Load one runner sibling by path: spec-from-file loaders do not put scripts/e2e on sys.path."""
        path = Path(__file__).resolve().with_name(name + ".py")
        spec = importlib.util.spec_from_file_location("e2e_" + name, path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module

    proof_checks = sibling_module("proof_checks")  # noqa: E402
    wait_hints = sibling_module("wait_hints")  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
RECIPES = ROOT / "agent-recipes"
SUITES = RECIPES / "e2e"
# The guarded e2e runner uses the test-support schema: it is the only schema
# that offers destructive fixtures such as device.fresh. The general recipe
# schema (bir.schema.json) does not.
SCHEMA = RECIPES / "bir-test.schema.json"
TARGETS = ("macos", "linux", "windows", "ios", "android")
SKIPPED_ALLOW_SEND = "skipped (needs --allow-send)"
SUCCESS_STATUSES = ("pass", "skipped", SKIPPED_ALLOW_SEND)
DEFAULT_ADDR = "127.0.0.1:17421"
LINUX_NARROW_WINDOW = (420, 844)
# The development app's id on Android and on the iOS Simulator: `nsh run` installs it under nsh.json's `id`.
ANDROID_HOST = "dev.goldcoders.bir"
# The Android development build's guarded test database (EBIR_TEST_ENV): a fresh run removes it.
ANDROID_TEST_DB = "files/nsh/dev.goldcoders.bir/test-data/bir_data.db"
ANDROID_TEST_ACCOUNT = "files/nsh/dev.goldcoders.bir/test-data/buwiz-cloud-account.json"
ANDROID_TEST_PENDING = "files/nsh/dev.goldcoders.bir/test-data/buwiz-pending-sign-in.json"
ANDROID_DEV_ENV_DIR = "files/nsh/dev.goldcoders.bir"
ANDROID_DEV_ENV = ANDROID_DEV_ENV_DIR + "/dev.env"

SEND_WORDS = {"queue", "send", "submit", "file", "filing"}
SECRET_WORDS = {"password", "passcode", "pin", "secret", "token", "otp", "totp", "recovery"}
# A secret word with a prefix in one word: newpin, confirmpin, oldpasscode, adminotp, newcode.
SECRET_WORD = re.compile(r"(new|old|confirm|current|repeat|admin|setup)?(pins?|passcodes?|passwords?|otp|totp)"
                         r"|(new|old|confirm|current|repeat|admin|setup)codes?")
# Screens that talk to the account server: every action there is a sign-in step.
SIGN_IN_PREFIXES = {"gate", "auth"}
# A code box is a secret too (the email sign-in code, an authenticator's): "code" then one of these words.
CODE_BOX_WORDS = {"box", "boxes", "cell", "cells"}
# ... or one of these, then "code" (a node's name: "Authenticator code", "6-digit code", "Verification code").
CODE_KIND_WORDS = {"authenticator", "verification", "security", "confirmation", "login", "email", "sign", "time",
                   "digit", "access", "one"}
SIGN_IN_WORDS = {"gate", "signin", "login", "auth"}
# A recipe marked sign_in is only the account-gate boundary: observation and ordinary presses/typing there, never the
# app's filing or data planes. Every targeted step must stay on these prefixes, the explicitly listed setup ids,
# or the observation-only frame proof.
SIGN_IN_RECIPE_OPS = {"click", "press", "type", "key", "assert", "wait_until", "scroll", "viewport", "system"}
# An entry marked "observe" may only frame and read the window. It never writes app data, so in rooms mode it may
# run before sign-in has opened the account room (the post-sign-in database proof still precedes every writing recipe).
OBSERVE_RECIPE_OPS = {"assert", "wait_until", "viewport"}
SIGN_IN_RECIPE_PREFIXES = ("gate-", "sign-in-")
# The local sign-in TIN is not a code or password; a sign_in recipe may drive it with invented digits only.
SIGN_IN_RECIPE_PUBLIC_IDS = ("auth-tin",)
# The first-run page's own ids (nsh/screens/auth/Setup.tsx). The containers hold writing children: press/click,
# long_press/scroll may never act on one because gpui-agent's `--within` or virtual delivery can hit a child; assert
# and wait_until may only observe them. The leaf ids here do not write. `setup-solo` is the one setup-writing control
# a mock sign-in recipe may press: it names no secret. A suite that needs that one choice to finish first-run setup
# seeds exactly one fixture taxpayer (`plant: legacy-fixture`); without one it only opens taxpayer creation.
# `setup-pin-submit` writes a PIN and `setup-key-done` completes that secret flow, so both stay outside.
SIGN_IN_SETUP_CONTAINERS = ("setup-root", "setup-card", "setup-pin-card", "setup-key-card", "setup-taxpayer")
SIGN_IN_SETUP_ACTING_IDS = ("setup-helpdesk", "setup-admin-pin", "setup-back", "setup-key")
SIGN_IN_SETUP_FORBIDDEN_IDS = ("setup-pin-submit", "setup-key-done", "setup-change-confirm-btn", "setup-change-pin",
                               "setup-solo-card", "setup-helpdesk-card")
SIGN_IN_SETUP_SOLO = "setup-solo"
SIGN_IN_SETUP_IDS = SIGN_IN_SETUP_CONTAINERS + SIGN_IN_SETUP_ACTING_IDS + (SIGN_IN_SETUP_SOLO,)
# `frame` may only be observed: it is the proof that setup finished, never a surface a sign_in recipe acts on.
SIGN_IN_COMPLETION_IDS = ("frame",)
# Account sign-in, device-admin setup, or the owner lock may ask for this device's owner PIN before setup
# or migration, and a returning account may meet the owner lock after the email code. The account sign-in boundary
# includes owner-PIN creation/unlock and the mock client sign-in it can offer on a lock page. Mock mode supplies
# one invented run-only fixture; the real press path stays inside the sign-in boundary, and no person's PIN is used.
SIGN_IN_OWNER_PIN_IDS = (
    "set-pin-page", "set-pin-first", "set-pin-again", "set-pin-done", "set-pin-error",
    "owner-lock-page", "owner-lock-pin",
)
SIGN_IN_CLIENT_IDS = ("lock-client-sign-in", "sign-in", "auth-tin", "auth-tp-pin", "auth-submit",
                      "auth-owner-pin-return")
# gpui-agent's recipe `type` op carries target and text (plus delivery/expect_fingerprint); RecipeStep adds id,
# needs and screenshot, and gpui-agent-cli 0.4.1 adds key_delay_ms. line/words and the parser-ambiguity metadata are
# this runner's own `.wants` reading.
TYPE_STEP_FIELDS = {"op", "target", "text", "delivery", "expect_fingerprint", "id", "needs", "screenshot",
                    "key_delay_ms", "line", "words", "tokens", "has_backslash", "has_non_ascii_whitespace",
                    "has_control_character"}
# The Buwiz account gate's own root testID (nsh/screens/auth/Gate.tsx). A mock-mode run must start there.
SIGN_IN_GATE_NODE = "gate-root"
# Nodes that prove a mock run reached a screen beyond that gate before the gate itself appeared.
PAST_SIGN_IN_GATE_NODES = ("setup-root", "home", "sign-in")
# Ops that put text or keys into a box.
TYPING_OPS = {"type", "set_value", "paste", "key"}
# Step fields that are what is typed or expected, not what is acted on.
VALUE_FIELDS = {"text", "value", "id", "needs", "screenshot", "key_delay_ms", "timeout_ms", "op", "line", "words",
              "tokens", "has_backslash", "has_non_ascii_whitespace", "has_control_character"}
# The variables that point the app at a real SFTP server or relay: never in a run's environment. The app stays in dry
# run under the runner anyway (its own guard), but the live host and its password must not reach the process.
LIVE_SEND_VARS = ("BIR_SFTP_LIVE", "BIR_SFTP_HOST", "BIR_SFTP_PORT", "BIR_SFTP_USERNAME", "BIR_SFTP_PASSWORD",
                  "BIR_SFTP_ACCEPT_ANY_HOST_KEY", "BIR_SFTP_USER", "BIR_SFTP_FOLDER",
                  "BIR_SFTP_HOST_KEY_SHA256", "BIR_RELAY_URL", "BUWIZ_RELAY_SEND")
# The account server a debug build signs in to: unset, it is the local mock (http://localhost:3008).
ACCOUNT_VARS = ("BUWIZ_SERVER_URL", "BUWIZ_ACCOUNT_URL")
# The two files that can carry a sign-in or a half-finished sign-in between runs. In mock mode they are pinned beside
# the run's own database, so the app's dotenv cannot restore a shared path from the repository's .env.
ACCOUNT_FILE_VAR = "BUWIZ_CLOUD_ACCOUNT_FILE"
PENDING_FILE_VAR = "BUWIZ_PENDING_SIGN_IN_FILE"
ACCOUNT_STATE_VARS = (ACCOUNT_FILE_VAR, PENDING_FILE_VAR)
# `--accounts mock` uses the mock's own fixed port, as the Android development scripts do. It has no health or
# version route, so a listener already there cannot be identified as another mock and is never shared.
MOCK_ACCOUNT_PORT = 3008
MOCK_ACCOUNT_ADDR = f"127.0.0.1:{MOCK_ACCOUNT_PORT}"
MOCK_ACCOUNT_URL = f"http://{MOCK_ACCOUNT_ADDR}"
# The line mock_account prints after its own listener is bound (crates/bir-core/src/bin/mock_account.rs). The summary
# in parentheses follows this prefix; it is the only identity the server has, because it serves no health route.
MOCK_ACCOUNT_LISTENING = f"[mock-account] listening on {MOCK_ACCOUNT_URL}"
MOCK_ACCOUNT_FIRST_CODE = 246810
MOCK_ACCOUNT_CODE_COUNT = 8
# Runner-owned steps a suite may explicitly allow. They are never recipe operations: the runner performs them itself,
# inside the same evidence log and report boundary as a recipe.
RUNNER_STEP_END_MOCK_SESSION = "end-mock-session"
RUNNER_STEP_AWAIT_MOCK_RELAY_SUBMISSION = "await-mock-relay-submission"
RUNNER_STEP_ASSERT_PIN_RESET_MAILS = "assert-mock-pin-reset-mails"
RUNNER_STEP_ASSERT_MOCK_RELAY_COUNT = "assert-mock-relay-count"
RUNNER_STEP_SET_MOCK_DETAILS = "set-mock-details"
RUNNER_STEP_MOCK_TIN_MAIL = "mock-tin-mail"
RUNNER_STEP_MOCK_COPY = "mock-copy"
RUNNER_STEPS = {RUNNER_STEP_END_MOCK_SESSION, RUNNER_STEP_AWAIT_MOCK_RELAY_SUBMISSION, RUNNER_STEP_ASSERT_PIN_RESET_MAILS, RUNNER_STEP_ASSERT_MOCK_RELAY_COUNT, RUNNER_STEP_SET_MOCK_DETAILS, RUNNER_STEP_MOCK_TIN_MAIL, RUNNER_STEP_MOCK_COPY}
MOCK_RELAY_LISTENING = "[mock-relay] listening on "
# The invented app-store review account and the public half of the offline key that signs mock_account's relay trust
# list (crates/bir-core/src/mock_account.rs). Loopback/test-only; never production's account or key.
MOCK_REVIEW_ACCOUNT = "account-review@example.com"
MOCK_TRUST_KEY = "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw"
ACCOUNTS_ENV = "E2E_ACCOUNTS"
MOCK_ACCOUNT_URL_ENV = "E2E_MOCK_ACCOUNT_URL"
TEST_ACCOUNT_EMAIL = "jane@buwiz.com"
# An invented four-digit device PIN for the first-sign-in local device enrolment. It is independent of the
# six-digit verification code and is typed on stdin so it never becomes a command argument.
TEST_ACCOUNT_DEVICE_PIN = "4826"
TEST_SERVER_URL = "https://api.buwiz.com"
TEST_ACCOUNT_URL = "https://account.buwiz.com"
VERIFICATION_CODE_ENV = "VERIFICATION_CODE"
TEST_RUN_DIR_ENV = "E2E_ACCOUNTS_TEST_RUN_DIR"
TEST_RUNNER_FILE_ENV = "E2E_ACCOUNTS_TEST_RUNNER_FILE"
TEST_RUNNER_TOKEN_ENV = "E2E_ACCOUNTS_TEST_RUNNER_TOKEN"
TEST_RUNNER_ENVS = (TEST_RUN_DIR_ENV, TEST_RUNNER_FILE_ENV, TEST_RUNNER_TOKEN_ENV)
TEST_RUNNER_MARKER_NAME = ".e2e-accounts-test-runner"


def child_env(env=None):
    """A child-process environment with the sign-in code removed, whether the caller passed a mapping or not."""
    child = dict(os.environ if env is None else env)
    child.pop(VERIFICATION_CODE_ENV, None)
    return child


def run_child(*args, **kwargs):
    """subprocess.run for this runner: the verification code is never inheritable, even by a utility child."""
    kwargs["env"] = child_env(kwargs.get("env"))
    return subprocess.run(*args, **kwargs)


def popen_child(*args, **kwargs):
    """subprocess.Popen for this runner: the verification code is never inheritable, even by a launched helper."""
    kwargs["env"] = child_env(kwargs.get("env"))
    return subprocess.Popen(*args, **kwargs)


# The launcher's dotenv contract: a comma- or whitespace-separated list of NAMES (never values) the app may not read
# back from a repository .env. The safety variables the launch pins or removes are listed here so a mode that removes
# one of them (the mock-account sign-in mode, for example) only has to remove it from the child environment.
DOTENV_SKIP = "BIR_DOTENV_SKIP"
# Names a controlled sign-in mode may ask the launch recipe to remove after its ordinary pins. Dry-run, test-mode and
# no-keychain are never removable: those guards stay on every agent launch.
LAUNCH_REMOVE = "BIR_LAUNCH_REMOVE"
REMOVABLE_LAUNCH_VARS = ("BIR_AUTH_BYPASS",) + LIVE_SEND_VARS + ACCOUNT_VARS
PINNED_LAUNCH_VARS = ("EBIR_TEST_ENV", "BIR_SFTP_DRY_RUN", "BUWIZ_NO_KEYCHAIN", "BIR_AUTH_BYPASS", "GPUI_AGENT",
                      "GPUI_AGENT_TOKEN", "GPUI_AGENT_ADDR", "BIR_DATABASE_PATH")
# Test-only launch settings a suite may pin. This is an allow-list, not a pass-through: a recipe suite
# can name only these keys, each with a tightly shaped value.
SUITE_LAUNCH_ENV = {
    "BIR_PRINT_PREVIEW_SIZE": re.compile(r"[1-9][0-9]{2,4}x[1-9][0-9]{2,4}"),
    "BIR_PRINT_SAVE_PATH": re.compile(r"\$out/[A-Za-z0-9][A-Za-z0-9 ._-]{0,80}\.pdf"),
    # The 30 s looks of the shipped app, which a test launch leaves out.
    "BIR_SHELL_POLL": re.compile(r"1"),
}
TARGET_OPS = {"click", "press", "type", "set_value", "key", "paste", "long_press", "assert", "wait_until", "scroll",
              "hover", "swipe"}
PRESS_OPS = {"click", "press", "long_press", "key"}
PARAM = re.compile(r"\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))")


class SuiteError(Exception):
    """A suite or recipe that cannot run as written."""


# --- Versions -----------------------------------------------------------------------------------------------------

def parse_version(text):
    """'0.4.1' -> (0, 4, 1); None for anything else."""
    match = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)", (text or "").strip())
    return tuple(int(part) for part in match.groups()) if match else None


def version_at_least(have, need):
    have, need = parse_version(have), parse_version(need)
    return bool(have and need and have >= need)


def installed_cli_version(cli="gpui-agent", env=None, run=run_child):
    """The version of the gpui-agent binary the runner will invoke: E2E_GPUI_AGENT_CLI_VERSION first (tests), then
    `<cli> --version`. cargo's install list is not evidence: a prebuilt install replaces the binary without it."""
    env = os.environ if env is None else env
    override = env.get("E2E_GPUI_AGENT_CLI_VERSION")
    if parse_version(override):
        return override.strip().lstrip("v")
    try:
        done = run([cli, "--version"], capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return "unknown"
    if getattr(done, "returncode", 0) != 0:
        return "unknown"
    lines = (getattr(done, "stdout", "") or "").strip().splitlines()
    match = re.fullmatch(r"gpui-agent(?:-cli)?\s+v?(\d+\.\d+\.\d+)", lines[0] if lines else "")
    return match.group(1) if match else "unknown"


def cli_supports_type_stdin(cli="gpui-agent", run=run_child):
    """Whether the installed gpui-agent CLI documents `type --stdin`; without it a code would have to go on argv."""
    try:
        done = run([cli, "type", "--help"], capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return False
    return getattr(done, "returncode", 1) == 0 and "--stdin" in ((getattr(done, "stdout", "") or "") +
                                                                 (getattr(done, "stderr", "") or ""))


# --- Recipes: what their steps do --------------------------------------------------------------------------------

def assert_target_tokens(tokens):
    """The target gpui-agent-cli 0.5.0's `.wants` assert grammar reads from `tokens`, or None when it is bad.

    This follows parse_assert_spec in crates/gpui-agent-recipe/src/recipe.rs at v0.5.0: `--id` and `--target` consume
    the next word, `id=`/`target=` are key-value spellings, boolean and name/value/role flags are not positionals,
    and otherwise the first non-flag word is the target.
    """
    target = ""
    index = 0
    while index < len(tokens):
        token = tokens[index]
        if token in ("--id", "--target", "--name", "--value", "--role"):
            index += 1
            if index >= len(tokens):
                return None
            if token in ("--id", "--target"):
                target = tokens[index]
        elif token in ("--checked", "--exists", "--visible", "--in-viewport", "--in_viewport"):
            if index + 1 < len(tokens) and tokens[index + 1] in ("true", "false"):
                index += 1
        elif token in ("--absent", "--screenshot"):
            pass
        elif token in ("--fp", "--key-delay-ms"):
            index += 1
            if index >= len(tokens):
                return None
        elif "=" in token and not token.startswith("-"):
            key, raw = token.split("=", 1)
            if key in ("target", "id"):
                target = raw
            elif key not in ("name", "value", "role", "checked", "exists", "visible", "in_viewport", "in-viewport",
                             "state", "states", "fp", "key_delay_ms"):
                return None
        elif not target and not token.startswith("-"):
            target = token
        elif token.startswith("-"):
            return None
        index += 1
    return target or None


def wait_until_target_tokens(tokens):
    """The assert target of a `.wants` wait_until line after its required timeout forms are removed."""
    rest = []
    index = 0
    timeout = False
    while index < len(tokens):
        token = tokens[index]
        if token in ("--timeout-ms", "--timeout_ms"):
            index += 1
            if index >= len(tokens) or not tokens[index].isdigit():
                return None
            timeout = True
        elif token.startswith("timeout_ms="):
            if not token.split("=", 1)[1].isdigit():
                return None
            timeout = True
        else:
            rest.append(token)
        index += 1
    return assert_target_tokens(rest) if timeout else None


def recipe_text_lines(text):
    """The lines of a `.wants` recipe exactly as gpui-agent-recipe reads them: split at LF only, with one CR stripped
    from a CRLF ending. Python's splitlines also splits at control characters Rust does not treat as line endings."""
    return [line[:-1] if line.endswith("\r") else line for line in text.split("\n")]


def has_control_character(text):
    """A Unicode control character other than the tab gpui-agent's own whitespace parser accepts."""
    return any(ch != "\t" and unicodedata.category(ch) == "Cc" for ch in text)


def json_has_control_character(value):
    """True when any string inside a JSON-shaped value holds a control character other than tab."""
    if isinstance(value, str):
        return has_control_character(value)
    if isinstance(value, dict):
        return any(json_has_control_character(key) or json_has_control_character(item)
                   for key, item in value.items())
    if isinstance(value, (list, tuple)):
        return any(json_has_control_character(item) for item in value)
    return False


def recipe_steps(path):
    """The steps of a recipe file as dicts with at least `op` (and `target` where the op has one); `.wants` lines are
    read the way gpui-agent reads them (one op per line, `#` comments, quotes keep spaces)."""
    text = Path(path).read_text(encoding="utf-8")
    if str(path).endswith(".json") or text.lstrip().startswith("{"):
        try:
            data = json.loads(text)
        except ValueError as error:
            raise SuiteError(f"{path}: not JSON: {error}") from None
        steps = data.get("steps")
        if not isinstance(steps, list) or not steps:
            raise SuiteError(f"{path}: no steps")
        return [dict(step) for step in steps]
    steps = []
    for number, line in enumerate(recipe_text_lines(text), 1):
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        try:
            tokens = shlex.split(line, comments=False, posix=True)
        except ValueError as error:
            raise SuiteError(f"{path}:{number}: {error}") from None
        op = tokens[0].replace("-", "_")
        step = {"op": op, "line": number, "tokens": tokens[1:],
                "has_backslash": "\\" in line,
                "has_non_ascii_whitespace": any(ord(ch) > 127 and ch.isspace() for ch in line)}
        if "--screenshot" in tokens[1:]:
            step["screenshot"] = True
        if has_control_character(line):
            step["has_control_character"] = True
        rest = []
        # Every word after the op, flag values included, but the text a typing op types.
        typed_index = None
        skip = False
        for index, token in enumerate(tokens[1:], 1):
            if skip:
                skip = False
                continue
            if token in ("--delivery", "--fp", "--timeout-ms", "--key-delay-ms", "--scope", "--id"):
                if token == "--key-delay-ms" and index + 1 < len(tokens):
                    step["key_delay_ms"] = tokens[index + 1]
                skip = True
                continue
            if token.startswith("--"):
                continue
            rest.append(token)
        if op in TARGET_OPS and rest:
            step["target"] = rest[0]
            if op in TYPING_OPS and op != "key" and len(rest) > 1:
                step["text"] = rest[1]
                typed_index = tokens.index(rest[1], tokens.index(rest[0], 1) + 1)
        if op == "assert":
            step["target"] = assert_target_tokens(tokens[1:])
        elif op == "wait_until":
            step["target"] = wait_until_target_tokens(tokens[1:])
        step["words"] = [token for index, token in enumerate(tokens[1:], 1) if index != typed_index]
        if op == "invoke" and rest:
            step["name"] = rest[0]
        steps.append(step)
    if not steps:
        raise SuiteError(f"{path}: no steps")
    return steps


def without_step_node_refs(text, ids):
    """`text` without gpui-agent 0.5.0's `$<step>.node` / `${<step>}.node` references to the recipe's own steps (the
    node a scroll_until step matched): they are no params, and gpui-agent binds them itself."""
    for step_id in ids:
        text = text.replace(f"${step_id}.node", "").replace(f"${{{step_id}}}.node", "")
    return text


def step_node_refs(text, ids):
    """The recipe's own step ids `text` refers to as `$<step>.node`."""
    return {step_id for step_id in ids if f"${step_id}.node" in text or f"${{{step_id}}}.node" in text}


def placeholders_in_text(text, ids=()):
    """The $params in `text` as gpui-agent 0.5.0 collects them: `$$` is a literal dollar and every
    `$name.node` / `${name}.node` is a step-node reference, never a param (an unknown one is a step error, not a
    param). `ids` is kept for the callers that already know the step ids; collection itself is the CLI's."""
    found = set()
    index = 0
    while index < len(text):
        if text[index] == "$" and index + 1 < len(text) and text[index + 1] == "$":
            index += 2
            continue
        match = PARAM.match(text, index)
        if not match:
            index += 1
            continue
        end = match.end()
        if text.startswith(".node", end):
            after = end + len(".node")
            continues_ident = after < len(text) and text[after].isascii() and (
                text[after].isalnum() or text[after] == "_")
            if not continues_ident:
                index = after
                continue
        found.add(match.group(1) or match.group(2))
        index = end
    return found


def strings_in_value(value):
    """Every string in a JSON value, object keys excluded (as the CLI's value scan reads it)."""
    if isinstance(value, str):
        yield value
    elif isinstance(value, list):
        for item in value:
            yield from strings_in_value(item)
    elif isinstance(value, dict):
        for item in value.values():
            yield from strings_in_value(item)


# The string fields gpui-agent-recipe 0.5.0 substitutes for each wire op (recipe.rs's
# collect_placeholders_in_op / substitute_op_in_place). Step id, needs, screenshot flags and recipe metadata are
# graph or documentation data: the CLI never substitutes there.
JSON_OP_STRING_FIELDS = {
    "blob": ("blob",),
    "press": ("target",),
    "scroll": ("target",),
    "scroll_until": ("target",),
    "hover": ("target",),
    "drag": ("from", "to", "target"),
    "swipe": ("target",),
    "long_press": ("target",),
    "pinch": ("target",),
    "viewport": ("preset",),
    "paste": ("target", "text"),
    "system": ("value",),
    "wait_until": ("target", "name", "value", "role", "state", "states"),
    "assert": ("target", "name", "value", "role", "state", "states"),
    "click": ("target",),
    "type": ("target", "text"),
    "set_value": ("target", "value"),
    "key": ("target", "key"),
    "keybinding": ("binding", "chord"),
    "invoke": ("name",),
    "screenshot": ("path", "target"),
}
JSON_NUMERIC_PARAM_FIELDS = ("x", "y", "dx", "dy", "duration_ms", "key_delay_ms", "max_steps")


def step_substitution_strings(step):
    """The strings of one JSON recipe step where gpui-agent-cli 0.5.0 substitutes `$param`."""
    op = str(step.get("op") or "")
    for key in JSON_OP_STRING_FIELDS.get(op, ()):
        yield from strings_in_value(step.get(key))
    if op == "invoke":
        yield from strings_in_value(step.get("args"))
    if isinstance(step.get("until"), str):
        yield step["until"]
    for key in JSON_NUMERIC_PARAM_FIELDS:
        value = step.get(key)
        if isinstance(value, str) and PARAM.fullmatch(value):
            yield value
    within = step.get("within")
    if isinstance(within, dict):
        for key in ("x", "y"):
            value = within.get(key)
            if isinstance(value, str) and PARAM.fullmatch(value):
                yield value


def placeholders_in_step(step, ids=()):
    """The $params one JSON recipe step uses where the CLI substitutes them."""
    found = set()
    for text in step_substitution_strings(step):
        found |= placeholders_in_text(text, ids)
    return found


def placeholders(path):
    """The $params a recipe file uses (comments excluded; JSON only where the CLI substitutes)."""
    ids = step_ids(path)
    if is_json_recipe(path):
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        found = set()
        for step in data.get("steps") or []:
            found |= placeholders_in_step(step, ids)
        return found
    text = Path(path).read_text(encoding="utf-8")
    text = "\n".join(line for line in recipe_text_lines(text) if not line.lstrip().startswith("#"))
    return placeholders_in_text(text, ids)


def is_json_recipe(path):
    text = Path(path).read_text(encoding="utf-8")
    return str(path).endswith(".json") or text.lstrip().startswith("{")


def recipe_step_params(path):
    """The $params each step uses, in step order. For `.wants` the whole source line counts, typed text included."""
    ids = step_ids(path)
    if is_json_recipe(path):
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        return [placeholders_in_step(step, ids) for step in data.get("steps") or []]
    lines = [line for line in recipe_text_lines(Path(path).read_text(encoding="utf-8"))
             if line.strip() and not line.lstrip().startswith("#")]
    return [placeholders_in_text(line, ids) for line in lines]


def resolve_after(param, spec, ids, used_by_step):
    """The step id a late `resolve` waits for, or None for one resolved before the recipe starts.

    `"after": "<step id>"` names it. `"before_first_use": true` picks the step right before the first one that
    uses the parameter, whatever its id is in this variant: variants of one flow number their steps differently
    (the `.wants` sign-up first uses $tin_field at s4, the JSON ones at s6), and one fixed id is then too early
    in some of them. Raises SuiteError for a spec that names both.
    """
    if not isinstance(spec, dict):
        return None
    after = spec.get("after")
    if spec.get("before_first_use"):
        if after is not None:
            raise SuiteError(f"${param}: a resolve names `after` or `before_first_use`, not both")
        first = next((index for index, used in enumerate(used_by_step) if param in used), None)
        return ids[first - 1] if first else None
    return after


def step_ids(path):
    """The ids gpui-agent reports for a recipe's steps: JSON steps carry their own; `.wants` steps are s1, s2, ..."""
    steps = recipe_steps(path)
    if is_json_recipe(path):
        return [str(step.get("id") or f"s{index}") for index, step in enumerate(steps, 1)]
    return [f"s{index}" for index, _ in enumerate(steps, 1)]


def param_declaration_name(param):
    """The name of one JSON recipe `params` entry: a bare string or gpui-agent 0.5.0's typed object."""
    if isinstance(param, str):
        return param
    if isinstance(param, dict) and isinstance(param.get("name"), str):
        return param["name"]
    return None


def recipe_declared_params(path):
    """The params a JSON recipe declares (`.wants` recipes declare every placeholder they use)."""
    if not is_json_recipe(path):
        return placeholders(path)
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    return {name for name in (param_declaration_name(param) for param in data.get("params") or []) if name}


# The ops gpui-agent 0.5.0 gates on a `hello.features` string, as `Op::feature()` spells them. Click, type,
# set_value, key, keybinding, invoke, wait and the first snapshot shape are the original ops and need none.
FEATURE_OPS = {"press": "press", "scroll": "scroll", "scroll_until": "scroll", "hover": "hover", "drag": "drag",
               "swipe": "swipe", "long_press": "long_press", "pinch": "pinch", "viewport": "viewport",
               "paste": "paste"}
# The feature ops the app's pinned window-plane plug can list, mirrored from nsh-gpui-agent
# db0e4ac6127078a05751149f0ec6bed68204f911 crates/nsh-gpui-agent/src/lib.rs:436-493: desktop is the fallthrough
# arm at :465, mobile the arm at :448-455 plus paste at :474-478 and Android's system actions at :479-485, and
# every platform adds press_within/assert_states at :487-492. `software_keyboard` is conditional (:468-473) and no
# op is gated by it; `screenshot_inline` is not listed there.
DESKTOP_HOST_FEATURES = {"press", "scroll", "hover", "drag", "viewport", "press_within", "assert_states"}
IOS_HOST_FEATURES = {"press", "scroll", "drag", "swipe", "long_press", "system.back", "paste", "press_within",
                     "assert_states",
                     # The runner performs these two on iOS simulators through simctl while the pinned host cannot
                     # (hexuria/nsh-gpui-agent#52); every other feature in this set is the host's own advertisement.
                     "system.background", "system.foreground"}
ANDROID_HOST_FEATURES = (IOS_HOST_FEATURES - {"system.background", "system.foreground"}) | {
    "system.rotate", "system.keyboard_show", "system.keyboard_hide"}
DESKTOP_TARGETS = ("macos", "linux", "windows")
MOBILE_TARGETS = ("ios", "android")


def static_host_features(target, form_factor):
    """The features the pinned plug can list for `target` at `form_factor` (the static `check`, not a run)."""
    if form_factor == "desktop":
        return DESKTOP_HOST_FEATURES
    return ANDROID_HOST_FEATURES if target == "android" else IOS_HOST_FEATURES


def feature_check_contexts(feature_check):
    """The host contexts feature validation runs for: none, the static target matrix, or one live hello."""
    if feature_check is None:
        return []
    if feature_check != "static":
        return [feature_check]
    return [{"target": target,
             "form_factor": "phone" if target in MOBILE_TARGETS else "desktop",
             "features": static_host_features(target, "phone" if target in MOBILE_TARGETS else "desktop")}
            for target in TARGETS]


def step_feature(step):
    """The `hello.features` string a step's op needs under gpui-agent 0.5.0, or None for an original op."""
    op = str(step.get("op") or "")
    if op == "system":
        action = step.get("action")
        if action is None:
            action = next(iter(step.get("words") or []), "")
        action = str(action).replace("-", "_")
        return f"system.{action}" if action else "system"
    if op in ("assert", "wait_until") and (step.get("state") is not None or step.get("states")):
        return "assert_states"
    if op == "screenshot" and step.get("inline"):
        return "screenshot_inline"
    if op in ("press", "long_press") and step.get("within") is not None:
        return "press_within"
    return FEATURE_OPS.get(op)


def host_need_covers(entry, feature, context):
    """Whether the suite's `needs_feature` makes a host without `feature` take the fallback / needs path."""
    needed = for_host(entry.get("needs_feature"), context)
    if isinstance(needed, str):
        return needed == feature
    if isinstance(needed, (list, tuple)):
        return feature in needed
    return False


def needs_edges_cut(steps, ids, cut):
    """The `(needed, dependent)` JSON step edges a cut after position `cut` would separate: `needs`, and a
    `$<step>.node` reference, which depends on that step as gpui-agent reads it."""
    positions = {step_id: position for position, step_id in enumerate(ids, 1)}
    edges = []
    for position, step in enumerate(steps, 1):
        needs = step.get("needs") or []
        if isinstance(needs, str):
            needs = [needs]
        needs = list(needs) + sorted(step_node_refs(json.dumps(step), ids) - {str(need) for need in needs})
        for need in needs:
            need_position = positions.get(str(need))
            if need_position is not None and (need_position <= cut) != (position <= cut):
                edges.append((str(need), ids[position - 1]))
    return edges


def bind(text, params):
    """`text` with $name / ${name} replaced from `params` (unknown names stay as written)."""
    if not isinstance(text, str):
        return text
    return PARAM.sub(lambda m: str(params.get(m.group(1) or m.group(2), m.group(0))), text.replace("$$", "\0")).replace(
        "\0", "$")


def word_list(text):
    """The words of an id or a name, in order: split at anything but a letter or digit and where a lowercase letter or
    a digit meets an uppercase one (`fpQueue` is fp, queue)."""
    text = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", " ", str(text or ""))
    return [word for word in re.split(r"[^a-z0-9]+", text.lower()) if word]


def words(text):
    return set(word_list(text))


def selectors(step, params=None):
    """Every string a step acts on, bound: its target and every other word or field, but the text it types and the
    values it expects."""
    params = params or {}
    found = []
    if "words" in step:
        found += step["words"]

    def walk(value):
        if isinstance(value, str):
            found.append(value)
        elif isinstance(value, dict):
            for item in value.values():
                walk(item)
        elif isinstance(value, list):
            for item in value:
                walk(item)

    # Only a step's own text and expected values are skipped: a nested {"target": {"id": ...}} is read.
    for key, value in step.items():
        if key != "words" and key not in VALUE_FIELDS:
            walk(value)
    return [bind(item, params) for item in found]


def is_secret_text(text):
    """An id, name or role that says password, PIN, passcode, secret, token, OTP or TOTP, or a code box."""
    listed = word_list(text)
    if set(listed) & SECRET_WORDS or any(SECRET_WORD.fullmatch(word) for word in listed):
        return True
    pairs = list(zip(listed, listed[1:]))
    return any(word == "code" and following in CODE_BOX_WORDS for word, following in pairs) or any(
        following == "code" and word in CODE_KIND_WORDS for word, following in pairs)


def is_send_step(step, params=None):
    """A step that would queue, send, submit or file a return: a press on a control so named, or such an invoke.
    `auth-submit` is the account sign-in screen's own button, never the filing Submit."""
    op = step.get("op", "")
    if op in PRESS_OPS or op == "invoke":
        found = selectors(step, params)
        # First-run setup's admin-PIN Continue button is named submit but writes no return; auth-submit is the
        # account sign-in screen's own button, never the filing Submit.
        if set(found) == {"setup-pin-submit"}:
            return False
        return any(item != "auth-submit" and words(item) & SEND_WORDS for item in found)
    return False


def is_sign_in_code_box(text):
    """Exactly the account gate's sign-in code box, by its stable testID."""
    return str(text or "").strip() == "gate-code-boxes"


def is_runner_fixture(text, params, name):
    """Exactly one runner-supplied fixture, with its mock-generated value still intact."""
    found = PARAM.fullmatch(text or "")
    if not found:
        return False
    found_name = found.group(1) or found.group(2)
    fixtures = mock_account_params()
    return found_name == name and name in fixtures and str((params or {}).get(name)) == fixtures[name]


def is_runner_code_fixture(text, params):
    """Exactly one runner-supplied $code_N fixture, with its mock-generated value still intact."""
    found = PARAM.fullmatch(text or "")
    if not found:
        return False
    name = found.group(1) or found.group(2)
    return name.startswith("code_") and is_runner_fixture(text, params, name)


def is_runner_code_key_probe(text, params):
    """Exactly one runner-supplied `${code_N}` plus one digit: a wrong code typed with the race key in one burst."""
    found = re.fullmatch(r"\$\{(code_\d+)\}(\d{1,2})", str(text or ""))
    if not found:
        return False
    name = found.group(1)
    fixtures = mock_account_params()
    return name in fixtures and str((params or {}).get(name)) == fixtures[name]


def is_runner_owner_pin_fixture(text, params):
    """Exactly one of the runner's invented owner-PIN fixtures."""
    return is_runner_fixture(text, params, "owner_pin") or is_runner_fixture(text, params, "owner_pin_reset")


def carries_code_digits(value):
    """A six-or-more digit run inside a string field: enough to carry the mock-code fixture outside `text`."""
    if isinstance(value, str):
        return bool(re.search(r"\d{6}", value))
    if isinstance(value, dict):
        return any(carries_code_digits(item) for item in value.values())
    if isinstance(value, list):
        return any(carries_code_digits(item) for item in value)
    return False


def code_fixture_spilled(step):
    """True when a mock-code `type` step carries six digits anywhere but its text and the schema's numeric fields
    (`line`, `key_delay_ms`, `expect_fingerprint`). Step ids such as s1 stay fine; a copied fixture does not."""
    return any(carries_code_digits(value) for key, value in step.items()
               if key not in {"text", "line", "key_delay_ms", "expect_fingerprint"})


def is_mock_pin_fixture(step, params):
    """Exactly one suite-supplied four-digit $pin/$client_pin fixture on an explicit app PIN test control."""
    if step.get("op") != "type" or not set(step) <= TYPE_STEP_FIELDS:
        return False
    target = step.get("target")
    if target not in {"set-pin-first", "set-pin-again", "settings-pin-cells", "settings-client-handoff-owner-cells",
                      "settings-client-pin-cells", "settings-client-pin-owner-cells", "owner-lock-pin", "auth-tp-pin"}:
        return False
    found = PARAM.fullmatch(step.get("text") or "")
    if not found:
        return False
    name = found.group(1) or found.group(2)
    if name in {"pin", "client_pin"} and bool(re.fullmatch(r"\d{4}", str((params or {}).get(name) or ""))):
        return True
    return (name == "wrong_owner_pin" and target == "settings-client-pin-owner-cells"
            and bool(re.fullmatch(r"\d{4}", str((params or {}).get(name) or ""))))


def is_secret_entry(step, params=None, names=None, accounts="bypass"):
    """A step that would type or key into a password, PIN, passcode, secret, token or code box, or press a key of the
    software keyboard. `names` maps a resolved id to the name and role its node has. Mock mode has two exceptions: a
    `type` step may put exactly one runner-supplied `$code_N` fixture into the sign-in gate's code box, the
    runner's invented owner-PIN fixture may set or unlock the owner PIN or open the fixed locked legacy fixture,
    and its invented legacy recovery-key fixture may open or prove exactly that fixture. No person's PIN is ever typed."""
    op = step.get("op", "")
    found = selectors(step, params)
    if op in PRESS_OPS | TYPING_OPS and any(item.startswith("system-keyboard") for item in found):
        return True
    if op not in TYPING_OPS:
        return False
    names = names or {}
    mock_code = (accounts == "mock" and op == "type" and set(step) <= TYPE_STEP_FIELDS and
                 not code_fixture_spilled(step) and (is_runner_code_fixture(step.get("text"), params) or
                                      is_runner_code_key_probe(step.get("text"), params)))
    legacy_pin = (accounts == "mock" and op == "type" and set(step) <= TYPE_STEP_FIELDS and
                  not code_fixture_spilled(step) and step.get("text") == "$legacy_pin" and
                  str((params or {}).get("legacy_pin")) == "2468")
    legacy_recovery_key = (accounts == "mock" and op == "type" and set(step) <= TYPE_STEP_FIELDS and
                           not code_fixture_spilled(step) and step.get("text") == "$legacy_recovery_key" and
                           str((params or {}).get("legacy_recovery_key")) == "AAAA-BBBB-CCCC-DDDD")
    mock_pin = accounts == "mock" and is_mock_pin_fixture(step, params)
    mock_owner_pin = (accounts == "mock" and op == "type" and set(step) <= TYPE_STEP_FIELDS and
                      not code_fixture_spilled(step) and is_runner_owner_pin_fixture(step.get("text"), params))
    # A race probe may put one digit (never a whole code) into the mock gate and delete it again. One digit is not a
    # sign-in secret, and Backspace/Delete type no digits at all; production accounts keep the full refusal.
    mock_digit = (accounts == "mock" and op == "type" and set(step) <= TYPE_STEP_FIELDS and
                  re.fullmatch(r"\d", str(step.get("text") or "")) is not None)
    mock_erase = (accounts == "mock" and op == "key" and
                  (step.get("key") in ("Backspace", "Delete") or re.fullmatch(r"\d", str(step.get("key") or ""))))
    for item in found:
        descriptions = [item] + [described for resolved, described in names.items() if resolved and resolved in item]
        if not any(is_secret_text(described) for described in descriptions):
            continue
        if mock_code and any(is_sign_in_code_box(described) for described in descriptions):
            continue
        if legacy_pin and any(str(described).strip() in ("legacy-unlock-pin", "owner-lock-pin") for described in descriptions):
            continue
        if legacy_recovery_key and any(str(described).strip() in ("legacy-unlock-recovery", "first-pin-proof-key")
                                       for described in descriptions):
            continue
        if mock_pin and item == step.get("target"):
            continue
        if mock_owner_pin and item in ("set-pin-first", "set-pin-again", "setup-admin-pin", "owner-lock-pin", "legacy-unlock-pin"):
            continue
        if (mock_digit or mock_erase) and any(is_sign_in_code_box(described) for described in descriptions):
            continue
        return True
    return False


def is_sign_in_step(step, params=None):
    """An action on a sign-in screen (a press, key or typing on gate-* or auth-*: Enter in the email box sends the
    code), or Continue / Verify / Resend on one."""
    op = step.get("op")
    if op not in PRESS_OPS | TYPING_OPS:
        return False
    for item in selectors(step, params):
        listed = word_list(item)
        if "resend" in listed or (listed and listed[0] in SIGN_IN_PREFIXES):
            return True
        joined = set(listed) | ({"signin"} if any(a == "sign" and b == "in" for a, b in zip(listed, listed[1:]))
                                else set())
        if joined & SIGN_IN_WORDS and listed and listed[-1] in ("continue", "verify"):
            return True
    return False


def sign_in_recipe_problem(step, params=None, accounts="bypass", secret_started=False):
    """Why a step cannot be in a recipe marked sign_in, or None. The rule is allow-list based because the runner's own
    gpui-agent op names and the app's stable id prefixes are not recipe-chosen strings: a recipe can name gate-root or
    fpQueue, but cannot make `fp-*` begin with `gate-`, `sign-in-` or `setup-`. An unresolved placeholder is checked
    again once resolve has supplied its real id."""
    op = step.get("op", "")
    if op not in SIGN_IN_RECIPE_OPS:
        return f"op {op!r}"
    if op == "system" and str(step.get("action") or "").replace("-", "_") != "keyboard_hide":
        return f"system action {step.get('action')!r}"
    if step.get("has_control_character") or json_has_control_character(step):
        return "a control character"
    if step.get("has_backslash"):
        return "a backslash"
    if step.get("has_non_ascii_whitespace"):
        return "non-ASCII whitespace"
    tokens = [str(token) for token in step.get("tokens") or ()]
    if "--within" in tokens or any(token.startswith("within=") for token in tokens) or step.get("within") is not None:
        return "--within"
    if ("--delivery" in tokens or any(token.startswith("delivery=") for token in tokens)
            or step.get("delivery") is not None):
        return "--delivery"
    # gpui-agent-recipe 0.5.0 recipe.rs accepts step-level `--screenshot` at line 1844, `--key-delay-ms` at
    # lines 1977-1994 and `--fp` at lines 1996-2013; press `--within` at lines 2122-2167, click/type/key
    # `--delivery` at lines 2311-2321, assert's `--id`, `--target`, `--name`, `--value`, `--role`, `--checked`,
    # `--exists`, `--absent`, `--visible`, `--in-viewport`/`--in_viewport` and key=value forms (including
    # `state`/`states`) at lines 2323-2424, and wait_until's timeout at lines 2446-2475. In a sign_in recipe the
    # runner models target selection plus wait_until's visibility/absence check; the remaining assertion state,
    # fingerprints and pacing hide semantics this boundary does not check, so they are refused. Unambiguous JSON evidence may
    # carry a screenshot before a secret has been typed; mock mode uses only invented example.com accounts and
    # runner-supplied codes, so it may also pace typing.
    mock_evidence = accounts == "mock" and not step.get("tokens")
    mock_pace = mock_evidence and op == "type"
    screenshot_allowed = not step.get("tokens") and not secret_started and op in ("assert", "wait_until")
    for flag in ("--screenshot", "--fp", "--key-delay-ms"):
        allowed = (flag == "--key-delay-ms" and mock_pace) or (flag == "--screenshot" and screenshot_allowed)
        if flag in tokens and not allowed:
            return f"flag {flag!r}"
    for field in ("screenshot", "key_delay_ms", "expect_fingerprint"):
        allowed = (field == "key_delay_ms" and mock_pace) or (field == "screenshot" and screenshot_allowed)
        if field in step and not allowed:
            return f"flag {field.replace('_', '-')!r}"
    if op in ("assert", "wait_until"):
        allowed = {"--id", "--target", "--name"}
        if op == "wait_until":
            allowed |= {"--timeout-ms", "--timeout_ms", "--absent"}
        if screenshot_allowed:
            allowed.add("--screenshot")
        for token in tokens:
            if token.startswith("--") and token not in allowed:
                return f"flag {token!r}"
            if "=" in token and not token.startswith("-"):
                key, value = token.split("=", 1)
                key = key.replace("-", "_")
                if key == "value" and step.get("target") in SIGN_IN_RECIPE_PUBLIC_IDS:
                    continue
                visible_wait = op == "wait_until" and key == "visible" and value.lower() in ("true", "false")
                if (key not in {"id", "target", "name"} and not visible_wait
                        and not (op == "wait_until" and key == "timeout_ms")):
                    return f"flag {key!r}"
        unmodeled = {"value", "role", "checked", "exists", "visible", "in_viewport", "in-viewport", "absent",
                     "state", "states", "fp", "key_delay_ms"}
        if not screenshot_allowed:
            unmodeled.add("screenshot")
        for field in unmodeled & set(step):
            if field == "value" and step.get("target") in SIGN_IN_RECIPE_PUBLIC_IDS:
                continue
            visible_wait_field = op == "wait_until" and field in ("visible", "absent") and isinstance(step.get(field), bool)
            frame_exists = op == "assert" and field == "exists" and step.get("target") == "frame" and step.get(field) is False
            if field in step and step.get(field) is not None and not visible_wait_field and not frame_exists:
                return f"flag {field.replace('_', '-')!r}"
    target = step.get("target")
    if target is None and op in TARGET_OPS:
        return f"a targetless {op!r} step"
    targets = []

    def collect(value):
        if isinstance(value, str):
            targets.append(value)
        elif isinstance(value, dict):
            for item in value.values():
                collect(item)
        elif isinstance(value, list):
            for item in value:
                collect(item)

    collect(target)
    for item in targets:
        item = bind(item, params or {})
        if placeholders_in_text(item):
            continue
        allowed = (item.startswith(SIGN_IN_RECIPE_PREFIXES) or item in SIGN_IN_RECIPE_PUBLIC_IDS or
                   item in SIGN_IN_SETUP_IDS or item in SIGN_IN_COMPLETION_IDS or item in SIGN_IN_OWNER_PIN_IDS or
                   item in SIGN_IN_CLIENT_IDS)
        if item in SIGN_IN_SETUP_CONTAINERS and op not in ("assert", "wait_until"):
            allowed = False
        if item == SIGN_IN_SETUP_SOLO and op not in ("assert", "click", "press", "wait_until"):
            allowed = False
        if item in SIGN_IN_COMPLETION_IDS and op not in ("assert", "wait_until"):
            allowed = False
        if item == "set-pin-page" and op not in ("assert", "wait_until"):
            allowed = False
        if item in ("set-pin-first", "set-pin-again") and op not in ("assert", "type", "wait_until"):
            allowed = False
        if item == "set-pin-done" and op not in ("assert", "click", "press", "wait_until"):
            allowed = False
        if item == "owner-lock-page" and op not in ("assert", "wait_until"):
            allowed = False
        if item == "owner-lock-pin" and op not in ("assert", "type", "wait_until"):
            allowed = False
        if not allowed:
            return f"node {item!r}"
    return None


def enters_sign_in_secret(step, params=None, names=None):
    """Whether this step enters a secret control; later screenshots could expose what was typed.

    This deliberately uses the bypass-mode reading of `is_secret_entry`: the mock account
    exceptions make typing the runner's own code or first PIN legal, but they are still secrets
    after which screenshots must stop.
    """
    return is_secret_entry(step, params, names, accounts="bypass")


def step_problems(steps, params, file, entry, names=None, accounts="bypass"):
    """What a recipe's steps must not do, as sentences, with `params` bound."""
    problems = []
    secret_started = False
    for step in steps:
        what = step.get("target") or step.get("name") or step.get("op")
        if entry.get("sign_in"):
            boundary = sign_in_recipe_problem(step, params, accounts=accounts, secret_started=secret_started)
            if boundary:
                problems.append(f"{file} uses {boundary}: sign_in recipes may use only "
                                f"{', '.join(sorted(SIGN_IN_RECIPE_OPS))} on gate-*, sign-in-* or the "
                                "first-run setup boundary")
        if entry.get("sign_in") and enters_sign_in_secret(step, params, names):
            secret_started = True
        if is_send_step(step, params) and not entry.get("send"):
            problems.append(f"{file} presses {what!r}, a send step, but the suite does not mark the recipe "
                            "\"send\": true")
        if is_secret_entry(step, params, names, accounts=accounts):
            problems.append(f"{file} types into or keys {what!r}: never a password, PIN, passcode, secret, token, "
                            "code box or the software keyboard")
        if (problem := test_account_step_problem(step, accounts)) is not None:
            problems.append(f"{file}: {problem}")
        if is_sign_in_step(step, params) and not entry.get("sign_in"):
            problems.append(f"{file} presses {what!r} on a sign-in screen: only a recipe marked \"sign_in\": true, "
                            "against the local mock account server")
    return problems


def is_loopback_url(url):
    return bool(url and "@" not in url and re.match(r"^https?://(localhost|127\.0\.0\.1|\[::1\])(:\d+)?(/|$)", url))


def send_env_ok(env):
    """The environment of a dry-run test build: EBIR_TEST_ENV=1, BIR_SFTP_DRY_RUN=1, no BIR_SFTP_LIVE."""
    return env.get("EBIR_TEST_ENV") == "1" and env.get("BIR_SFTP_DRY_RUN") == "1" and not env.get("BIR_SFTP_LIVE")


def mock_account_params(first=MOCK_ACCOUNT_FIRST_CODE, count=MOCK_ACCOUNT_CODE_COUNT):
    """The invented sign-in fixtures a mock run exposes to recipes: two example.com accounts and the mock's first
    deterministic codes (`code_1` is the first request's code, counting up exactly as the mock does)."""
    params = {"account_a": "account-a@example.com", "account_b": "account-b@example.com",
              "account_alpha": "alpha@example.com", "account_bravo": "bravo@example.com",
              "legacy_pin": "2468", "legacy_recovery_key": "AAAA-BBBB-CCCC-DDDD",
              "owner_pin": "1357", "owner_pin_reset": "2468",
              "account_review": MOCK_REVIEW_ACCOUNT}
    for number in range(1, count + 1):
        params[f"code_{number}"] = f"{first + number - 1:06d}"
    return params


def account_state_paths(db):
    """The per-database sign-in files a mock run owns: unique with the database name, so concurrent runs do not share
    the fixed filenames the app otherwise uses in the database's folder."""
    db = Path(db)
    return (Path(f"{db}.buwiz-cloud-account.json"), Path(f"{db}.buwiz-pending-sign-in.json"))


def pin_account_state(env, db):
    """Pin the saved and pending sign-in files into this run's scratch data and answer their paths."""
    paths = account_state_paths(db)
    env[ACCOUNT_FILE_VAR] = str(paths[0])
    env[PENDING_FILE_VAR] = str(paths[1])
    return paths


def dotenv_skip_keys(value):
    """The names in a `BIR_DOTENV_SKIP` list (commas or whitespace; names only, never values)."""
    return [name for name in re.split(r"[,\s]+", value or "") if name]


def guard_dotenv_keys(env, names):
    """Add `names` to the child environment's dotenv skip list, keeping a caller's own names."""
    merged = []
    for name in dotenv_skip_keys(env.get(DOTENV_SKIP)) + list(names):
        if name not in merged:
            merged.append(name)
    env[DOTENV_SKIP] = ",".join(merged)


def remove_launch_key(env, name):
    """Remove one controlled launch variable and guard it against the repository `.env` in the same seam."""
    if name not in REMOVABLE_LAUNCH_VARS:
        raise ValueError(f"{name} is not removable in a guarded agent launch")
    env.pop(name, None)
    guard_dotenv_keys(env, (name,))
    removed = []
    for key in dotenv_skip_keys(env.get(LAUNCH_REMOVE)) + [name]:
        if key not in removed:
            removed.append(key)
    env[LAUNCH_REMOVE] = ",".join(removed)


def apply_suite_launch_env(env, suite, out=None):
    """Apply a suite's validated test-only launch variables and guard the names against repository dotenv files.
    `$out/<name>.pdf` names a file inside this run's evidence folder."""
    chosen = suite.get("launch_env") or {}
    for name, value in chosen.items():
        if name == "BIR_PRINT_SAVE_PATH" and value.startswith("$out/"):
            if out is None:
                raise SuiteError('suite "launch_env" BIR_PRINT_SAVE_PATH needs the run evidence folder')
            env[name] = str(Path(out) / value[len("$out/"):])
        else:
            env[name] = value
    guard_dotenv_keys(env, chosen.keys())
    return env


def write_test_runner_marker(out):
    """The per-run proof that the production test-account launch came from this runner: a random token in a file
    inside this run's evidence folder. The recipe must read back the same token before it opens the account gate."""
    out = Path(out).expanduser().resolve()
    token = secrets.token_urlsafe(32)
    path = out / TEST_RUNNER_MARKER_NAME
    try:
        path.unlink()
    except FileNotFoundError:
        pass
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_BINARY", 0)
    fd = os.open(path, flags, 0o600)
    try:
        with os.fdopen(fd, "wb") as marker:
            marker.write(token.encode("ascii") + b"\n")
    except BaseException:
        path.unlink(missing_ok=True)
        raise
    return path, token


def launch_env(environ, token, addr, accounts="bypass", device_dir=None, database_path=None, test_marker=None,
              test_run_dir=None, mock_relay=False):
    """The environment the app is launched with: the dry-run test settings, the agent's address and token, none of
    the live SFTP or relay variables, and no account server that is not on this machine. `mock` leaves the account
    gate on, pins both account URLs to this run's loopback mock, names its device folder, and names the run's
    database inside it. The seam app's BIR_DEVICE_DIR wins over that database path; a pre-seam app is contained in
    the per-run folder and is refused by the launch-marker proof."""
    if accounts not in ("bypass", "mock", "test"):
        raise SuiteError(f"unknown accounts mode {accounts!r}")
    if accounts in ("mock", "test"):
        if environ.get("BIR_AUTH_BYPASS") == "1":
            raise SuiteError(f"--accounts {accounts} refuses BIR_AUTH_BYPASS=1 in the environment: the app would open "
                             "without the account gate")
    if accounts == "test":
        if not environ.get(VERIFICATION_CODE_ENV):
            raise SuiteError(f"--accounts test refuses to run without {VERIFICATION_CODE_ENV} in the environment")
        if environ.get("BIR_SFTP_LIVE") == "1":
            raise SuiteError("--accounts test refuses BIR_SFTP_LIVE=1: sends stay dry-run")
        for host in ("BIR_RELAY_URL", "BIR_SFTP_HOST"):
            if environ.get(host):
                raise SuiteError(f"--accounts test refuses {host} in the environment: no relay or filing host may be selected")
    if accounts == "mock":
        for name in ACCOUNT_VARS:
            value = environ.get(name)
            if value and not is_loopback_url(value):
                raise SuiteError(f"--accounts mock refuses {name}={value}: the account server must be loopback "
                                 "(127.0.0.1, [::1] or localhost)")
    env = dict(environ)
    env.pop(VERIFICATION_CODE_ENV, None)
    env.update({"EBIR_TEST_ENV": "1", "BIR_SFTP_DRY_RUN": "1", "BUWIZ_NO_KEYCHAIN": "1",
                "GPUI_AGENT_TOKEN": token, "GPUI_AGENT_ADDR": addr, ACCOUNTS_ENV: accounts})
    for name in LIVE_SEND_VARS:
        env.pop(name, None)
    if accounts in ("mock", "test"):
        # Set, but not exactly "1": dotenvy does not replace an existing variable, while only exactly "1" opens
        # the account gate (crates/bir-app-api/src/account_gate.rs). PowerShell treats an empty value as removal.
        env["BIR_AUTH_BYPASS"] = "0"
        env.pop("BIR_DATABASE_PATH", None)
        if device_dir is not None:
            device = (PurePosixPath(str(device_dir)) if is_android_device_path(device_dir)
                      else Path(device_dir).expanduser())
            database = ((PurePosixPath(str(database_path)) if is_android_device_path(database_path)
                         else Path(database_path).expanduser()) if database_path is not None else None)
            if not device.is_absolute():
                raise SuiteError(f"--accounts mock needs an absolute BIR_DEVICE_DIR, not {device_dir}")
            if database is None or not database.is_absolute():
                raise SuiteError("--accounts mock needs an absolute BIR_DATABASE_PATH inside BIR_DEVICE_DIR")
            device = mock_layout_path(device)
            database = mock_layout_path(database)
            if database == device or not canonical_within(database, device):
                raise SuiteError(f"--accounts mock database {database} is not inside device folder {device}")
            env["BIR_DEVICE_DIR"] = str(device)
            env["BIR_DATABASE_PATH"] = str(database)
        for name in ACCOUNT_STATE_VARS:
            env.pop(name, None)
    if accounts == "mock":
        env[MOCK_ACCOUNT_URL_ENV] = MOCK_ACCOUNT_URL
        for name in ACCOUNT_VARS:
            env[name] = MOCK_ACCOUNT_URL
        # The account API client shares the submitter type, whose construction refuses a development build without a
        # test trust key. The key alone enables no send: only a mock-relay suite also gets BUWIZ_RELAY_SEND.
        env["BUWIZ_TRUST_KEYS"] = MOCK_TRUST_KEY
        if mock_relay:
            # This suite's one controlled exception: the runner itself, not the caller, selects the loopback mock's
            # Buwiz-send path. Inherited live relay variables are still removed above.
            env["BUWIZ_RELAY_SEND"] = "1"
        guard_dotenv_keys(env, ACCOUNT_STATE_VARS + ("BIR_DEVICE_DIR", MOCK_ACCOUNT_URL_ENV, "BUWIZ_TRUST_KEYS"))
    elif accounts == "test":
        if test_marker is None or test_run_dir is None:
            raise SuiteError("--accounts test needs the runner's per-run launch marker")
        marker_file, marker_token = test_marker
        marker_file = Path(marker_file).expanduser().resolve()
        test_run_dir = Path(test_run_dir).expanduser().resolve()
        env.pop(VERIFICATION_CODE_ENV, None)
        env.pop(MOCK_ACCOUNT_URL_ENV, None)
        env["BUWIZ_SERVER_URL"] = TEST_SERVER_URL
        env["BUWIZ_ACCOUNT_URL"] = TEST_ACCOUNT_URL
        env[TEST_RUN_DIR_ENV] = str(test_run_dir)
        env[TEST_RUNNER_FILE_ENV] = str(marker_file)
        env[TEST_RUNNER_TOKEN_ENV] = marker_token
        guard_dotenv_keys(env, ACCOUNT_STATE_VARS + ("BIR_DEVICE_DIR", MOCK_ACCOUNT_URL_ENV, VERIFICATION_CODE_ENV) +
                          TEST_RUNNER_ENVS)
    else:
        env.pop(MOCK_ACCOUNT_URL_ENV, None)
        env.pop("BIR_DEVICE_DIR", None)
        env["BIR_AUTH_BYPASS"] = "1"
        for name in ACCOUNT_VARS:
            if not is_loopback_url(env.get(name)):
                env.pop(name, None)
    guard_dotenv_keys(env, PINNED_LAUNCH_VARS + LIVE_SEND_VARS + ACCOUNT_VARS + (VERIFICATION_CODE_ENV,))
    return env


def test_account_step_problem(step, accounts):
    """Why a recipe step would use another account in production test-account mode, or None."""
    if accounts != "test" or step.get("op") != "type" or step.get("target") != "gate-email":
        return None
    if step.get("text") == TEST_ACCOUNT_EMAIL:
        return None
    return f"--accounts test signs in only as {TEST_ACCOUNT_EMAIL}"


# --- Suites -------------------------------------------------------------------------------------------------------

VARIANT_KEYS = ("phone", "desktop") + TARGETS + ("file",)


def suite_files(suites=SUITES):
    """Every suite json in the suites folder: {"v": 1, "recipes": [...]}. Recipe files (steps in json) share the
    folder and are not suites."""
    out = []
    for path in sorted(Path(suites).glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if isinstance(data, dict) and data.get("v") == 1 and isinstance(data.get("recipes"), list):
            out.append(path)
    return out


def load_suite(name, suites=SUITES):
    path = Path(name)
    if not path.suffix:
        path = suites / f"{name}.json"
    try:
        suite = json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise SuiteError(f"no suite {name}: {error}") from None
    except ValueError as error:
        raise SuiteError(f"{path}: not JSON: {error}") from None
    if suite.get("v") != 1 or not isinstance(suite.get("recipes"), list) or not suite["recipes"]:
        raise SuiteError(f"{path}: a suite is {{\"v\": 1, \"recipes\": [...]}}")
    suite["_dir"] = path.parent
    suite["_path"] = path
    return suite


def variant(entry, form_factor, target):
    """The recipe file of `entry` for this host: the target's own (`windows`, `linux`, `android`, ...) when given, then
    `phone` / `desktop` by the form factor, then `file` (the same everywhere). None when the entry has no variant for
    it. Linux needs its own: its window opens 420 px wide, so the app shows the narrow layout on a desktop host."""
    if target in TARGETS and entry.get(target):
        return entry[target]
    if entry.get(form_factor):
        return entry[form_factor]
    return entry.get("file")


def planned_variant(entry, form_factor, target, allow_send=False):
    """The file `plan_entry` runs. `send_variants` is the same shape as an entry's variant keys and replaces them only
    in an --allow-send run, for a recipe whose earlier send rehearsal has already answered one-shot profile cards."""
    if allow_send and isinstance(entry.get("send_variants"), dict):
        return variant(entry["send_variants"], form_factor, target) or variant(entry, form_factor, target)
    return variant(entry, form_factor, target)


def entry_files(entry):
    names = [entry[key] for key in VARIANT_KEYS if entry.get(key)]
    send_variants = entry.get("send_variants")
    if isinstance(send_variants, dict):
        names += [send_variants[key] for key in VARIANT_KEYS if send_variants.get(key)]
    if entry.get("fallback"):
        names += [value for value in entry["fallback"].values()] if isinstance(entry["fallback"], dict) else [
            entry["fallback"]]
    return names


def file_needs_cli(entry, file):
    """The CLI requirement for one file of an entry.

    `send_needs_cli` belongs only to the after-send variants: without `--allow-send` the unpaced variant still runs on
    an older client, while an --allow-send run reports the entry as needing the newer client instead of running paced
    typing the client does not have."""
    send_variants = entry.get("send_variants")
    if isinstance(send_variants, dict):
        send_files = [send_variants[key] for key in VARIANT_KEYS if send_variants.get(key)]
        if file in send_files:
            return entry.get("send_needs_cli") or entry.get("needs_cli")
    return entry.get("needs_cli")


def fallback_variant(entry, form_factor):
    """The fallback file a host of `form_factor` would take, as plan_entry chooses it."""
    fallback = entry.get("fallback")
    if isinstance(fallback, dict):
        return fallback.get(form_factor) or fallback.get("file")
    return fallback


def account_mode_applies(entry, accounts):
    """Whether a suite entry belongs to this accounts mode."""
    wanted = entry.get("accounts")
    if wanted is None:
        return True
    return accounts in (wanted if isinstance(wanted, list) else [wanted])


def account_mode_list(value):
    """The mode names in an `accounts` or `needs_accounts` value, whether it is one string or a list."""
    return value if isinstance(value, list) else [value]


def account_modes_only_mock(value):
    """Whether an accounts mode value names mock and no non-mock mode."""
    modes = [mode for mode in account_mode_list(value) if isinstance(mode, str)]
    return bool(modes) and all(mode == "mock" for mode in modes)


def valid_account_modes(value):
    """Whether an `accounts` value is a mode name or non-empty list made only of the known modes."""
    modes = account_mode_list(value)
    return bool(modes) and all(mode in ("bypass", "mock", "test") for mode in modes)


def suite_needs_mock_accounts(suite):
    """Whether a suite-level key forces the loopback-mock mode for its recipes.

    Only keys that make the runtime use mock state count: seeds, auto-approval and the relay failure shape are ignored
    outside a mock run, so they cannot relax the secret-entry rule for the suite's plain entries. Null, false and
    empty values are not markers.
    """
    return bool(account_modes_only_mock(suite.get("accounts")) or
                suite.get("plant") or suite.get("mock_relay") is True or suite.get("runner_mock_relay") is True or
                suite.get("mock_counts"))


def entry_check_accounts(suite, entry):
    """The strictest accounts mode an entry can run in for offline validation.

    Suite-level mock keys apply to every entry. Without them, only an entry whose `accounts` filter and
    `needs_accounts` note leave mock as its only runnable mode may use the runner's mock fixtures and their narrow
    secret-entry exceptions; an entry restricted to test (or test plus mock) is judged by the production-account
    gate-email rule, and an unmarked entry can run in bypass, so it is judged by the strict bypass rule even when
    another entry of the suite is mock-only.
    """
    if suite_needs_mock_accounts(suite) or entry.get("runner") in RUNNER_STEPS:
        return "mock"
    modes = set(("bypass", "mock", "test"))
    for key in ("accounts", "needs_accounts"):
        if entry.get(key) is not None:
            named = {mode for mode in account_mode_list(entry.get(key)) if isinstance(mode, str)}
            modes &= named
    if modes == {"mock"}:
        return "mock"
    if "test" in modes and "bypass" not in modes:
        return "test"
    return "bypass"


def check_accounts_mode(suite, accounts):
    """The accounts mode offline `check` validates suite-level keys as; runtime modes are unchanged."""
    if accounts == "bypass" and suite_needs_mock_accounts(suite):
        return "mock"
    return accounts


def accounts_filter_skip_reason(entry, accounts):
    """The skip reason an `accounts` mode filter gives, or None. A mode member that is not a string never matches,
    so the join only displays it; the bad shape itself is the validation problem, not a crash."""
    if account_mode_applies(entry, accounts):
        return None
    wanted = entry.get("accounts")
    wanted_text = "/".join(str(mode) for mode in wanted) if isinstance(wanted, list) else str(wanted)
    return f"needs --accounts {wanted_text}"


def entry_accounts_skip_reason(entry, accounts):
    """The accounts-mode reason plan_entry would skip `entry`, or None. Invalid mode shapes are validated elsewhere."""
    filtered = accounts_filter_skip_reason(entry, accounts)
    if filtered:
        return filtered
    needed_accounts = entry.get("needs_accounts")
    if isinstance(needed_accounts, str):
        modes = [needed_accounts]
    elif isinstance(needed_accounts, list):
        modes = [mode for mode in needed_accounts if isinstance(mode, str)]
    else:
        modes = []
    if any(mode not in ("bypass", "mock", "test") for mode in modes) or \
            (isinstance(needed_accounts, list) and not modes):
        return None
    if modes and accounts not in modes:
        return "needs --accounts " + " or --accounts ".join(modes)
    return None


def runtime_accounts_skip_reason(entry, accounts):
    """The accounts-mode reason the runtime skips `entry`, including the runner steps' mock-only boundary."""
    if entry.get("runner") and accounts != "mock":
        return f"runner step {entry['runner']}: needs --accounts mock"
    return entry_accounts_skip_reason(entry, accounts)


def selected_accounts_skips(suite, accounts, only=()):
    """The selected entries the accounts mode skips, when every entry selected after `--only` is one of them."""
    selected = []
    skipped = []
    for index, entry in enumerate(suite.get("recipes", []), 1):
        name = entry.get("name") or f"recipe {index}"
        if only and entry.get("name") not in only:
            continue
        selected.append(name)
        reason = runtime_accounts_skip_reason(entry, accounts)
        if reason:
            skipped.append(f"{name}: {reason}")
    if selected and len(skipped) == len(selected):
        return skipped
    return []


def check_suite(suite, feature_check="static", indexed_entries=None, extra_params=None, accounts="bypass",
                infer_entry_modes=False):
    """Every problem of `suite` that would stop it before a host sees it, as sentences (empty: it can run).

    `feature_check` is the static pinned-plug target matrix by default, None when a run validates structure before
    launch, or a live context `{target, form_factor, features}` once the window's hello has answered.
    `indexed_entries` limits validation to `(zero-based index, entry)` pairs; a live run uses it for the entries
    plan_entry will actually run after --only. `extra_params` are supplied by the runner itself (the mock sign-in
    fixtures), not by the suite. `infer_entry_modes` is the offline check command's per-entry mode judgment; a real
    run keeps the mode its `--accounts` chose.
    """
    problems = []
    validation_accounts = check_accounts_mode(suite, accounts) if infer_entry_modes else accounts
    suite_accounts = suite.get("accounts")
    if suite_accounts is not None and not valid_account_modes(suite_accounts):
        problems.append('suite "accounts" is one of bypass, mock, test, or a non-empty list of them')
    if suite.get("needs_accounts") is not None:
        problems.append('suite "needs_accounts" belongs to a recipe entry, not the suite')
    base = suite["_dir"]
    plant = suite.get("plant")
    if plant is not None:
        if validation_accounts != "mock":
            problems.append('suite "plant" runs the legacy fixture generator and is refused without mock mode')
        elif plant not in ("legacy-fixture", "legacy-fixture-locked", "solo-fixture", "room-fixture", "locked-fixture",
                           "locked-recovery-fixture", "released-v020-lock"):
            problems.append('suite "plant" may name only "legacy-fixture", "legacy-fixture-locked", "solo-fixture", "room-fixture", "locked-fixture", "locked-recovery-fixture" or "released-v020-lock"')
    runner_allowances = suite.get("runner_steps", [])
    if not isinstance(runner_allowances, list) or any(item not in RUNNER_STEPS for item in runner_allowances):
        problems.append('suite "runner_steps" is a list of known runner steps (end-mock-session, await-mock-relay-submission, assert-mock-pin-reset-mails, assert-mock-relay-count, set-mock-details, mock-tin-mail, mock-copy)')
        runner_allowances = []
    if "mock_relay" in suite and suite.get("mock_relay") is not True:
        problems.append('suite "mock_relay" may only be true')
    if suite.get("mock_relay") is True and validation_accounts != "mock":
        problems.append('suite "mock_relay" needs --accounts mock')
    if "runner_mock_relay" in suite and not isinstance(suite.get("runner_mock_relay"), bool):
        problems.append('suite "runner_mock_relay" is true or false')
    if suite.get("runner_mock_relay") is True and suite.get("mock_relay") is True:
        problems.append('suite "runner_mock_relay" and "mock_relay" are two different loopback relay proofs; choose one')
    counts = suite.get("mock_counts")
    if counts is not None:
        if suite.get("mock_relay") is not True:
            problems.append('suite "mock_counts" needs "mock_relay": true')
        if not isinstance(counts, dict) or set(counts) != {"ticket_posts", "submission_posts"} or \
                any(not isinstance(value, int) or value < 0 for value in counts.values()):
            problems.append('suite "mock_counts" needs nonnegative integer ticket_posts and submission_posts')
    tin_mail = suite.get("mock_tin_mail")
    if tin_mail is not None and tin_mail not in ("off", "staff", "on"):
        problems.append('suite "mock_tin_mail" is off, staff or on')
    copy_state = suite.get("mock_copy")
    if copy_state is not None and copy_state not in ("off", "on", "waiting"):
        problems.append('suite "mock_copy" is off, on or waiting')
    shares = suite.get("mock_seed_shares")
    if shares is not None and (not isinstance(shares, list) or any(
            not isinstance(row, list) or len(row) != 5 or row[3] not in ("file", "view") for row in shares)):
        problems.append('suite "mock_seed_shares" is a list of [owner email, root, branch, file|view, grantee email]')
    if "mock_approve_added_tins" in suite and suite.get("mock_approve_added_tins") is not True:
        problems.append('suite "mock_approve_added_tins" is true when present')
    if "mock_returns_online" in suite and suite.get("mock_returns_online") is not True:
        problems.append('suite "mock_returns_online" is true when present')
    seeds = suite.get("mock_seed_tins")
    if seeds is not None:
        def bad_seed(row):
            if not isinstance(row, list) or len(row) != 3 or any(not isinstance(part, str) or not part for part in row):
                return True
            digits = "".join(ch for ch in row[1] if ch.isdigit())
            # `just mock-account` re-splits its variadic args through the shell, so a spaced name cannot reach the mock.
            return len(digits) not in (9, 12, 14) or any(ch.isspace() for ch in row[2])
        if not isinstance(seeds, list) or any(bad_seed(row) for row in seeds):
            problems.append('suite "mock_seed_tins" is a list of [email, 9/12/14-digit TIN, registered name without whitespace]')
    filings = suite.get("mock_filings")
    if filings is not None:
        seeded = [row[:2] for row in seeds or [] if isinstance(row, list)]
        if not isinstance(filings, list) or not filings or any(
                not isinstance(row, list) or len(row) != 3 or not isinstance(row[2], dict) or row[:2] not in seeded
                for row in filings):
            problems.append('suite "mock_filings" is a list of [email, TIN, entry], each of a row in "mock_seed_tins"')
    seed_details = suite.get("mock_seed_details")
    if seed_details is not None:
        def bad_detail_seed(row):
            return not isinstance(row, list) or len(row) != 2 or not isinstance(row[0], str) or not isinstance(row[1], dict)
        if not isinstance(seed_details, list) or any(bad_detail_seed(row) for row in seed_details):
            problems.append('suite "mock_seed_details" is a list of [tin, fields object]')
    launch = suite.get("launch_env")
    if launch is not None:
        if not isinstance(launch, dict):
            problems.append('suite "launch_env" is a map of test-only variable names to values')
        else:
            for name, value in launch.items():
                shape = SUITE_LAUNCH_ENV.get(name)
                if shape is None:
                    problems.append(f'suite "launch_env" may not name {name}')
                elif not isinstance(value, str) or not shape.fullmatch(value):
                    problems.append(f'suite "launch_env" value for {name} must match {shape.pattern}')
    if "runner_mock_relay_failure" in suite and suite.get("runner_mock_relay_failure") not in ("none", "reject", "unavailable"):
        problems.append('suite "runner_mock_relay_failure" is none, reject or unavailable')
    if "linux_window" in suite and suite.get("linux_window") != "wide":
        problems.append('suite "linux_window" may only be "wide"')
    if suite.get("linux_window") == "wide":
        app_default_window_size()
    runner_params = dict(extra_params or {})
    params = dict(suite.get("params") or {})
    seen = set()
    if indexed_entries is None:
        indexed_entries = enumerate(suite["recipes"])
    for index, entry in indexed_entries:
        name = entry.get("name")
        where = f"recipe {index + 1} ({name or 'no name'})"
        wanted_accounts = entry.get("accounts")
        allowed_accounts = wanted_accounts if isinstance(wanted_accounts, list) else [wanted_accounts] if wanted_accounts else []
        if wanted_accounts is not None and (not allowed_accounts or any(item not in ("bypass", "mock", "test") for item in allowed_accounts)):
            problems.append(f"{where}: accounts names an unknown accounts mode")
        needed_accounts = entry.get("needs_accounts")
        valid_modes = ("bypass", "mock", "test")
        valid = isinstance(needed_accounts, str) and needed_accounts in valid_modes
        valid = valid or (isinstance(needed_accounts, list) and bool(needed_accounts) and
                          all(isinstance(mode, str) and mode in valid_modes for mode in needed_accounts))
        if needed_accounts is not None and not valid:
            problems.append(f"{where}: needs_accounts is one of bypass, mock, test, or a non-empty list of them")
        if infer_entry_modes:
            if accounts == "bypass":
                entry_accounts = entry_check_accounts(suite, entry)
                mode_skip = None
            else:
                entry_accounts = accounts
                mode_skip = entry_accounts_skip_reason(entry, accounts)
        else:
            entry_accounts = accounts
            mode_skip = entry_accounts_skip_reason(entry, accounts)
        foreground_wait = entry.get("foreground_wait")
        if foreground_wait is not None and foreground_wait != "tin-read":
            problems.append(f'{where}: foreground_wait may only be "tin-read"')
        elif foreground_wait == "tin-read" and (entry.get("runner") is not None or entry_accounts != "mock"):
            problems.append(f'{where}: foreground_wait "tin-read" needs a mock recipe entry')
        runner_step = entry.get("runner")
        if runner_step is not None:
            if mode_skip:
                continue
            if not name or name in seen:
                problems.append(f"{where}: needs a unique name")
            seen.add(name)
            if runner_step not in RUNNER_STEPS:
                problems.append(f"{where}: unknown runner step {runner_step!r}")
            elif runner_step not in runner_allowances:
                problems.append(f'{where}: runner step {runner_step!r} is not in the suite\'s "runner_steps" allowance')
            if runner_step in RUNNER_STEPS and entry_accounts != "mock":
                problems.append(f"{where}: {runner_step} needs --accounts mock")
            if runner_step in (RUNNER_STEP_AWAIT_MOCK_RELAY_SUBMISSION, RUNNER_STEP_ASSERT_MOCK_RELAY_COUNT) \
                    and not suite.get("runner_mock_relay"):
                problems.append(f"{where}: {runner_step} needs the suite's mock relay")
            if entry_files(entry):
                problems.append(f"{where}: a runner step names no recipe file")
            continue
        # A file that is missing or does not parse is broken in every accounts mode: check it before the
        # mode's skip, or a suite whose recipes are all another mode's (the lock suites are mock-only) checks
        # clean while naming files that do not exist.
        files = entry_files(entry)
        if not files:
            problems.append(f"{where}: names no recipe file (file, phone, desktop or a target)")
        parsed = {}
        for file in dict.fromkeys(files):
            path = (base / file).resolve()
            if not path.is_file():
                problems.append(f"{where}: {file} does not exist")
                continue
            try:
                parsed[file] = recipe_steps(path)
            except SuiteError as error:
                problems.append(f"{where}: {error}")
        if mode_skip:
            continue
        if not name or name in seen:
            problems.append(f"{where}: needs a unique name")
        seen.add(name)
        entry_runner_params = runner_params if entry_accounts == "mock" else {}
        supplied = set(params) | set(entry.get("set") or {}) | set(entry.get("resolve") or {}) | set(entry_runner_params)
        for file in dict.fromkeys(files):
            if file not in parsed:
                continue
            path = (base / file).resolve()
            steps = parsed[file]
            problems.extend(f"{where}: {problem}" for problem in relaunch_structure_problems(path))
            missing = sorted(placeholders(path) - supplied)
            if missing:
                problems.append(f"{where}: {file} uses ${', $'.join(missing)}, which the suite does not supply")
            if is_json_recipe(path):
                used_placeholders = placeholders(path)
                for param in sorted(used_placeholders - recipe_declared_params(path)):
                    problems.append(f"{where}: {file}: placeholder ${param} is not declared in recipe.params "
                                    f"(write $${param} for a literal)")
                for param in sorted(recipe_declared_params(path) - used_placeholders):
                    problems.append(f"{where}: {file}: param `{param}` is declared but no step uses ${param}")
            bound = {**params, **(entry.get("set") or {}), **entry_runner_params}
            if entry.get("observe") and entry.get("sign_in"):
                problems.append(f"{where}: observe and sign_in are mutually exclusive")
            for step in steps:
                if step.get("key_delay_ms") is not None and step.get("op") != "type":
                    problems.append(f"{where}: {file}: key_delay_ms on {step.get('op')} (only type is paced)")
                if entry.get("observe") and step.get("op") not in OBSERVE_RECIPE_OPS:
                    problems.append(f"{where}: {file}: observe recipes may use only "
                                    f"{', '.join(sorted(OBSERVE_RECIPE_OPS))} (step {step.get('id') or step.get('op')})")
            for context in feature_check_contexts(feature_check):
                target, form_factor = context["target"], context["form_factor"]
                primaries = {variant(entry, form_factor, target)}
                if isinstance(entry.get("send_variants"), dict):
                    primaries.add(variant(entry["send_variants"], form_factor, target))
                primaries.discard(None)
                fallback = fallback_variant(entry, form_factor) if feature_check == "static" else None
                if file not in primaries | {fallback}:
                    continue
                fallback_only = file == fallback and file not in primaries
                features = set(context.get("features") or ())
                for position, step in enumerate(steps, 1):
                    feature = step_feature(step)
                    if not feature or feature in features:
                        continue
                    if step.get("op") == "system" and (
                            (target == "ios" and step.get("action") in ("background", "foreground")) or
                            (target in ("windows", "android", "macos") and step.get("action") == "foreground")):
                        continue
                    if not fallback_only and host_need_covers(entry, feature, context):
                        continue
                    step_id = step.get("id") or f"s{position}"
                    problems.append(f"{where}: {file}: step {step_id} needs {feature}, which {target} "
                                    f"{form_factor} hosts do not list in hello.features")
            ids = step_ids(path)
            used_by_step = recipe_step_params(path)
            for param, spec in (entry.get("resolve") or {}).items():
                try:
                    after = resolve_after(param, spec, ids, used_by_step)
                except SuiteError as error:
                    problems.append(f"{where}: {file}: {error}")
                    continue
                if after is None:
                    continue
                if after not in ids:
                    problems.append(f"{where}: {file}: ${param} resolves after {after!r}, which is not a step id")
                    continue
                cut = ids.index(after) + 1
                for index in range(cut):
                    if param in used_by_step[index]:
                        problems.append(f"{where}: {file} uses ${param} at {ids[index]}, at or before its resolve's "
                                        f"after step {after}")
                        break
                if is_json_recipe(path):
                    for needed, dependent in needs_edges_cut(steps, ids, cut):
                        problems.append(f"{where}: {file}: ${param} resolves after {after!r}, cutting the needs edge "
                                        f"{needed} -> {dependent}")
            problems += [f"{where}: {problem}" for problem in step_problems(steps, bound, file, entry,
                                                                            accounts=entry_accounts)]
            if any(step.get("key_delay_ms") is not None for step in steps) and not file_needs_cli(entry, file):
                send_variants = entry.get("send_variants")
                send_files = [send_variants[key] for key in VARIANT_KEYS if send_variants.get(key)] \
                    if isinstance(send_variants, dict) else []
                cli_key = "send_needs_cli" if file in send_files else "needs_cli"
                problems.append(f"{where}: {file} paces typing (key_delay_ms): mark it \"{cli_key}\": \"0.4.1\" "
                                "with a fallback")
        may_scroll = entry.get("may_scroll")
        lists = may_scroll.values() if isinstance(may_scroll, dict) else [may_scroll] if may_scroll is not None else []
        known_ids = set()
        for file in files:
            if (base / file).resolve().is_file():
                try:
                    known_ids.update(step_ids((base / file).resolve()))
                except SuiteError:
                    pass
        for ids_allowed in lists:
            if not isinstance(ids_allowed, list) or not all(isinstance(i, str) for i in ids_allowed):
                problems.append(f"{where}: may_scroll is a list of step ids (or a map of them by target or form factor)")
                continue
            for step_id in ids_allowed:
                if step_id not in known_ids:
                    problems.append(f"{where}: may_scroll names {step_id!r}, which no recipe file of it has")
    return problems


# --- The run log, with the token and the machine's home kept out ----------------------------------------------------

def home_path_spellings():
    """This machine's home in the spellings a native or JSON-escaped path can use."""
    try:
        home = str(Path.home())
    except (OSError, RuntimeError):
        return []
    if not home or home in ("/", "\\"):
        return []
    spellings = {home}
    if os.name == "nt":
        spellings.add(home.replace("\\", "/"))
        spellings.add(home.replace("\\", "\\\\"))
    return sorted(spellings, key=len, reverse=True)


def portable_home_text(text):
    """`text` with this machine's home replaced by the platform's home variable."""
    text = str(text)
    replacement = "%USERPROFILE%" if os.name == "nt" else "$HOME"
    flags = re.IGNORECASE if os.name == "nt" else 0
    for spelling in home_path_spellings():
        text = re.sub(re.escape(spelling) + r"(?![A-Za-z0-9._-])", replacement, text, flags=flags)
    return text


def portable_evidence_value(value):
    """`value` with every home path made portable, preserving the JSON shape."""
    if isinstance(value, str):
        return portable_home_text(value)
    if isinstance(value, dict):
        return {(portable_home_text(key) if isinstance(key, str) else key): portable_evidence_value(item)
                for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [portable_evidence_value(item) for item in value]
    return value


class RunLog:
    """One line per action: time, verb, target, result, milliseconds. Every secret given is masked in it."""

    def __init__(self, path=None, secrets_=(), echo=True):
        self.path = Path(path) if path else None
        self.secrets = [s for s in secrets_ if s]
        self.echo = echo
        self.lines = []

    def redact(self, text):
        text = str(text)
        for secret in self.secrets:
            for spelling in dict.fromkeys((secret, secret.strip())):
                if spelling:
                    text = text.replace(spelling, "•" * 8)
        return text

    def line(self, verb, target, result, ms):
        stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"
        text = self.redact("\t".join([stamp, verb, str(target), " ".join(str(result).split()), f"{int(ms)}ms"]))
        self.lines.append(text)
        if self.path:
            with self.path.open("a", encoding="utf-8") as out:
                out.write(text + "\n")
        if self.echo:
            print(text, flush=True)
        return text


# --- gpui-agent ---------------------------------------------------------------------------------------------------

class Agent:
    """The gpui-agent command line against one control plane."""

    def __init__(self, cli, addr, env, log, reply_timeout_ms=None):
        self.cli, self.addr, self.env, self.log = cli, addr, env, log
        self.reply_timeout_ms = reply_timeout_ms

    def command(self, *args):
        base = [self.cli, "--addr", self.addr]
        if self.reply_timeout_ms:
            base += ["--reply-timeout-ms", str(self.reply_timeout_ms)]
        return base + [str(arg) for arg in args]

    def run(self, *args, timeout=600, input_text=None):
        try:
            done = run_child(self.command(*args), capture_output=True, text=True, env=self.env, timeout=timeout,
                                  input=input_text)
        except subprocess.TimeoutExpired:
            return 124, "", f"gpui-agent {args[0]} did not answer in {timeout} s"
        except OSError as error:
            return 127, "", f"cannot run {self.cli}: {error}"
        return done.returncode, done.stdout, done.stderr

    def json(self, *args, timeout=60):
        code, out, err = self.run(*args, timeout=timeout)
        return code, first_json(out), (err or out).strip()

    def hello(self):
        code, data, _ = self.json("hello", timeout=15)
        if code or not isinstance(data, dict):
            return None
        return data.get("hello", data)

    def snapshot(self):
        code, data, err = self.json("snapshot", timeout=60)
        if code or not isinstance(data, dict):
            raise SuiteError(f"snapshot failed: {self.log.redact(err)[-300:]}")
        return data

    def keybindings(self):
        code, data, err = self.json("keybindings", timeout=30)
        if code or not isinstance(data, dict):
            raise SuiteError(f"keybindings failed: {self.log.redact(err)[-300:]}")
        rows = data.get("result", data).get("keybindings") if isinstance(data.get("result", data), dict) else None
        if not isinstance(rows, list):
            raise SuiteError("keybindings failed: the answer has no keybindings list")
        return rows


def first_json(text):
    """The first JSON object in `text` (the CLI prints one; stray lines around it are ignored)."""
    text = text or ""
    start = text.find("{")
    while start >= 0:
        try:
            return json.JSONDecoder().raw_decode(text[start:])[0]
        except ValueError:
            start = text.find("{", start + 1)
    return None


def tree_nodes(snapshot):
    """Every node of a snapshot, depth first in tree order: each object with an `id` and a `role`, wherever the
    CLI's reply nests the tree (`{"tree": {"nodes": [...]}}`, `{"nodes": [...]}`, ...)."""
    stack = [snapshot]
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            if "id" in item and "role" in item:
                yield item
            stack.extend(reversed(list(item.values())))
        elif isinstance(item, list):
            stack.extend(reversed(item))


def assert_sign_in_gate(agent, timeout_s=30, poll_s=0.5, sleep=time.sleep, now=time.monotonic):
    """Wait, bounded, for the freshly launched mock-mode app's account gate. A node that can exist only past the gate
    (`setup-root`, `home` or `sign-in`) refuses at once, before the timeout."""
    deadline = now() + timeout_s
    while True:
        ids = {node.get("id") for node in tree_nodes(agent.snapshot())}
        if SIGN_IN_GATE_NODE in ids:
            return
        past = next((node for node in PAST_SIGN_IN_GATE_NODES if node in ids), None)
        if past:
            raise SuiteError(f"the app started past the sign-in gate ({past} appeared before {SIGN_IN_GATE_NODE}): "
                             "a bypass reached it; one can come from the repository .env, a wrapper that passes "
                             "BIR_AUTH_BYPASS, Android dev.env, or the Simulator's SIMCTL_CHILD_* environment")
        if now() >= deadline:
            raise SuiteError(f"the sign-in gate did not appear: no {SIGN_IN_GATE_NODE} within {timeout_s:g}s")
        sleep(poll_s)


def for_host(value, context):
    """A suite field that may differ per host: a plain value, or a map keyed by target (macos, ios, ...) or form factor
    (phone, desktop), the target first. None when the map names neither."""
    if not isinstance(value, dict):
        return value
    return value.get(context["target"], value.get(context["form_factor"]))


def resolve(spec, snapshot):
    """The value a resolve spec picks from a snapshot: the id (or the `group` of `id_regex`) of the first node that
    matches every given field: `id`, `id_regex`, `role` (one or a list), `name`, `name_regex`, `visible`. None when none does."""
    return resolve_node(spec, snapshot)[0]


def resolve_node(spec, snapshot):
    """(value, node) of [`resolve`]; (None, None) when no node matches."""
    for node in tree_nodes(snapshot):
        if "id" in spec and node.get("id") != spec["id"]:
            continue
        match = None
        if "id_regex" in spec:
            match = re.search(spec["id_regex"], str(node.get("id", "")))
            if not match:
                continue
        roles = spec.get("role")
        if roles is not None and node.get("role") not in (roles if isinstance(roles, list) else [roles]):
            continue
        if "name" in spec and node.get("name") != spec["name"]:
            continue
        if "name_regex" in spec and not re.search(spec["name_regex"], str(node.get("name", ""))):
            continue
        if "visible" in spec and bool(node.get("visible", True)) != bool(spec["visible"]):
            continue
        if match and spec.get("group") is not None:
            return match.group(spec["group"]), node
        return node.get("id"), node
    return None, None


def redact_file(path, log):
    """`path` rewritten with every secret of `log` masked (a file another program wrote: the receipt, the app's log)."""
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return
    masked = portable_home_text(log.redact(text))
    if masked != text:
        Path(path).write_text(masked, encoding="utf-8")


AFTER_SCROLLS = re.compile(r"after (\d+) scroll\(s\) towards the middle")


def step_scrolled(step):
    """How many times a step scrolled its target clear of a cover first: the plug's `scrolled` result (#28), or, for a
    step refused after scrolling, the count its error names ("… after N scroll(s) towards the middle")."""
    if not isinstance(step, dict):
        return 0
    result = step.get("result")
    count = result.get("scrolled") if isinstance(result, dict) else None
    if isinstance(count, int) and not isinstance(count, bool) and count > 0:
        return count
    match = AFTER_SCROLLS.search(step.get("error") or "")
    return int(match.group(1)) if match else 0


def scroll_check(receipt, entry, context):
    """({step id: times scrolled}, (step id, error) of the first step that scrolled without the suite allowing it).

    A press that would have been refused as occluded now scrolls its container and retries by default (#28), so a
    step written to fail when a layout moved its target under something could pass by scrolling. A step may scroll
    only when the suite entry lists its id in `may_scroll` for this host (a floating cover is expected there)."""
    steps = receipt.get("steps") if isinstance(receipt, dict) else None
    scrolled = {step.get("id"): step_scrolled(step) for step in steps or [] if step_scrolled(step)}
    allowed = for_host(entry.get("may_scroll"), context) or []
    for step_id, count in scrolled.items():
        if step_id not in allowed:
            return scrolled, (step_id, f"this step scrolled {count} time(s) to reach its target; add {step_id!r} to "
                                       "this suite entry's \"may_scroll\" if that is intended")
    return scrolled, None


def failing_step(receipt):
    """(id, error, error_code) of the step a partial receipt failed at, or of the run itself."""
    if not isinstance(receipt, dict):
        return None, "no receipt", None
    for step in receipt.get("steps") or []:
        if not step.get("ok"):
            return step.get("id"), step.get("error"), step.get("error_code")
    return receipt.get("step"), receipt.get("error"), receipt.get("error_code")


def wants_line_of(path, step_id):
    """For a `.wants` recipe, the source line of step `sN` (gpui-agent numbers them s1, s2, ... in file order)."""
    match = re.fullmatch(r"s(\d+)", str(step_id or ""))
    if not match or str(path).endswith(".json"):
        return None
    lines = [line for line in recipe_text_lines(Path(path).read_text(encoding="utf-8"))
             if line.strip() and not line.lstrip().startswith("#")]
    index = int(match.group(1)) - 1
    return lines[index].strip() if 0 <= index < len(lines) else None


def resolve_param(param, spec, agent, log):
    """Resolve one suite parameter from a fresh snapshot or keybinding catalog, logging exactly what happened."""
    t0 = time.monotonic()
    node = None
    if isinstance(spec, dict) and spec.get("keybinding_chords"):
        wanted = {str(chord).lower() for chord in spec["keybinding_chords"]}
        value = None
        try:
            for row in agent.keybindings():
                if str(row.get("chord", "")).lower() in wanted:
                    value = row.get("id")
                    break
        except SuiteError as error:
            why = str(error)
        else:
            why = "no keybinding has chord " + "/".join(sorted(wanted))
    else:
        try:
            value, node = resolve_node(spec, agent.snapshot())
        except SuiteError as error:
            value, why = None, str(error)
        else:
            why = "no node matches " + json.dumps(spec)
    log.line("resolve", f"${param}", value or why, (time.monotonic() - t0) * 1000)
    return value, node, why


def write_recipe_slices(path, points, folder):
    """Write the slices of `path` cut after the given step positions into `folder`, with id maps back to the original."""
    ids = step_ids(path)
    endpoints = sorted(set(points))
    if not endpoints or endpoints[-1] < len(ids):
        endpoints.append(len(ids))
    json_recipe = is_json_recipe(path)
    if json_recipe:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        source = data["steps"]
    else:
        source = [line.strip() for line in recipe_text_lines(Path(path).read_text(encoding="utf-8"))
                  if line.strip() and not line.lstrip().startswith("#")]
    parts = []
    start = 0
    for number, end in enumerate(endpoints, 1):
        if end <= start:
            continue
        part_path = Path(folder) / f"slice-{number}{'.json' if json_recipe else '.wants'}"
        original_ids = ids[start:end]
        if json_recipe:
            part_steps = source[start:end]
            part = dict(data)
            part["steps"] = part_steps
            if isinstance(part.get("params"), list):
                used = set()
                for step in part_steps:
                    used |= placeholders_in_step(step, ids)
                part["params"] = [param for param in part["params"] if param_declaration_name(param) in used]
            part_path.write_text(json.dumps(part, indent=1) + "\n", encoding="utf-8")
            local_ids = original_ids
        else:
            part_path.write_text("\n".join(source[start:end]) + "\n", encoding="utf-8")
            local_ids = [f"s{index}" for index in range(1, end - start + 1)]
        parts.append({"path": part_path, "start": start, "end": end, "number": number,
                      "ids": original_ids, "id_map": dict(zip(local_ids, original_ids))})
        start = end
    return parts


def external_system_positions(path, context):
    """The positions of a JSON recipe's system steps the runner must perform itself.

    The pinned iOS window-plane host does not implement background/foreground (hexuria/nsh-gpui-agent#52),
    the desktop hosts do not implement foreground, and an older Android host may not either. The runner
    drives those real operating-system transitions itself between gpui-agent slices. Once a host advertises the
    feature the op runs through gpui-agent itself and this list is empty.
    """
    target = context.get("target")
    actions = {"background", "foreground"} if target == "ios" else (
        {"foreground"} if target in ("windows", "android", "macos") else set())
    if not actions or not is_json_recipe(path):
        return []
    positions = []
    for index, step in enumerate(json.loads(Path(path).read_text(encoding="utf-8")).get("steps") or []):
        if step.get("op") != "system" or step.get("action") not in actions:
            continue
        if f"system.{step.get('action')}" in set(context.get("features") or ()):
            continue
        positions.append(index)
    return positions


def ios_external_system_positions(path, context):
    """The positions of a JSON recipe's iOS background/foreground steps the runner must perform itself."""
    return external_system_positions(path, context)


def write_external_system_recipe_parts(path, positions, folder):
    """Write JSON slices that omit the externally performed system steps, preserving the original step ids."""
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    source = data["steps"]
    ids = step_ids(path)
    sequence = []
    start = 0
    number = 0
    for position in positions:
        if position > start:
            number += 1
            part_path = Path(folder) / f"system-slice-{number}.json"
            part_steps = source[start:position]
            part = dict(data)
            part["steps"] = part_steps
            if isinstance(part.get("params"), list):
                used = set()
                for step in part_steps:
                    used |= placeholders_in_step(step, ids)
                part["params"] = [param for param in part["params"] if param_declaration_name(param) in used]
            part_path.write_text(json.dumps(part, indent=1) + "\n", encoding="utf-8")
            original_ids = ids[start:position]
            sequence.append({"kind": "recipe", "path": part_path, "start": start, "end": position,
                             "number": number, "ids": original_ids,
                             "id_map": dict(zip(original_ids, original_ids))})
        action = source[position].get("action")
        sequence.append({"kind": "system", "action": action, "position": position, "id": ids[position]})
        start = position + 1
    if start < len(source):
        number += 1
        part_path = Path(folder) / f"system-slice-{number}.json"
        part_steps = source[start:]
        part = dict(data)
        part["steps"] = part_steps
        if isinstance(part.get("params"), list):
            used = set()
            for step in part_steps:
                used |= placeholders_in_step(step, ids)
            part["params"] = [param for param in part["params"] if param_declaration_name(param) in used]
        part_path.write_text(json.dumps(part, indent=1) + "\n", encoding="utf-8")
        original_ids = ids[start:]
        sequence.append({"kind": "recipe", "path": part_path, "start": start, "end": len(source),
                         "number": number, "ids": original_ids,
                         "id_map": dict(zip(original_ids, original_ids))})
    return sequence


def windows_defocus_refocus(user32, hwnd, title, log, timeout=10, return_started=None):
    """Minimize then restore one Windows window so its focus loss and return are real."""
    deadline = time.monotonic() + timeout
    # SW_FORCEMINIMIZE: Windows documents this one for a different thread minimizing the window.
    user32.ShowWindow(hwnd, 11)
    while time.monotonic() < deadline:
        if user32.IsIconic(hwnd) and user32.GetForegroundWindow() != hwnd:
            log.line("windows-system", "defocus", f"{title} minimized", 0)
            break
        user32.ShowWindow(hwnd, 11)
        time.sleep(0.05)
    else:
        return f"Windows did not defocus the app window within {timeout}s"

    time.sleep(0.2)
    # The read watermark belongs here, after the app is certainly away and
    # immediately before the restore sequence starts: the mock writes a
    # request line when that request starts, so a later TIN-list line cannot
    # be an earlier account read and, by the shell's no-timer rule, is the
    # return's unfocused-to-focused read.
    if return_started is not None:
        return_started()
    # The foreground lock refuses a quiet background process unless it appears to have just heard input.
    # Pulsing Alt is the documented test harness workaround; no key reaches the app because both events are up/down
    # outside its window and the press itself is only window management, not recipe input.
    user32.keybd_event(0x12, 0, 0, 0)
    user32.keybd_event(0x12, 0, 2, 0)
    user32.ShowWindow(hwnd, 9)  # SW_RESTORE
    user32.SetForegroundWindow(hwnd)
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if user32.GetForegroundWindow() == hwnd:
            log.line("windows-system", "foreground", f"{title} foregrounded", 0)
            # The focus event is proved already; this settle only keeps the
            # next recipe press behind the app's focus-refresh work, as the
            # Android and iOS foreground paths already do.
            time.sleep(1.0)
            return None
        user32.SetForegroundWindow(hwnd)
        time.sleep(0.1)
    return f"Windows did not foreground the app window within {timeout}s"


def windows_host_process_image(image):
    """Whether one process image path is an NSH Windows host binary, independent of the window's display title."""
    return PureWindowsPath(str(image or "")).name.lower().endswith("-windows-host.exe")


def mock_request_count(path, method, target):
    """How many matching requests the loopback mock has logged, or None when its log cannot be read."""
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    exact = f"[mock-account] {method} {target}"
    return sum(1 for line in text.splitlines() if line == exact)


def mock_tax_profile_reads(path):
    """How many TIN-list GETs the loopback mock has logged, or None when its log cannot be read."""
    return mock_request_count(path, "GET", "/api/tax-profiles")


def wait_for_mock_tin_read(context, log, before, verb, timeout=10):
    """Wait until the mock account logs one TIN-list read newer than `before`; answer an error string or None."""
    path = Path(context.get("out") or "") / "mock-account.log"
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        count = mock_tax_profile_reads(path)
        if count is not None and count > before:
            log.line(verb, "tin-read", f"mock account read {count} after {before}", 0)
            return None
        time.sleep(0.1)
    return f"the return to the app did not re-read the account's TINs within {timeout}s"


def windows_system_foreground(log, timeout=10, return_started=None):
    """Bring the visible app window back to the Windows foreground; answer an error string or None.

    The window-plane host deliberately runs test apps in the background, so its semantic press cannot make the
    operating-system focus transition this recipe is proving. The runner first minimizes the real window, then
    restores and foregrounds it: the app sees the same unfocused-to-focused transition as a user leaving and
    returning. The window is found by its process image, not its display title, so renaming the app does not
    break the proof. This is the runner's one Windows window-management exception, the desktop counterpart of
    the iOS Simulator's simctl transitions.
    """
    if os.name != "nt":
        return "windows foreground can run only on Windows"
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.windll.user32
    kernel32 = ctypes.windll.kernel32
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.QueryFullProcessImageNameW.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
    kernel32.QueryFullProcessImageNameW.restype = wintypes.BOOL
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel32.CloseHandle.restype = wintypes.BOOL
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.GetWindowThreadProcessId.restype = wintypes.DWORD
    enum_proc = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    class RECT(ctypes.Structure):
        _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                    ("right", ctypes.c_long), ("bottom", ctypes.c_long)]

    def process_image(hwnd):
        pid = wintypes.DWORD()
        if not user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid)):
            return ""
        process = kernel32.OpenProcess(0x1000, False, pid.value)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not process:
            return ""
        try:
            length = wintypes.DWORD(1024)
            text = ctypes.create_unicode_buffer(length.value)
            if kernel32.QueryFullProcessImageNameW(process, 0, text, ctypes.byref(length)):
                return text.value
            return ""
        finally:
            kernel32.CloseHandle(process)

    found = []

    def each_window(hwnd, _lparam):
        image = process_image(hwnd)
        if not windows_host_process_image(image):
            return True
        length = user32.GetWindowTextLengthW(hwnd) + 1
        text = ctypes.create_unicode_buffer(length)
        user32.GetWindowTextW(hwnd, text, length)
        rect = RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rect))
        area = max(0, rect.right - rect.left) * max(0, rect.bottom - rect.top)
        found.append({"hwnd": hwnd, "title": text.value, "visible": bool(user32.IsWindowVisible(hwnd)),
                      "area": area})
        return True

    user32.EnumWindows(enum_proc(each_window), 0)
    candidates = [window for window in found if window["visible"] and window["area"] > 100]
    if not candidates:
        return "no visible NSH Windows host window is present to foreground"
    window = max(candidates, key=lambda item: item["area"])
    return windows_defocus_refocus(
        user32, window["hwnd"], window["title"], log, timeout, return_started=return_started)


def macos_host_pids():
    """The pids of the running macOS host binaries.

    A full-command match (pgrep -f) cannot serve here: the launch chain's shells carry the binary's
    path inside their own command text, so they match beside the app itself and the runner can no
    longer tell the one real host apart. `comm` is the process's own command path without arguments,
    so a host path containing a space stays one field; a wrapper shell's command is the shell.
    """
    scan = run_child(["ps", "-axo", "pid=,comm="], capture_output=True, text=True, timeout=10)
    pids = []
    for line in scan.stdout.splitlines():
        fields = line.split(None, 1)
        if len(fields) != 2 or not fields[0].isdigit():
            continue
        if fields[1].strip().endswith("-macos-host"):
            pids.append(int(fields[0]))
    return pids


def macos_system_foreground(log, timeout=10, return_started=None):
    """Activate the macOS test app process and wait for the OS to foreground it; answer an error string or None.

    The window-plane host deliberately runs test apps in the background, so its semantic press cannot make the
    operating-system focus transition this recipe is proving. The macOS host runs outside an application bundle,
    so Launch Services cannot activate it by bundle id; System Events foregrounds the process by its unix id
    instead, through the accessibility grant every proof machine's agent setup already makes, and the poll waits
    for a real key window (`AXMain`), not only the process's frontmost bit. The transition must be real: if the
    host is already frontmost, the runner first foregrounds Finder and waits for the host to leave the front.
    The process is the one host binary: the runner's own machine runs one e2e app at a time (the agent port is
    fixed), so a second match is a leftover from a crashed run and an error, not a guess.
    """
    if sys.platform != "darwin":
        return "macos foreground can run only on macOS"
    try:
        pids = macos_host_pids()
    except (OSError, subprocess.SubprocessError) as error:
        return f"macos foreground could not scan the host processes: {error}"
    if not pids:
        return "no running app host process is present to foreground"
    if len(pids) > 1:
        return (f"several host processes are running ({', '.join(str(pid) for pid in pids)}):"
                " the runner cannot tell the test app apart")
    pid = pids[0]
    activate = (f'tell application "System Events" to set frontmost of '
                f"first process whose unix id is {pid} to true")
    defocus = ('tell application "System Events" to set frontmost of '
               'first process whose name is "Finder" to true')
    frontmost = (
        'tell application "System Events"\n'
        f'  set p to first process whose unix id is {pid}\n'
        '  return frontmost of p\n'
        'end tell'
    )
    check = (
        'tell application "System Events"\n'
        f'  set p to first process whose unix id is {pid}\n'
        '  if not frontmost of p then return false\n'
        '  repeat with w in windows of p\n'
        '    if value of attribute "AXMain" of w then return true\n'
        '  end repeat\n'
        '  return false\n'
        'end tell'
    )

    def osascript(script):
        try:
            return run_child(["/usr/bin/osascript", "-e", script], capture_output=True, text=True, timeout=10)
        except (OSError, subprocess.SubprocessError) as error:
            return error

    initial = osascript(frontmost)
    if not isinstance(initial, subprocess.CompletedProcess):
        return f"macos foreground could not run osascript: {initial}"
    if initial.returncode:
        return f"macos foreground could not read pid {pid}: {(initial.stderr or initial.stdout).strip()}"
    initially_frontmost = initial.stdout.strip()
    if initially_frontmost not in ("true", "false"):
        return f"macos foreground read an unexpected frontmost state for pid {pid}: {initially_frontmost!r}"
    if initially_frontmost == "true":
        first = osascript(defocus)
        if not isinstance(first, subprocess.CompletedProcess):
            return f"macos foreground could not run osascript: {first}"
        if first.returncode:
            return f"macos foreground could not defocus pid {pid}: {(first.stderr or first.stdout).strip()}"
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            state = osascript(frontmost)
            if (isinstance(state, subprocess.CompletedProcess) and state.returncode == 0
                    and state.stdout.strip() == "false"):
                log.line("macos-system", "defocus", f"pid {pid} left the foreground", 0)
                break
            osascript(defocus)
            time.sleep(0.2)
        else:
            return f"macOS did not defocus the already-frontmost app process {pid} within {timeout}s"

    if return_started is not None:
        return_started()
    first = osascript(activate)
    if not isinstance(first, subprocess.CompletedProcess):
        return f"macos foreground could not run osascript: {first}"
    if first.returncode:
        return f"macos foreground could not activate pid {pid}: {(first.stderr or first.stdout).strip()}"
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        state = osascript(check)
        if isinstance(state, subprocess.CompletedProcess) and state.returncode == 0 and state.stdout.strip() == "true":
            log.line("macos-system", "foreground", f"pid {pid} foregrounded", 0)
            # As on Windows, let the proved focus refresh settle before the
            # next recipe press.
            time.sleep(1.0)
            return None
        osascript(activate)
        time.sleep(0.2)
    return f"macOS did not foreground the app process {pid} within {timeout}s"


def android_system_foreground(log, timeout=10, return_started=None):
    """Bring the Android test host's single-task activity forward; answer an error string or None."""
    adb = android_adb(os.environ)
    if not adb:
        return "android foreground needs adb: set ANDROID_HOME"
    serial = os.environ.get("ANDROID_SERIAL") or android_serial(adb)
    if not serial:
        return "android foreground found no online emulator"
    component = f"{ANDROID_HOST}/com.longbridge.nsh.DevActivity"
    if return_started is not None:
        return_started()
    started = run_child([adb, "-s", serial, "shell", "am", "start", "-n", component],
                        capture_output=True, text=True, timeout=30)
    if started.returncode != 0:
        return f"android foreground could not start {component}: {(started.stderr or started.stdout).strip()}"
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        activities = run_child([adb, "-s", serial, "shell", "dumpsys", "activity", "activities"],
                               capture_output=True, text=True, timeout=30).stdout
        if any(("mResumedActivity" in line or "topResumedActivity" in line) and ANDROID_HOST in line
               for line in activities.splitlines()):
            log.line("android-system", "foreground", f"{component} foregrounded", 0)
            time.sleep(1.0)
            return None
        time.sleep(0.2)
    return f"Android did not foreground {component} within {timeout}s"


def perform_external_system(action, context, log, foreground_wait=None):
    """Perform one externally sliced system transition for the current target."""
    if foreground_wait is not None:
        if action != "foreground" or foreground_wait != "tin-read":
            return f"system.{action} cannot use foreground_wait {foreground_wait!r}"
        if context.get("accounts") != "mock":
            return "foreground_wait tin-read needs the loopback mock account server"
    watermark = {}

    def return_started():
        watermark["before"] = mock_tax_profile_reads(Path(context.get("out") or "") / "mock-account.log")

    marker = return_started if foreground_wait == "tin-read" else None
    if context.get("target") == "ios":
        error = ios_system_simctl(action, context.get("ios_udid") or booted_simulator(),
                                  log, relaunch=context.get("ios_relaunch"), return_started=marker)
    elif context.get("target") == "windows" and action == "foreground":
        error = windows_system_foreground(log, return_started=marker)
    elif context.get("target") == "macos" and action == "foreground":
        error = macos_system_foreground(log, return_started=marker)
    elif context.get("target") == "android" and action == "foreground":
        error = android_system_foreground(log, return_started=marker)
    else:
        error = f"the runner cannot perform system.{action} on {context.get('target')}"
    if error:
        return error
    if foreground_wait == "tin-read":
        # The target marks the watermark after the app is certainly away and
        # immediately before it starts the return. The mock writes a request
        # line when that request starts, so only a read caused by the return
        # can raise the count; a fast read inside the foreground poll counts
        # because it still started after the return began.
        if "before" not in watermark:
            return "the foreground step did not mark where the return started"
        before = watermark["before"]
        if before is None:
            return "foreground_wait tin-read cannot read the mock account log"
        return wait_for_mock_tin_read(context, log, before, f"{context.get('target')}-system")
    return None


def ios_system_simctl(action, udid, log, relaunch=None, timeout=30, return_started=None):
    """Perform one real iOS Simulator app transition for the NshDev host and return an error string or None.

    `udid` is the run's own Simulator (never simctl's `booted` guess, which can be another machine's
    left-booted device). Foregrounding relaunches through `relaunch` — the same nsh-run-agent path as
    the first launch — because a bare `simctl launch` of a killed app starts it without the agent
    token, the device folder or the account seams: outside the control plane entirely.
    """
    if not udid:
        return (f"simctl {action} cannot target a device: the run's own booted Simulator is not identified"
                " (none or several are booted)")
    if action == "background":
        command = ["xcrun", "simctl", "openurl", udid, "https://example.com/"]
    elif not callable(relaunch):
        return ("simctl foreground cannot relaunch outside nsh-run-agent: the runner did not provide the"
                " agent relaunch path")
    else:
        command = None
    if command is not None:
        try:
            run = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                                 timeout=timeout)
        except subprocess.TimeoutExpired:
            return f"simctl {action} timed out after {timeout}s: the Simulator did not answer"
        except OSError as error:
            return f"simctl {action} could not start xcrun: {error}"
        output = (run.stderr or run.stdout or "").strip()
        log.line("ios-system", action, output or "done", 0)
        if run.returncode:
            return f"simctl {action} failed: {output}"
    else:
        if return_started is not None:
            return_started()
        refused = relaunch()
        log.line("ios-system", action, refused or "relaunched through the agent path", 0)
        if refused:
            return f"the agent-path relaunch failed: {refused}"
    # The lifecycle notification and the window's settle need wall-clock time; keep the app visibly away long
    # enough that a missing lock cannot hide inside the same frame.
    time.sleep(2.0 if action == "background" else 1.0)
    return None


def run_external_system_recipe(result, entry, path, params, folder, log, context, agent, recorder, positions, note, started):
    """Run one JSON recipe around externally performed system steps."""
    sequence = write_external_system_recipe_parts(path, positions, folder)
    parts = [item for item in sequence if item["kind"] == "recipe"]
    runs = []
    terminal = None
    system_error = None
    for item in sequence:
        if item["kind"] == "system":
            system_error = perform_external_system(
                item["action"], context, log, foreground_wait=entry.get("foreground_wait"))
            if system_error:
                terminal = {"part": parts[-1] if parts else {"id_map": {}}, "code": 1, "stdout": "",
                            "stderr": f"{item['id']}: {system_error}", "receipt": None, "receipt_path": None}
                break
            continue
        code, stdout, stderr, receipt, receipt_path = run_recipe_file(
            agent, item["path"], params, entry, folder, log, receipt_name=f"system-slice-{item['number']}-receipt.json",
            screenshot_dir=folder / f"system-slice-{item['number']}-shots")
        run = {"part": item, "code": code, "stdout": stdout, "stderr": stderr, "receipt": receipt,
               "receipt_path": receipt_path}
        runs.append(run)
        if not (code == 0 and isinstance(receipt, dict) and receipt.get("ok")):
            terminal = run
            break
    if terminal is None:
        if runs:
            terminal = runs[-1]
        else:
            terminal = {"part": {"id_map": {}}, "code": 1, "stdout": "", "stderr": "no non-system steps",
                        "receipt": None, "receipt_path": None}
    step_hint = None
    if terminal.get("receipt") is None and terminal.get("part"):
        mapped_stderr, step_hint = map_slice_stderr(path, terminal["part"], terminal.get("stderr") or "")
        terminal = {**terminal, "stderr": mapped_stderr}
    if recorder:
        result["video"] = recorder.stop()
    merged, merged_path = write_merged_receipt(path, parts, runs, folder)
    redact_file(merged_path, log)
    return finish_recipe(result, entry, path, terminal["code"], terminal["stdout"], terminal["stderr"], merged, note,
                         started, context, agent, log, folder, step_hint=step_hint, params=params)


def materialize_explicit_screenshots(receipt, receipt_path, folder):
    """Copy a host-written explicit screenshot op's PNG into the recipe evidence folder.

    Automatic flagged captures already receive unique names under --screenshot-dir. An explicit
    `{"op": "screenshot", "path": "name.png"}` names only the host-confined scratch file, so two runs
    would otherwise overwrite one another. The receipt is rewritten to the evidence copy.
    """
    if not isinstance(receipt, dict):
        return receipt
    changed = False
    folder = Path(folder)
    for step in receipt.get("steps") or []:
        result = step.get("result")
        if not isinstance(result, dict) or step.get("screenshot"):
            continue
        raw = result.get("path")
        if not isinstance(raw, str) or not raw:
            continue
        source = Path(raw)
        try:
            if not source.is_file() or source.read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
                continue
            target = folder / f"{step.get('id') or 'shot'}-explicit.png"
            if source.resolve() == target.resolve():
                continue
            shutil.copy2(source, target)
        except OSError:
            continue
        result["path"] = str(target)
        changed = True
    if changed:
        Path(receipt_path).write_text(json.dumps(receipt, indent=1), encoding="utf-8")
    return receipt


def run_recipe_file(agent, path, params, entry, folder, log, receipt_name="receipt.json", screenshot_dir=None):
    """Run one recipe file through gpui-agent and return its process result, parsed receipt and receipt path."""
    used = placeholders(path)
    receipt_path = Path(folder) / receipt_name
    args = ["recipe", "--schema", SCHEMA, "run", path]
    for key in sorted(used):
        args += ["--set", f"{key}={params[key]}"]
    args += ["--receipt-out", receipt_path, "--screenshot-dir", screenshot_dir or folder, "--screenshot-flagged"]
    if entry.get("yes"):
        args.append("--yes")
    code, stdout, stderr = agent.run(*args, timeout=entry.get("timeout_s", 900))
    receipt = materialize_explicit_screenshots(first_json(stdout), receipt_path, folder)
    redact_file(receipt_path, log)
    return code, stdout, stderr, receipt, receipt_path


def write_merged_receipt(path, parts, runs, folder):
    """One receipt for a split recipe, with every `.wants` step id mapped back to its original sN."""
    merged = {}
    fingerprints = []
    elapsed_ms = 0
    for run in runs:
        receipt = run["receipt"]
        if isinstance(receipt, dict):
            for key, value in receipt.items():
                if key not in ("steps", "ok", "recipe"):
                    merged[key] = value
            if receipt.get("fingerprint") is not None:
                fingerprints.append(receipt["fingerprint"])
            try:
                elapsed_ms += int(receipt.get("elapsed_ms") or 0)
            except (TypeError, ValueError):
                pass
    steps = []
    for run in runs:
        receipt = run["receipt"]
        if not isinstance(receipt, dict):
            continue
        for step in receipt.get("steps") or []:
            item = dict(step)
            item["id"] = run["part"]["id_map"].get(item.get("id"), item.get("id"))
            steps.append(item)
    merged.update(v=1, recipe=Path(path).name, steps=steps, fingerprints=fingerprints, elapsed_ms=elapsed_ms,
                  split=True,
                  ok=len(runs) == len(parts) and all(
                      run["code"] == 0 and isinstance(run["receipt"], dict) and run["receipt"].get("ok")
                      for run in runs))
    receipt_path = Path(folder) / "receipt.json"
    receipt_path.write_text(json.dumps(merged, indent=1), encoding="utf-8")
    return merged, receipt_path


def map_slice_stderr(path, part, stderr):
    """Map a dead slice's stderr back to the original recipe: `(text, original step id or None)`.

    gpui-agent reports `.wants` parse errors by line. A written slice has exactly one step on each non-comment line,
    so that local line number is the local step number; `part["id_map"]` takes either form back to the original id.
    """
    text = stderr or ""
    if not text:
        return text, None
    candidates = []
    for match in re.finditer(r"step\s+`([^`]+)`", text):
        candidates.append((match.start(), match.group(1), None))
    for match in re.finditer(r"\bstep\s+([A-Za-z0-9][\w:.-]*)\b", text):
        candidates.append((match.start(), match.group(1), None))
    if not str(part["path"]).endswith(".json"):
        for match in re.finditer(r"\bline\s+(\d+)\b", text):
            candidates.append((match.start(), f"s{int(match.group(1))}", match.group(1)))
    local = line = original_step = None
    for _, candidate, candidate_line in sorted(candidates, key=lambda item: item[0]):
        if candidate in part["id_map"]:
            local, line = candidate, candidate_line
            original_step = part["id_map"][candidate]
            break
    original_path = Path(path)
    text = text.replace(str(part["path"]), str(original_path))
    if part["path"].name != original_path.name:
        text = text.replace(part["path"].name, original_path.name)
    if original_step:
        if line is not None:
            text = re.sub(rf"\bline\s+{re.escape(line)}\b", f"step {original_step}", text)
        else:
            text = re.sub(rf"step\s+`{re.escape(local)}`", f"step {original_step}", text)
            text = re.sub(rf"\bstep\s+{re.escape(local)}\b", f"step {original_step}", text)
    return text, original_step


def capture_failure_evidence(result, folder, agent, log):
    """The failure screenshot and tree the report links to, when the host can give them."""
    shot = Path(folder) / "failure.png"
    for extra in (["--inline"], []):
        shot_code, _, shot_err = agent.run("screenshot", "--out", shot, *extra, timeout=60)
        if shot_code == 0 and shot.exists():
            result["screenshot"] = str(shot)
            break
    else:
        result["screenshot_error"] = log.redact(shot_err.strip())[-200:]
    try:
        (Path(folder) / "failure-tree.json").write_text(log.redact(json.dumps(agent.snapshot(), indent=1)),
                                                        encoding="utf-8")
        result["tree"] = str(Path(folder) / "failure-tree.json")
    except SuiteError:
        pass
    except OSError as err:
        result["evidence_error"] = str(err)


def capture_final_evidence(result, entry, folder, agent, context):
    """Android proof's terminal PNG after a passing recipe. The sign-in boundary keeps its no-screenshot rule."""
    if context.get("target") != "android" or entry.get("sign_in"):
        return
    shot = Path(folder) / "final.png"
    for extra in (["--inline"], []):
        code, _, _ = agent.run("screenshot", "--out", shot, *extra, timeout=60)
        if code == 0 and shot.exists():
            result["final_png"] = str(shot)
            return


def record_capture_warnings(result, entry, capture_issues, context, folder, log):
    """Record capture validation warnings on any terminal recipe row, pass or fail."""
    if not capture_issues:
        return
    warnings = []
    for issue in capture_issues:
        capture = issue.get("path")
        relative = capture
        try:
            if capture:
                relative = Path(capture).resolve().relative_to(
                    Path(context.get("out", folder.parent)).resolve()).as_posix()
        except (OSError, ValueError, TypeError):
            pass
        problem = issue.get("problem") or "capture warning without details"
        warnings.append({"step": issue.get("step"), "capture": relative, "warning": problem})
        log.line("recipe", entry["name"], f"capture warning at {issue.get('step')}: {problem}", result["ms"])
    result["capture_warnings"] = warnings


def finish_recipe(result, entry, path, code, stdout, stderr, receipt, note, started, context, agent, log, folder,
                  step_hint=None, params=None):
    """Fill `result` from a recipe's terminal receipt, exactly as an unsplit run reports it."""
    result["ms"] = round((time.monotonic() - started) * 1000)
    scrolled, unasked = scroll_check(receipt, entry, context)
    if scrolled:
        result["scrolled"] = scrolled
    launched = context.get("launched") is not False
    capture_env = (context.get("suite_launch_env") or context.get("env")) if launched else {}
    capture_issues = proof_checks.capture_problems(
        path, receipt, capture_env, context.get("target"), context.get("form_factor"), params=params,
        use_launch_env=launched)
    if code == 0 and isinstance(receipt, dict) and receipt.get("ok"):
        if unasked:
            step, error = unasked
            result.update(status="fail", step=step, error=error, error_code="scrolled",
                          line=wants_line_of(path, step))
            record_capture_warnings(result, entry, capture_issues, context, folder, log)
            capture_failure_evidence(result, folder, agent, log)
            log.line("recipe", entry["name"], f"fail at {step}: {error}", result["ms"])
            return result
        record_capture_warnings(result, entry, capture_issues, context, folder, log)
        result["status"] = "pass"
        capture_final_evidence(result, entry, folder, agent, context)
        log.line("recipe", entry["name"], "pass" + (f" ({note})" if note else ""), result["ms"])
        return result
    step, error, error_code = failing_step(receipt)
    if step is None:
        step = step_hint
    output = stderr.strip() or stdout.strip()
    if not error or (error == "no receipt" and output):
        error = log.redact(output or f"exit {code}")[-500:]
    result.update(step=step, error=log.redact(error), error_code=error_code, line=wants_line_of(path, step))
    gap = for_host(entry.get("known_gap"), context)
    result["status"] = "known gap" if gap else "fail"
    if gap:
        result["known_gap"] = gap
    if entry.get("precondition"):
        result["note"] = "; ".join(filter(None, [note, f"precondition: {entry['precondition']}"]))
    record_capture_warnings(result, entry, capture_issues, context, folder, log)
    capture_failure_evidence(result, folder, agent, log)
    log.line("recipe", entry["name"], f"{result['status']} at {step}: {error}", result["ms"])
    return result


# --- One recipe -----------------------------------------------------------------------------------------------------

def recipe_params(suite, entry, context):
    """The params one recipe runs with. Runner-supplied fixtures come last: a suite may not replace the invented
    example.com accounts or the mock's code sequence with a real address or another code."""
    return {**(suite.get("params") or {}), **(entry.get("set") or {}), **(context.get("params") or {})}


def plan_entry(entry, suite, context):
    """What to do with `entry` on this host: (file or None, note or None, status-if-not-run or None)."""
    if entry.get("runner"):
        if context.get("accounts") != "mock":
            return None, f"runner step {entry['runner']}: needs --accounts mock", "skipped"
        return "__runner__", None, None
    form_factor, target = context["form_factor"], context["target"]
    if not account_mode_applies(entry, context.get("accounts", "bypass")):
        wanted = entry.get("accounts")
        wanted_text = "/".join(str(mode) for mode in wanted) if isinstance(wanted, list) else str(wanted)
        return None, f"needs --accounts {wanted_text}", "skipped"
    file = planned_variant(entry, form_factor, target, context.get("allow_send"))
    if not file:
        return None, f"no {form_factor} variant", "skipped"
    needed_accounts = entry.get("needs_accounts")
    if needed_accounts:
        modes = [needed_accounts] if isinstance(needed_accounts, str) else list(needed_accounts)
        if context.get("accounts", "bypass") not in modes:
            return None, "needs --accounts " + " or --accounts ".join(modes), "skipped"
    reasons = []
    need_cli = file_needs_cli(entry, file)
    if need_cli and not version_at_least(context.get("cli_version"), need_cli):
        reasons.append(f"needs gpui-agent-cli {need_cli} (this machine has {context.get('cli_version') or 'unknown'})")
    need_feature = for_host(entry.get("needs_feature"), context)
    if isinstance(need_feature, str):
        needed = [need_feature]
    elif isinstance(need_feature, (list, tuple)):
        needed = list(need_feature)
    else:
        needed = []
    missing = [feature for feature in needed if feature not in context.get("features", ())]
    if missing:
        host = entry.get("needs_host") or "a host listing " + ", ".join(missing)
        reasons.append(f"needs {host}")
    if reasons:
        fallback = entry.get("fallback")
        if isinstance(fallback, dict):
            fallback = fallback.get(form_factor) or fallback.get("file")
        if fallback:
            return fallback, "fallback: " + "; ".join(reasons), None
        return None, "; ".join(reasons), "needs"
    if entry.get("send"):
        if not context.get("allow_send"):
            return None, "needs --allow-send", SKIPPED_ALLOW_SEND
        if not send_env_ok(context["env"]):
            return None, "presses a send control: needs EBIR_TEST_ENV=1 and BIR_SFTP_DRY_RUN=1, no BIR_SFTP_LIVE", \
                "refused"
        scratch_proven = context.get("database") == "test" or (
            context.get("accounts") in ("mock", "test") and context.get("rooms_database_proven"))
        if not scratch_proven:
            return None, "presses a send control: the scratch database proof has not passed", "refused"
    if entry.get("sign_in"):
        if not context.get("launched"):
            return None, "signs in: only in an app this run launched, against the local mock account server", \
                "refused"
        if context.get("accounts") == "test":
            return None, "signs in: --accounts test signs in only as the fixed test account, before the suite", "refused"
        servers = [context["env"].get(name) for name in ACCOUNT_VARS]
        if any(server and not is_loopback_url(server) for server in servers):
            return None, "signs in: the account server is not on this machine", "refused"
    return file, None, None


def end_mock_session_now(context, log):
    """End the current loopback mock-account session as the server would, never logging its credential."""
    path = context.get("env", {}).get(ACCOUNT_FILE_VAR)
    if not path:
        return "no pinned mock account file"
    try:
        stored = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        return f"the pinned mock account file could not be read: {error}"
    access = stored.get("access_token") if isinstance(stored, dict) else None
    if not isinstance(access, str) or not access:
        return "the pinned mock account file has no access token"
    request = urllib.request.Request(
        f"{MOCK_ACCOUNT_URL}/api/auth/logout", data=b"", method="POST",
        headers={"authorization": f"Bearer {access}"})
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            status = response.status
    except urllib.error.HTTPError as error:
        status = error.code
    except (OSError, urllib.error.URLError) as error:
        return f"the mock account logout route did not answer: {error}"
    if status != 200:
        return f"the mock account logout route answered HTTP {status}"
    log.line("runner", RUNNER_STEP_END_MOCK_SESSION, "mock session ended server-side", 0)
    root = context.get("mock_relay_root")
    if root is not None:
        context["mock_relay_count_at_end"] = mock_relay_submission_count(root)
    state = context.get("mock_relay_state", {})
    if state.get("proc") is not None:
        expected = context.get("env", {}).get("BIR_RELAY_URL")
        port = int(expected.rsplit(":", 1)[1])
        stop(state["proc"], log, "mock-relay")
        try:
            proc, url, _root = start_mock_relay(
                context["just"], context["env"], context["out"], log, context["launch_timeout"], port=port)
        except SuiteError as error:
            state["proc"] = None
            return f"the accepting mock relay did not take over its port after the server-side end: {error}"
        state["proc"] = proc
        if url != expected:
            return f"the accepting mock relay took {url}, not its reserved loopback URL"
    return None


def await_mock_relay_submission_now(entry, context, log):
    """Pass when the runner-started mock relay accepted the positive-control submission."""
    root = context.get("mock_relay_root")
    if root is None:
        return "the suite has no runner-started mock relay"
    wanted = int(entry.get("count", 1))
    timeout_s = int(entry.get("timeout_ms", 30_000)) / 1000
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        count = mock_relay_submission_count(root)
        if count >= wanted:
            log.line("runner", RUNNER_STEP_AWAIT_MOCK_RELAY_SUBMISSION, f"mock relay accepted {count} submission(s)", 0)
            return None
        time.sleep(0.2)
    return f"the mock relay accepted {mock_relay_submission_count(root)} submission(s), fewer than the positive control's {wanted}"


def assert_mock_pin_reset_mails_now(context, log):
    """Pass when the mock account recorded the PIN-reset code mail and the no-code notice mail."""
    path = Path(context.get("out") or "") / "mock-account.log"
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError as error:
        return f"the mock account log cannot be read for its PIN-reset mails: {error}"
    email = mock_account_params()["account_a"]
    wanted = [
        f"[mock-account] PIN reset mail for {email}: Your eBIRForms PIN reset code",
        f"[mock-account] PIN reset mail for {email}: A PIN reset was asked for in eBIRForms",
    ]
    missing = [line for line in wanted if line not in text]
    if missing:
        return "the mock account did not record both PIN-reset mails"
    log.line("runner", RUNNER_STEP_ASSERT_PIN_RESET_MAILS, "mock account recorded the code mail and the notice mail", 0)
    return None


def assert_mock_relay_count_now(entry, context, log):
    """Pass when the mock relay's accepted count is still exactly what the server-side end captured.

    The negative proof's own words: after the server ends the session nothing more may be sent, so a count
    that moved since the end fails here even when every recipe passed."""
    root = context.get("mock_relay_root")
    if root is None:
        return "the suite has no runner-started mock relay"
    count = mock_relay_submission_count(root)
    at_end = context.get("mock_relay_count_at_end")
    if at_end is None:
        wanted = int(entry.get("count", 0))
    else:
        wanted = int(entry.get("count", at_end))
    if count == wanted:
        log.line("runner", RUNNER_STEP_ASSERT_MOCK_RELAY_COUNT, f"mock relay count holds at {count}", 0)
        return None
    return (f"the mock relay accepted {count} submission(s), not the {wanted} the server-side end left: "
            "a send escaped after the end")


def mock_tin_mail_now(entry, context, log):
    """Flip the mock account server's TIN_MAIL setting through its loopback-only test seam."""
    setting = entry.get("setting")
    if setting not in ("off", "staff", "on"):
        return f"mock-tin-mail needs a setting of off, staff or on, not {setting!r}"
    request = urllib.request.Request(
        f"{MOCK_ACCOUNT_URL}/mock-settings", data=json.dumps({"tin_mail": setting}).encode("utf-8"), method="POST",
        headers={"content-type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            status = response.status
    except urllib.error.HTTPError as error:
        status = error.code
    except (OSError, urllib.error.URLError) as error:
        return f"the mock account settings route did not answer: {error}"
    if status != 200:
        return f"the mock account settings route answered HTTP {status}"
    log.line("runner", RUNNER_STEP_MOCK_TIN_MAIL, f"mock TIN_MAIL now {setting}", 0)
    return None


def mock_copy_now(entry, context, log):
    """Flip the mock account server's copy setting through its loopback-only test seam."""
    setting = entry.get("setting")
    if setting not in ("off", "on", "waiting"):
        return f"mock-copy needs a setting of off, on or waiting, not {setting!r}"
    request = urllib.request.Request(
        f"{MOCK_ACCOUNT_URL}/mock-settings", data=json.dumps({"copy": setting}).encode("utf-8"), method="POST",
        headers={"content-type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            status = response.status
    except urllib.error.HTTPError as error:
        status = error.code
    except (OSError, urllib.error.URLError) as error:
        return f"the mock account settings route did not answer: {error}"
    if status != 200:
        return f"the mock account settings route answered HTTP {status}"
    log.line("runner", RUNNER_STEP_MOCK_COPY, f"mock copy now {setting}", 0)
    return None


def post_mock_details(tin, fields):
    """POST one fields object to the mock account's test-only details seam; the failure text or None."""
    body = json.dumps({"fields": fields}).encode("utf-8")
    request = urllib.request.Request(
        f"{MOCK_ACCOUNT_URL}/api/tax-profiles/{tin}/test-details", data=body, method="POST",
        headers={"content-type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            status = response.status
    except urllib.error.HTTPError as error:
        status = error.code
    except (OSError, urllib.error.URLError) as error:
        return f"the mock account test-details route did not answer: {error}"
    if status != 200:
        return f"the mock account test-details route answered HTTP {status}"
    return None


def tin_log_label(tin):
    """One non-identifying TIN label for evidence logs: never the full taxpayer number."""
    digits = "".join(ch for ch in tin if ch.isdigit())
    return f"TIN ending {digits[-4:]}" if len(digits) >= 4 else "an unprinted TIN"


def seed_mock_details_now(seed, log):
    """Seed one suite `mock_seed_details` row — [tin, fields] — as the details another device wrote before sign-in."""
    if not isinstance(seed, list) or len(seed) != 2 or not isinstance(seed[0], str) or not isinstance(seed[1], dict):
        return 'every row is [tin, fields]'
    error = post_mock_details(seed[0], seed[1])
    if error:
        return error
    log.line("runner", "mock-seed-details", f"details of {tin_log_label(seed[0])} seeded server-side", 0)
    return None


def set_mock_details_now(entry, context, log):
    """Move the mock account's details of one TIN as another device's write would, never logging the credential.

    The version moves up one server-side, so a device whose base is the older version meets a 409 or a
    server-side change exactly as if a second device had written. Test-only seam of the mock account server."""
    path = context.get("env", {}).get(ACCOUNT_FILE_VAR)
    if not path:
        return "no pinned mock account file"
    try:
        stored = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        return f"the pinned mock account file could not be read: {error}"
    access = stored.get("access_token") if isinstance(stored, dict) else None
    if not isinstance(access, str) or not access:
        return "the pinned mock account file has no access token"
    tin = entry.get("tin")
    fields = entry.get("fields")
    if not isinstance(tin, str) or not tin.strip():
        return 'set-mock-details needs a "tin"'
    if not isinstance(fields, dict) or not fields:
        return 'set-mock-details needs a "fields" object'
    error = post_mock_details(tin, fields)
    if error:
        return error
    log.line("runner", RUNNER_STEP_SET_MOCK_DETAILS, f"details of {tin_log_label(tin)} moved server-side", 0)
    return None


def run_runner_entry(entry, context, log):
    """Run one runner-owned suite step."""
    started = time.monotonic()
    result = {"name": entry["name"], "status": None, "ms": 0, "note": None, "file": None}
    if entry.get("runner") == RUNNER_STEP_END_MOCK_SESSION:
        error = end_mock_session_now(context, log)
    elif entry.get("runner") == RUNNER_STEP_AWAIT_MOCK_RELAY_SUBMISSION:
        error = await_mock_relay_submission_now(entry, context, log)
    elif entry.get("runner") == RUNNER_STEP_ASSERT_PIN_RESET_MAILS:
        error = assert_mock_pin_reset_mails_now(context, log)
    elif entry.get("runner") == RUNNER_STEP_ASSERT_MOCK_RELAY_COUNT:
        error = assert_mock_relay_count_now(entry, context, log)
    elif entry.get("runner") == RUNNER_STEP_SET_MOCK_DETAILS:
        error = set_mock_details_now(entry, context, log)
    elif entry.get("runner") == RUNNER_STEP_MOCK_TIN_MAIL:
        error = mock_tin_mail_now(entry, context, log)
    elif entry.get("runner") == RUNNER_STEP_MOCK_COPY:
        error = mock_copy_now(entry, context, log)
    else:
        error = f"unknown runner step {entry.get('runner')!r}"
    result["status"] = "fail" if error else "pass"
    if error:
        result["error"] = error
    result["ms"] = round((time.monotonic() - started) * 1000)
    log.line("recipe", entry["name"], result["status"] + (f": {error}" if error else ""), result["ms"])
    return result


def relaunch_steps(path):
    """The positions of runner-owned `relaunch` ops in a JSON recipe (zero-based step indexes)."""
    if not is_json_recipe(path):
        return []
    return [index for index, step in enumerate(recipe_steps(path)) if step.get("op") == "relaunch"]


def without_relaunch_steps(path, output):
    """Write a JSON recipe with runner-owned relaunch steps removed, for gpui-agent validation."""
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    data["steps"] = [step for step in data.get("steps") or [] if step.get("op") != "relaunch"]
    Path(output).write_text(json.dumps(data, indent=1) + "\n", encoding="utf-8")
    return Path(output)


def normalized_relaunch_disconnect(receipt):
    """A receipt copy whose terminal no-reply is the expected disconnect before relaunch, or the original receipt."""
    if not isinstance(receipt, dict) or receipt.get("ok"):
        return receipt, False
    steps = receipt.get("steps") or []
    if not steps:
        return receipt, False
    last = steps[-1]
    if last.get("error_code") != "no_reply" or "connection closed" not in str(last.get("error") or ""):
        return receipt, False
    fixed = dict(receipt)
    fixed_steps = [dict(step) for step in steps]
    fixed_steps[-1].update(ok=True, error=None, error_code=None,
                           note="expected disconnect before runner relaunch")
    fixed["steps"] = fixed_steps
    fixed["ok"] = all(step.get("ok") for step in fixed_steps)
    return fixed, True


def relaunch_structure_problems(path):
    """Structural problems in a recipe's runner-owned relaunch ops."""
    steps = recipe_steps(path)
    at = [index for index, step in enumerate(steps) if step.get("op") == "relaunch"]
    if not at:
        return []
    if not is_json_recipe(path):
        return [f"{path}: op relaunch needs a JSON recipe"]
    problems = []
    for index in at:
        step_id = steps[index].get("id") or f"s{index + 1}"
        if index == 0:
            problems.append(f"{path}: relaunch step {step_id} has no driven step before it")
        if index == len(steps) - 1:
            problems.append(f"{path}: relaunch step {step_id} has no driven step after it")
        if index + 1 in at:
            problems.append(f"{path}: relaunch step {step_id} is consecutive with another relaunch")
    return problems


def steps_without_cross_part_needs(steps):
    """Copies of `steps` whose `needs` name only steps inside this relaunch part; sequence across parts is the runner's."""
    local = {step.get("id") for step in steps}
    fixed = []
    for step in steps:
        item = dict(step)
        needs = item.get("needs")
        if isinstance(needs, list):
            kept = [need for need in needs if need in local]
            if kept:
                item["needs"] = kept
            else:
                item.pop("needs", None)
        fixed.append(item)
    return fixed


def write_relaunch_parts(path, folder):
    """Write the non-relaunch runs of a JSON recipe, in order; each part says whether a relaunch follows it."""
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    parts = []
    current = []
    for step in data.get("steps") or []:
        if step.get("op") == "relaunch":
            if current:
                parts.append({"steps": current, "relaunch_after": True})
                current = []
            continue
        current.append(step)
    if current:
        parts.append({"steps": current, "relaunch_after": False})
    written = []
    for number, part in enumerate(parts, 1):
        part_path = Path(folder) / f"relaunch-part-{number}.json"
        piece = dict(data)
        piece["steps"] = steps_without_cross_part_needs(part["steps"])
        if isinstance(piece.get("params"), list):
            used = set()
            for step in part["steps"]:
                used |= placeholders_in_step(step, step_ids(path))
            piece["params"] = [param for param in piece["params"] if param_declaration_name(param) in used]
        part_path.write_text(json.dumps(piece, indent=1) + "\n", encoding="utf-8")
        ids = [step.get("id") or f"s{index}" for index, step in enumerate(part["steps"], 1)]
        written.append({"path": part_path, "start": 0, "end": len(part["steps"]), "number": number,
                        "ids": ids, "id_map": {step_id: step_id for step_id in ids},
                        "relaunch_after": part["relaunch_after"]})
    return written


def run_entry(index, entry, suite, context, agent, log, out):
    started = time.monotonic()
    result = {"name": entry["name"], "status": None, "ms": 0, "note": None, "file": None}
    if entry.get("runner"):
        return run_runner_entry(entry, context, log)
    folder = out / f"{index:02d}-{entry['name']}"
    result["evidence_folder"] = folder.name
    file, note, status = plan_entry(entry, suite, context)
    result["note"] = note
    if status:
        result["status"] = status
        log.line("recipe", entry["name"], f"{status}: {note}", 0)
        return result
    if entry.get("rotate"):
        if context["target"] != "ios":
            raise SuiteError(f"{entry['name']}: rotate is only for the iOS Simulator")
        rotate_ios_simulator(entry["rotate"], log)
    path = (suite["_dir"] / file).resolve()
    result["file"] = str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else str(path)
    folder.mkdir(parents=True, exist_ok=True)
    params = recipe_params(suite, entry, context)
    names = {}
    steps = recipe_steps(path)
    ids = step_ids(path)
    used_by_step = recipe_step_params(path)
    used_params = set().union(*used_by_step)
    early = []
    late = {}
    for param, spec in (entry.get("resolve") or {}).items():
        if param not in used_params:
            continue
        after = resolve_after(param, spec, ids, used_by_step)
        if after is None:
            early.append((param, spec))
            continue
        if after not in ids:
            raise SuiteError(f"{path}: ${param} resolves after {after!r}, which is not a step id")
        late.setdefault(ids.index(after) + 1, []).append((param, spec, after))
    for param, spec in early:
        value, node, why = resolve_param(param, spec, agent, log)
        if node:
            names[value] = f"{node.get('id', '')} {node.get('name', '')} {node.get('role', '')}"
        if not value:
            result.update(status="setup", step=None, error=f"${param}: {why}")
            result["ms"] = round((time.monotonic() - started) * 1000)
            return result
        params[param] = value
    # The suite was checked before the run; what a resolved id names is known only now.
    problems = step_problems(steps, params, file, entry, names, accounts=context.get("accounts", "bypass"))
    if problems:
        result.update(status="refused", error="; ".join(problems))
        log.line("recipe", entry["name"], f"refused: {result['error']}", 0)
        return result
    recorder = context["recorder"](folder) if context.get("recorder") else None
    external_positions = external_system_positions(path, context)
    if external_positions:
        return run_external_system_recipe(result, entry, path, params, folder, log, context, agent, recorder,
                                          external_positions, note, started)
    relaunch_at = relaunch_steps(path)
    if relaunch_at:
        if context.get("relaunch") is None:
            result.update(status="refused", error="op relaunch needs a desktop app launched by this runner")
            result["ms"] = round((time.monotonic() - started) * 1000)
            return result
        parts = write_relaunch_parts(path, folder)
        runs = []
        terminal = None
        for part in parts:
            number = part["number"]
            code, stdout, stderr, receipt, receipt_path = run_recipe_file(
                agent, part["path"], params, entry, folder, log, receipt_name=f"relaunch-part-{number}-receipt.json",
                screenshot_dir=folder / f"relaunch-part-{number}-shots")
            if part["relaunch_after"]:
                receipt, expected_disconnect = normalized_relaunch_disconnect(receipt)
                if expected_disconnect and receipt.get("ok"):
                    # gpui-agent cannot answer after a real quit; the relaunch itself is the proof that the process
                    # ended and came back rather than merely dropping its control socket.
                    code = 0
            run = {"part": part, "code": code, "stdout": stdout, "stderr": stderr, "receipt": receipt,
                   "receipt_path": receipt_path}
            runs.append(run)
            if not (code == 0 and isinstance(receipt, dict) and receipt.get("ok")):
                terminal = run
                break
            if part["relaunch_after"]:
                try:
                    agent = context["relaunch"]()
                except SuiteError as error:
                    terminal = {**run, "code": 1, "stderr": str(error), "receipt": None}
                    break
        if terminal is None:
            terminal = runs[-1]
        if (context.pop("relaunch_layout_proof_needed", False) and terminal["code"] == 0
                and isinstance(terminal.get("receipt"), dict) and terminal["receipt"].get("ok")):
            if not mock_layout_is_proven(context["data"], context, log, need_database=False, timeout_s=10):
                terminal = {**terminal, "code": 1,
                            "stderr": "the relaunched app did not prove the same scratch device after the recipe: " +
                                      str(context.get("layout_error") or "app.info did not answer"),
                            "receipt": None}
        if recorder:
            result["video"] = recorder.stop()
        merged, merged_path = write_merged_receipt(path, parts, runs, folder)
        redact_file(merged_path, log)
        return finish_recipe(result, entry, path, terminal["code"], terminal["stdout"], terminal["stderr"], merged,
                             note, started, context, agent, log, folder, params=params)
    if not late:
        code, stdout, stderr, receipt, _ = run_recipe_file(agent, path, params, entry, folder, log)
        if recorder:
            result["video"] = recorder.stop()
        return finish_recipe(result, entry, path, code, stdout, stderr, receipt, note, started, context, agent, log,
                             folder, params=params)

    parts = write_recipe_slices(path, sorted(late), folder)
    runs = []
    terminal = None
    for part in parts:
        number = part["number"]
        code, stdout, stderr, receipt, receipt_path = run_recipe_file(
            agent, part["path"], params, entry, folder, log, receipt_name=f"slice-{number}-receipt.json",
            screenshot_dir=folder / f"slice-{number}-shots")
        run = {"part": part, "code": code, "stdout": stdout, "stderr": stderr, "receipt": receipt,
               "receipt_path": receipt_path}
        runs.append(run)
        if not (code == 0 and isinstance(receipt, dict) and receipt.get("ok")):
            terminal = run
            break
        for param, spec, after in late.get(part["end"], []):
            value, node, why = resolve_param(param, spec, agent, log)
            if node:
                names[value] = f"{node.get('id', '')} {node.get('name', '')} {node.get('role', '')}"
            if not value:
                if recorder:
                    result["video"] = recorder.stop()
                merged, merged_path = write_merged_receipt(path, parts, runs, folder)
                redact_file(merged_path, log)
                result.update(status="setup", step=after, error=f"${param}: after {after}: {why}",
                              line=wants_line_of(path, after))
                result["ms"] = round((time.monotonic() - started) * 1000)
                capture_failure_evidence(result, folder, agent, log)
                log.line("recipe", entry["name"], f"setup at {after}: {result['error']}", result["ms"])
                return result
            params[param] = value
            problems = step_problems(steps, params, file, entry, names, accounts=context.get("accounts", "bypass"))
            if problems:
                if recorder:
                    result["video"] = recorder.stop()
                result.update(status="refused", error="; ".join(problems))
                result["ms"] = round((time.monotonic() - started) * 1000)
                log.line("recipe", entry["name"], f"refused: {result['error']}", 0)
                return result
    if terminal is None:
        terminal = runs[-1]
    step_hint = None
    if terminal["receipt"] is None:
        mapped_stderr, step_hint = map_slice_stderr(path, terminal["part"], terminal["stderr"])
        terminal = {**terminal, "stderr": mapped_stderr}
    if recorder:
        result["video"] = recorder.stop()
    merged, merged_path = write_merged_receipt(path, parts, runs, folder)
    redact_file(merged_path, log)
    return finish_recipe(result, entry, path, terminal["code"], terminal["stdout"], terminal["stderr"], merged, note,
                         started, context, agent, log, folder, step_hint=step_hint, params=params)


# --- The app ------------------------------------------------------------------------------------------------------

def port_answers(addr):
    host, _, port = addr.rpartition(":")
    try:
        with socket.create_connection((host, int(port)), timeout=0.5):
            return True
    except OSError:
        return False


def data_plane(addr):
    host, _, port = addr.rpartition(":")
    return f"{host}:{int(port) + 1}"


def mock_account_listening_line(path):
    """Whether the child's own log has the listening line mock_account prints after binding its socket."""
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False
    return any(line.startswith(MOCK_ACCOUNT_LISTENING) for line in text.splitlines())


def mock_relay_listening_url(path, offset=0):
    """The loopback URL in this relay child's own listening line, or None."""
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    for line in text[offset:].splitlines():
        if line.startswith(MOCK_RELAY_LISTENING):
            url = line[len(MOCK_RELAY_LISTENING):].strip()
            return url if is_loopback_url(url) else None
    return None


def reserve_mock_relay_port():
    """Choose this run's loopback relay port before the relay itself takes it."""
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    finally:
        sock.close()
    return port, f"http://127.0.0.1:{port}"


def start_mock_relay(just, env, out, log, timeout_s, popen=None, sleep=None, port=0, failure=None):
    """Start this run's own loopback mock relay; its inbox stays in the evidence folder."""
    popen = popen_child if popen is None else popen
    sleep = time.sleep if sleep is None else sleep
    out = Path(out)
    root = out / "mock-relay"
    command = [just, "mock-relay", "--bind", "127.0.0.1", "--port", str(port), "--dir", str(root), "--no-forward"]
    if failure is not None:
        command.extend(["--fail", failure])
    kwargs = {"cwd": ROOT, "env": env, "stderr": subprocess.STDOUT}
    if os.name == "nt":
        kwargs["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP
    else:
        kwargs["start_new_session"] = True
    log_path = out / "mock-relay.log"
    try:
        offset = log_path.stat().st_size
    except OSError:
        offset = 0
    try:
        with log_path.open("a", encoding="utf-8") as relay_log:
            kwargs["stdout"] = relay_log
            proc = popen(command, **kwargs)
    except OSError as error:
        raise SuiteError(f"mock relay: cannot start {' '.join(command)}: {error}") from None
    log.line("mock-relay", " ".join(command[1:]), "started", 0)
    t0 = time.monotonic()
    try:
        while True:
            if proc.poll() is not None:
                raise SuiteError(f"mock relay: mock_relay ended (exit {proc.returncode}) before listening; "
                                 f"see {out / 'mock-relay.log'}")
            url = mock_relay_listening_url(log_path, offset)
            if url:
                break
            if time.monotonic() - t0 >= timeout_s:
                raise SuiteError(f"mock relay: mock_relay did not listen in {timeout_s} s; see {out / 'mock-relay.log'}")
            sleep(1)
    except BaseException:
        stop(proc, log, "mock-relay")
        raise
    log.line("mock-relay", url, "listening", (time.monotonic() - t0) * 1000)
    return proc, url, root


def mock_relay_submission_count(root):
    """How many submission files the mock relay accepted into its inbox."""
    inbox = Path(root) / "inbox"
    if not inbox.is_dir():
        return 0
    return sum(1 for path in inbox.rglob("*") if path.is_file())


def mock_count_problems(path, expected):
    """Mismatches between the loopback mock's POST counts and the suite's declared proof counts."""
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ["mock-account.log is missing"]
    routes = {"ticket_posts": "POST /api/tickets", "submission_posts": "POST /api/v2/submissions"}
    problems = []
    for key, route in routes.items():
        actual = len(re.findall(rf"^\[mock-account\] {re.escape(route)}$", text, flags=re.MULTILINE))
        wanted = expected[key]
        if actual != wanted:
            problems.append(f"{route}: {actual} POST(s), expected {wanted}")
    return problems



def start_mock_account(just, env, out, log, timeout_s, popen=None, answers=None, sleep=None, state_dir=None, practice=None, seed_tins=None, tin_mail=None, copy_state=None, seed_shares=None, approve_added_tins=False, filings=None, returns_online=False):
    """Start the repository's own in-memory account mock on its fixed loopback port and wait for it.

    The command is the same one the Android development scripts use (`just mock-account --auto-approve`), with the
    loopback bind and port made explicit so `.env` cannot move it. The mock offers no health or version route, so a
    port that is already taken is refused outright instead of trusting an unidentified listener.
    """
    popen = popen_child if popen is None else popen
    answers = port_answers if answers is None else answers
    sleep = time.sleep if sleep is None else sleep
    if answers(MOCK_ACCOUNT_ADDR):
        raise SuiteError(f"--accounts mock: {MOCK_ACCOUNT_ADDR} already listens, and mock_account has no health or "
                         "version route by which the listener can be identified; stop it and rerun")
    command = [just, "mock-account", "--auto-approve", "--bind", "127.0.0.1", "--port", str(MOCK_ACCOUNT_PORT)]
    if state_dir:
        command += ["--state", str(state_dir)]
    if practice:
        command += ["--practice", practice]
    if approve_added_tins:
        command += ["--approve-added-tins"]
    for email, tin, name in seed_tins or []:
        command += ["--seed-tin", email, tin, name]
    if tin_mail:
        command += ["--tin-mail", tin_mail]
    if copy_state:
        command += ["--copy", copy_state]
    for owner, root, branch, role, grantee in seed_shares or []:
        command += ["--share", owner, root, branch, role, grantee]
    if filings:
        # In a file: `just mock-account` splits its arguments again, which would break JSON.
        record = Path(out) / "mock-filings.json"
        record.write_text(json.dumps(filings), encoding="utf-8")
        command += ["--filings", str(record)]
    if returns_online:
        command += ["--returns-online"]
    kwargs = {"cwd": ROOT, "env": env, "stderr": subprocess.STDOUT}
    if os.name == "nt":
        kwargs["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP
    else:
        kwargs["start_new_session"] = True
    out = Path(out)
    try:
        with (out / "mock-account.log").open("w", encoding="utf-8") as mock_log:
            kwargs["stdout"] = mock_log
            proc = popen(command, **kwargs)
    except OSError as error:
        raise SuiteError(f"--accounts mock: cannot start {' '.join(command)}: {error}") from None
    log.line("mock-account", " ".join(command[1:]), "started", 0)
    t0 = time.monotonic()
    try:
        while True:
            if proc.poll() is not None:
                raise SuiteError(f"--accounts mock: mock_account ended (exit {proc.returncode}) before listening "
                                 f"on {MOCK_ACCOUNT_ADDR}; see {out / 'mock-account.log'}")
            if answers(MOCK_ACCOUNT_ADDR) and mock_account_listening_line(out / "mock-account.log"):
                break
            if time.monotonic() - t0 >= timeout_s:
                raise SuiteError(f"--accounts mock: mock_account did not listen on {MOCK_ACCOUNT_ADDR} and write its "
                                 f"listening line in {timeout_s} s; see {out / 'mock-account.log'}")
            sleep(1)
    except BaseException:
        stop_mock_account(proc, log)
        raise
    log.line("mock-account", MOCK_ACCOUNT_ADDR, "listening", (time.monotonic() - t0) * 1000)
    return proc


def android_mock_reverse(env, log):
    """Point the emulator's loopback mock port at this machine's, the way scripts/run-android-windows.ps1 does."""
    adb = android_adb(env)
    if not adb:
        raise SuiteError("--accounts mock on android: no adb: set ANDROID_HOME")
    serial = env.get("ANDROID_SERIAL") or android_serial(adb)
    if not serial:
        raise SuiteError("--accounts mock on android: no Android emulator is online (adb devices)")
    t0 = time.monotonic()
    port = f"tcp:{MOCK_ACCOUNT_PORT}"
    listed = run_child([adb, "-s", serial, "reverse", "--list"], capture_output=True, text=True, timeout=30)
    if listed.returncode:
        raise SuiteError(f"--accounts mock on android: adb reverse --list failed: "
                         f"{(listed.stderr or listed.stdout).strip() or 'no error text'}")
    if any(re.search(rf"(?:^|\s){re.escape(port)}(?:\s|$)", line) for line in listed.stdout.splitlines()):
        raise SuiteError(f"--accounts mock on android: adb reverse {port} already exists; it may belong to "
                         "another run, so it is not replaced. Remove it explicitly when it is safe, then rerun")
    done = run_child([adb, "-s", serial, "reverse", port, port], capture_output=True, text=True, timeout=30)
    if done.returncode:
        raise SuiteError(f"--accounts mock on android: adb reverse {port} failed: "
                         f"{(done.stderr or done.stdout).strip() or 'no error text'}")
    log.line("mock-account", f"{serial} reverse {port}", "added", (time.monotonic() - t0) * 1000)
    return adb, serial


def remove_android_mock_reverse(reverse, log):
    """Remove only the reverse entry this run added."""
    adb, serial = reverse
    t0 = time.monotonic()
    port = f"tcp:{MOCK_ACCOUNT_PORT}"
    try:
        run_child([adb, "-s", serial, "reverse", "--remove", port], capture_output=True, timeout=30)
        log.line("mock-account", f"{serial} reverse {port}", "removed", (time.monotonic() - t0) * 1000)
    except (OSError, subprocess.SubprocessError) as error:
        log.line("mock-account", f"{serial} reverse {port}", f"not removed: {error}", 0)


def android_adb(env):
    sdk = env.get("ANDROID_HOME") or env.get("ANDROID_SDK_ROOT")
    if sdk:
        candidate = Path(sdk) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb")
        if candidate.exists():
            return str(candidate)
    return shutil.which("adb")


def android_serial(adb):
    listed = run_child([adb, "devices"], capture_output=True, text=True, timeout=30).stdout.splitlines()[1:]
    online = [line.split("\t")[0] for line in listed if line.endswith("\tdevice")]
    return online[0] if online else None


class Recorder:
    """The platform's own screen recorder for one recipe: `xcrun simctl io booted recordVideo` on the Simulator,
    `adb shell screenrecord` on the emulator (at most 180 s a file). Desktops record with the machine's recorder."""

    def __init__(self, target, folder, env, log):
        self.target, self.folder, self.log, self.env = target, Path(folder), log, env
        self.file = self.folder / "recording.mp4"
        self.proc = None
        if target == "ios":
            command = ["xcrun", "simctl", "io", "booted", "recordVideo", "--force", str(self.file)]
        elif target == "android":
            self.adb = android_adb(env)
            command = [self.adb, "shell", "screenrecord", "/sdcard/e2e-recording.mp4"] if self.adb else None
        else:
            command = None
        if command:
            try:
                self.proc = popen_child(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                time.sleep(1.0)
            except OSError as error:
                log.line("record", target, f"not started: {error}", 0)

    def stop(self):
        if not self.proc:
            return None
        self.proc.send_signal(signal.SIGINT)
        try:
            self.proc.wait(timeout=20)
        except subprocess.TimeoutExpired:
            self.proc.kill()
        if self.target == "android":
            time.sleep(1.0)
            run_child([self.adb, "pull", "/sdcard/e2e-recording.mp4", str(self.file)], capture_output=True)
            run_child([self.adb, "shell", "rm", "-f", "/sdcard/e2e-recording.mp4"], capture_output=True)
        return str(self.file) if self.file.exists() else None




def booted_ios_udid():
    """The booted iOS Simulator UDID, when exactly one is booted."""
    try:
        out = run_child(["xcrun", "simctl", "list", "devices", "booted", "-j"], capture_output=True, text=True, timeout=20).stdout
        devices = json.loads(out).get("devices", {})
    except Exception:
        return None
    booted = [device.get("udid") for runtime in devices.values() for device in runtime if device.get("state") == "Booted"]
    return booted[0] if len(booted) == 1 else None



def ios_status_bar_preset(preset, log):
    """Apply an iOS Simulator status-bar preset through devicectl (deterministic store screenshots)."""
    udid = booted_ios_udid()
    if not udid:
        raise SuiteError("the booted iOS Simulator could not be identified for its status-bar preset")
    done = run_child(["xcrun", "devicectl", "device", "simulate", "statusBar", "preset", "--device", udid, preset],
                     capture_output=True, text=True, timeout=30)
    if done.returncode:
        raise SuiteError(f"the iOS Simulator status-bar preset `{preset}` was refused: "
                         f"{(done.stderr or done.stdout).strip()[-160:]}")
    log.line("status-bar", preset, "iOS Simulator status bar set", 0)


def rotate_ios_simulator(orientation, log):
    """Rotate the booted iOS Simulator through devicectl (simctl itself has no orientation verb)."""
    udid = booted_ios_udid()
    if not udid:
        raise SuiteError("the booted iOS Simulator could not be identified for a store-shot rotation")
    value = {"landscape": "landscapeLeft", "portrait": "portrait"}.get(orientation)
    if value is None:
        raise SuiteError(f"unknown iOS Simulator orientation `{orientation}`")
    done = run_child(["xcrun", "devicectl", "device", "orientation", "set", "--device", udid, value],
                     capture_output=True, text=True, timeout=30)
    if done.returncode:
        raise SuiteError(f"the iOS Simulator would not rotate to {orientation}: "
                         f"{(done.stderr or done.stdout).strip()[-160:]}")
    log.line("rotate", value, "iOS Simulator orientation set", 0)


def launch(target, db, env, out, log, just):
    """`just nsh-run-agent <target> <db>` in its own process group, its output in OUT/app.log."""
    app_log = (out / "app.log").open("w", encoding="utf-8")
    kwargs = {"cwd": ROOT, "env": env, "stdout": app_log, "stderr": subprocess.STDOUT}
    if os.name == "nt":
        kwargs["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP
    else:
        kwargs["start_new_session"] = True
    command = [just, "nsh-run-agent", target] + ([str(db)] if db else [])
    log.line("launch", " ".join(command[1:]), "started", 0)
    return popen_child(command, **kwargs)


def stop(proc, log, what="app"):
    if proc is None:
        return
    t0 = time.monotonic()
    if proc.poll() is not None:
        if os.name == "nt":
            # The launcher can already be gone while cargo, nsh or the app remain in its tree; Windows still needs
            # the tree kill on this exit path too.
            try:
                run_child(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True, timeout=10)
            except (OSError, subprocess.SubprocessError):
                pass
        log.line("stop", what, "stopped", (time.monotonic() - t0) * 1000)
        return
    graceful = False
    try:
        if os.name == "nt":
            proc.send_signal(getattr(signal, "CTRL_BREAK_EVENT", signal.SIGTERM))
        else:
            os.killpg(proc.pid, signal.SIGINT)
        proc.wait(timeout=30)
        graceful = True
    except (OSError, subprocess.TimeoutExpired):
        try:
            if os.name == "nt":
                # Ctrl-Break reaches only the group member that handles it. taskkill /T ends just, cargo, nsh and
                # the app as one tree; proc.kill alone would leave the grandchildren behind.
                run_child(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True, timeout=10)
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
            else:
                os.killpg(proc.pid, signal.SIGKILL)
        except (OSError, subprocess.SubprocessError):
            pass
    if graceful and os.name == "nt":
        # Ctrl-Break can end the `just` launcher while cargo, nsh or the app remain in its tree. Kill the tree by
        # the launcher's pid on every Windows exit path, exactly as the timeout path does.
        try:
            run_child(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True, timeout=10)
        except (OSError, subprocess.SubprocessError):
            pass
    elif graceful:
        # The launcher can exit on SIGINT while a child in its session holds the database. The group id is the
        # launcher's pid (start_new_session); probe it and end the surviving group before scratch removal.
        try:
            os.killpg(proc.pid, 0)
        except OSError:
            pass
        else:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
                proc.wait(timeout=5)
            except (OSError, subprocess.SubprocessError):
                pass
    log.line("stop", what, "stopped", (time.monotonic() - t0) * 1000)


def stop_mock_account(proc, log):
    stop(proc, log, "mock-account")


def is_refusal(reply):
    """A gpui reply that is a refusal, even when the CLI still exits zero and returns a JSON object."""
    return isinstance(reply, dict) and (reply.get("ok") is False or bool(reply.get("error")))


def env_guard_probe(agent, timeout=30):
    """The redacted env_guard report when the data plane admits the probe; None for a refusal or malformed reply."""
    code, info, error = agent.json("invoke", "app.env_guard", timeout=timeout)
    if code or is_refusal(info) or not isinstance(info, dict):
        return None, error
    guard = find_json_key(info, "env_guard")
    if not isinstance(guard, dict):
        return None, error or "app.env_guard has no env_guard report"
    return info, error


def wait_for(agent, proc, timeout_s, log, what, probe=None):
    t0 = time.monotonic()
    while time.monotonic() - t0 < timeout_s:
        if proc is not None and proc.poll() is not None:
            log.line("wait", what, f"the app ended (exit {proc.returncode}): see app.log", (time.monotonic() - t0) * 1000)
            return None
        reply = probe(agent) if probe else agent.hello()
        if reply and not is_refusal(reply) and reply.get("ready", True):
            log.line("wait", what, "ready", (time.monotonic() - t0) * 1000)
            return reply
        time.sleep(2)
    log.line("wait", what, f"no answer in {timeout_s} s", (time.monotonic() - t0) * 1000)
    return None


def app_default_window_size():
    """The app window's configured default desktop size, validated from nsh/nsh.json."""
    path = ROOT / "nsh" / "nsh.json"
    try:
        config = json.loads(path.read_text(encoding="utf-8"))
        size = config.get("window", {}).get("defaultSize", {})
        width, height = size.get("width"), size.get("height")
    except (OSError, json.JSONDecodeError, AttributeError) as error:
        raise SuiteError(f"{path}: window.defaultSize must be an object with numeric width and height ({error})") from None
    def valid(value):
        return isinstance(value, (int, float)) and not isinstance(value, bool) \
            and math.isfinite(value) and value > 0 and int(value) == value
    if not valid(width) or not valid(height):
        raise SuiteError(f"{path}: window.defaultSize must have positive integer width and height")
    return int(width), int(height)


def linux_window_size(suite):
    """The fixed Linux proof-window size for a suite: narrow unless it opts into the app's wide default."""
    if suite.get("linux_window") == "wide":
        return app_default_window_size()
    return LINUX_NARROW_WINDOW


def maybe_size_linux_window(args, suite, log, report):
    """Size a launched Linux window for this suite; every other target and --no-launch is untouched."""
    if args.target != "linux" or args.no_launch:
        return False
    width, height = linux_window_size(suite)
    layout = "wide" if suite.get("linux_window") == "wide" else "narrow"
    return size_linux_window(log, width=width, height=height, layout=layout, report=report)


def size_linux_window(log, width=LINUX_NARROW_WINDOW[0], height=LINUX_NARROW_WINDOW[1], layout="narrow", report=None):
    """Sizes the Linux window to `width` x `height` with xdotool, as a user dragging its edge would.

    The app's `window.restoreBounds` keeps the size of its last run in the shared per-app storage
    (~/.local/share/<app id>/storage.json), which no scratch profile resets, so a window once sized one way stays
    that way on every later run. Each Linux run sizes the window itself before the first step that depends on
    layout: narrow by default, or the app's wide default for a suite with `linux_window: "wide"`. xdotool speaks
    X11 only: on Wayland, or without a DISPLAY, or without xdotool, the window keeps whatever size restoreBounds
    stored and the report says the sizing did not happen. The window is matched by the app id's window class
    (`--classname dev.goldcoders.bir`), visible windows only, never by a bare title a browser tab or helper window
    can carry."""
    def note(text):
        log.line("window", f"{width}x{height}", text, (time.monotonic() - t0) * 1000)
        if report is not None:
            report["window_size"] = f"{width}x{height}"
            report["window_layout"] = layout
            report["window_sized"] = text if text != "resized" else True
    t0 = time.monotonic()
    if os.environ.get("WAYLAND_DISPLAY") or os.environ.get("XDG_SESSION_TYPE") == "wayland":
        note("skipped: Wayland has no xdotool sizing; the window keeps its restored size")
        return False
    display = os.environ.get("DISPLAY")
    if not display:
        note("skipped: DISPLAY is not set")
        return False
    if shutil.which("xdotool") is None:
        note("skipped: xdotool is not installed; the window keeps its restored size")
        return False
    env = {**os.environ, "DISPLAY": display}
    # The window is matched by the app id's window class, never by title: a browser tab or helper window
    # titled "Buwiz Forms" must never be the one resized. A pid match would be closer still,
    # but a Linux run launches through the nsh2404 container, where the X window carries the namespace pid
    # (_NET_WM_PID 129 while the host process is in the hundred thousands), so --pid can never match there.
    search = ["xdotool", "search", "--onlyvisible", "--classname", "dev.goldcoders.bir"]
    deadline = t0 + 5
    ids = []
    while time.monotonic() < deadline:
        found = subprocess.run(search, capture_output=True, text=True, env=env)
        ids = [line for line in found.stdout.split() if line.strip()]
        if ids:
            break
        time.sleep(0.5)
    if not ids:
        note(f"no window found to resize: the {layout} layout is not certain")
        return False
    verify_deadline = time.monotonic() + 10
    while time.monotonic() < verify_deadline:
        for window_id in ids:
            sized = subprocess.run(["xdotool", "windowsize", window_id, str(width), str(height)],
                                   capture_output=True, text=True, env=env)
            if sized.returncode != 0:
                continue
            geometry = subprocess.run(["xdotool", "getwindowgeometry", window_id], capture_output=True,
                                      text=True, env=env)
            match = re.search(r"Geometry:\s*(\d+)x(\d+)", geometry.stdout)
            # The X frame reads wider than the client size the window was asked for (the GTK client-side
            # shadow pads the width: 420 asked, 448 read): accept the target size plus the frame padding.
            if match and width <= int(match.group(1)) <= width + 48 and height <= int(match.group(2)) <= height + 48:
                note("resized")
                return True
        time.sleep(0.5)
    note(f"the window would not take the size: the {layout} layout is not certain")
    return False


# --- Reports ------------------------------------------------------------------------------------------------------

def redact_evidence_value(value, log):
    """`value` with every string redacted, preserving the report's JSON shape and non-string values."""
    if isinstance(value, str):
        return log.redact(value)
    if isinstance(value, dict):
        return {(log.redact(key) if isinstance(key, str) else key): redact_evidence_value(item, log)
                for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [redact_evidence_value(item, log) for item in value]
    return value


def write_report(out, header, results):
    portable_header = portable_evidence_value(header)
    portable_results = portable_evidence_value(results)
    (out / "report.json").write_text(json.dumps({**portable_header, "recipes": portable_results}, indent=1), encoding="utf-8")
    lines = [f"# e2e {header['suite']} on {header['target']}", "",
             f"App {header.get('app_commit') or '?'}, gpui-agent-cli {header.get('cli_version') or '?'}, "
             f"host {header.get('platform') or '?'} ({header.get('form_factor') or '?'}), features: "
             f"{', '.join(header.get('features') or []) or 'none'}.", "",
             "| # | recipe | result | ms | failing step | error / note |", "|---|---|---|---|---|---|"]
    for index, r in enumerate(results, 1):
        step = r.get("step") or ""
        if r.get("line"):
            step = f"{step} `{r['line']}`"
        detail = portable_home_text(r.get("error") or r.get("note") or "")
        if r.get("known_gap"):
            detail = f"{detail} (known gap: {r['known_gap']})"
        if r.get("screenshot"):
            detail += f" [screenshot]({Path(r['screenshot']).relative_to(out).as_posix()})"
        lines.append(f"| {index} | {r['name']} | {r['status']} | {r.get('ms', 0)} | {step} | "
                     f"{' '.join(str(detail).split()).replace('|', '/')} |")
    (out / "report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def window_summary_note(header):
    """The console-summary form of the report's Linux window sizing fields."""
    sized = header.get("window_sized")
    size = header.get("window_size")
    if header.get("window_layout") != "wide":
        return "" if sized in (None, True) else f". Window sizing: {sized}"
    detail = "" if sized in (None, True) else f" sizing: {sized}"
    return f". Window {size}{detail}"


def summary(results):
    counts = {}
    for r in results:
        counts[r["status"]] = counts.get(r["status"], 0) + 1
    return ", ".join(f"{n} {'setup failure' if status == 'setup' else status}" for status, n in sorted(counts.items()))


def run_proved_nothing(results, suite, only=()):
    """Whether the run's proof entries were all skipped: sign-ins and runner steps prepare a run but prove nothing
    by themselves, so a green report where no proof entry ever ran (pass or fail) is a failure, not a proof."""
    proof_names = {entry.get("name") for entry in suite["recipes"] if not entry.get("sign_in") and not entry.get("runner")}
    if only:
        proof_names &= set(only)
    proof_results = [r for r in results if r["name"] in proof_names]
    return bool(proof_results) and not any(r["status"] in ("pass", "fail") for r in proof_results)


def find_json_key(value, wanted):
    """The first `wanted` key in a nested gpui-agent JSON reply, or None."""
    if isinstance(value, dict):
        if wanted in value:
            return value[wanted]
        return next((found for found in map(lambda item: find_json_key(item, wanted), value.values()) if found), None)
    if isinstance(value, list):
        return next((found for found in map(lambda item: find_json_key(item, wanted), value) if found), None)
    return None


def env_guard_problems(info, removed):
    """Ways an app's redacted env_guard report contradicts the launch removals (names only, never values)."""
    guard = find_json_key(info, "env_guard")
    if not isinstance(guard, dict):
        return ["app.env_guard has no env_guard report"]
    skip = set(guard.get("skip") or [])
    present = set(guard.get("present") or [])
    problems = []
    for name in removed:
        if name not in skip:
            problems.append(f"{name} is not in the app's dotenv skip list")
        if name in present:
            problems.append(f"{name} is present in the launched process")
    return problems


# --- Commands -----------------------------------------------------------------------------------------------------

def check(suite_name, cli, accounts="bypass", verbose=False, emit_wait_hints=True):
    """Every recipe of the suite checked without an app: the suite's own rules, then `gpui-agent recipe validate` for
    each file the installed client can read. Exit 0 when nothing is wrong. `all` checks every suite in the folder."""
    if suite_name == "all":
        worst = 0
        for path in suite_files():
            worst = max(worst, check(str(path), cli, accounts, verbose, emit_wait_hints=False))
        scan = wait_hints.scan_tree(RECIPES, recipe_steps)
        for line in wait_hints.hint_lines(wait_hints.scan_recipes(scan), verbose):
            print(line)
        return worst
    suite = load_suite(suite_name)
    suite_accounts = suite.get("accounts")
    note_reason = None
    if accounts in ("mock", "test") \
            and (suite_accounts is None or valid_account_modes(suite_accounts)):
        if suite_accounts is not None and not account_mode_applies(suite, accounts):
            wanted_text = "/".join(str(mode) for mode in suite_accounts) if isinstance(suite_accounts, list) \
                else str(suite_accounts)
            note_reason = f"it needs --accounts {wanted_text}"
        elif accounts != "mock" and suite_needs_mock_accounts(suite):
            note_reason = "it needs --accounts mock"
    validation_accounts = "mock" if note_reason and suite_needs_mock_accounts(suite) else accounts
    problems = check_suite(suite, extra_params={**mock_account_params(), "out": "$out"}, accounts=validation_accounts,
                           infer_entry_modes=True)
    if note_reason:
        print(f"note  the suite cannot run in --accounts {accounts}: {note_reason}")
        for problem in problems:
            print("FAIL  " + problem)
        print(f"{suite['_path'].name}: {len(suite['recipes'])} recipes, 0 files validated by gpui-agent-cli "
              f"{installed_cli_version(cli) or '?'}, {len(problems)} problem(s)")
        return 1 if problems else 0
    cli_version = installed_cli_version(cli)
    validated = 0
    if shutil.which(cli) or Path(cli).exists():
        for entry in suite["recipes"]:
            for file in entry_files(entry):
                path = (suite["_dir"] / file).resolve()
                if not path.is_file():
                    continue
                paced = any(step.get("key_delay_ms") is not None for step in recipe_steps(path))
                needed_cli = file_needs_cli(entry, file)
                if paced and not version_at_least(cli_version, needed_cli or "999.0.0"):
                    print(f"skip  {file}: paced typing needs gpui-agent-cli {needed_cli}")
                    continue
                validate_path = path
                temp_validate = None
                if relaunch_steps(path):
                    temp_validate = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8")
                    temp_validate.close()
                    validate_path = without_relaunch_steps(path, temp_validate.name)
                try:
                    done = run_child([cli, "recipe", "--schema", str(SCHEMA), "validate", str(validate_path)],
                                          capture_output=True, text=True)
                finally:
                    if temp_validate is not None:
                        Path(temp_validate.name).unlink(missing_ok=True)
                validated += 1
                if done.returncode:
                    problems.append(f"{entry['name']}: {file}: {(done.stderr or done.stdout).strip()[-300:]}")
    else:
        print(f"no {cli}: recipe files checked by this script only")
    if emit_wait_hints:
        scan = wait_hints.scan_suite(suite, recipe_steps)
        for line in wait_hints.hint_lines(wait_hints.scan_recipes(scan, chain_entries=True), verbose,
                                          root=suite["_dir"]):
            print(line)
    for problem in problems:
        print("FAIL  " + problem)
    print(f"{suite['_path'].name}: {len(suite['recipes'])} recipes, {validated} files validated by gpui-agent-cli "
          f"{cli_version or '?'}, {len(problems)} problem(s)")
    return 1 if problems else 0


def parse_args(argv):
    parser = argparse.ArgumentParser(prog="e2e", description=__doc__.split("\n\n")[0])
    parser.add_argument("target", choices=TARGETS + ("check",))
    parser.add_argument("suite", nargs="?", default="smoke")
    parser.add_argument("--db", help="database for the app (default: a new one under ~/BuwizNsh/agents)")
    parser.add_argument("--out", help="report folder (default: ~/BuwizNsh/evidence/e2e/<target>-<time>)")
    parser.add_argument("--device-root", metavar="DIR",
                        help="root folder for scratch databases, mock device folders and default --out "
                             "(overrides E2E_AGENTS_DIR; default: ~/BuwizNsh/agents and ~/BuwizNsh/evidence/e2e)")
    parser.add_argument("--addr", help=f"window plane address (default GPUI_AGENT_ADDR, else {DEFAULT_ADDR})")
    parser.add_argument("--no-launch", action="store_true", help="drive an app already started with nsh-run-agent")
    parser.add_argument("--accounts", choices=("bypass", "mock", "test"), default="bypass",
                        help="bypass the account gate (default), or run signed out against the loopback mock")
    parser.add_argument("--mock-state", metavar="DIR",
                        help="with --accounts mock: keep the mock's accounts, sessions and devices in DIR "
                             "across restarts, so a later run signs in as the same user (the mock's --state)")
    parser.add_argument("--keep-data", action="store_true", help="Android: keep the emulator's test database")
    parser.add_argument("--android-no-captures", action="store_true", help="Android: leave FLAG_SECURE on in the test run")
    parser.add_argument("--allow-send", action="store_true",
                        help="run recipes marked send (Queue): also needs EBIR_TEST_ENV=1 and BIR_SFTP_DRY_RUN=1")
    parser.add_argument("--only", action="append", default=[], help="run only this recipe (repeatable)")
    parser.add_argument("--record", action="store_true", help="iOS / Android: a recording per recipe")
    parser.add_argument("-v", "--verbose", action="store_true", help="check: print the settle-wait warning for each file")
    parser.add_argument("--form-factor", choices=("phone", "desktop"), help="override what the host reports")
    parser.add_argument("--launch-timeout", type=int, default=3600, help="seconds for the build and first window")
    parser.add_argument("--reply-timeout-ms", type=int, help="gpui-agent's wait for one reply (slow emulators)")
    parser.add_argument("--cli", default=os.environ.get("GPUI_AGENT_CLI", "gpui-agent"))
    parser.add_argument("--just", default=os.environ.get("JUST", "just"))
    args = parser.parse_args(argv)
    if args.target != "check" and args.accounts in ("mock", "test") and args.no_launch:
        raise SuiteError(f"--accounts {args.accounts} cannot run with --no-launch: the app must be one this run launched")
    if args.mock_state and args.accounts != "mock":
        raise SuiteError("--mock-state belongs to --accounts mock")
    if args.mock_state and not Path(args.mock_state).is_absolute():
        raise SuiteError(f"--mock-state needs an absolute path, not {args.mock_state}")
    if args.accounts in ("mock", "test") and args.db:
        raise SuiteError(f"--accounts {args.accounts} runs in rooms mode in its own device folder and cannot take --db")
    if args.accounts == "test" and args.allow_send:
        raise SuiteError("--accounts test refuses --allow-send: the production-account mode never rehearses a send")
    return args


@contextmanager
def termination_as_keyboard_interrupt():
    """While the runner is up, make SIGTERM and SIGHUP take the same finally path as Ctrl-C."""
    def interrupt(signum, frame):
        raise KeyboardInterrupt

    installed = []
    for name in ("SIGTERM", "SIGHUP"):
        signum = getattr(signal, name, None)
        if signum is None:
            continue
        installed.append((signum, signal.signal(signum, interrupt)))
    try:
        yield
    finally:
        for signum, previous in installed:
            signal.signal(signum, previous)


def main(argv=None):
    verification_code = os.environ.pop(VERIFICATION_CODE_ENV, None)
    try:
        args = parse_args(sys.argv[1:] if argv is None else argv)
        args.verification_code = verification_code
        if args.target == "check":
            return check(args.suite, args.cli, args.accounts, verbose=args.verbose)
        with termination_as_keyboard_interrupt():
            return run(args)
    except SuiteError as error:
        print(f"e2e: {error}", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        print("e2e: interrupted", file=sys.stderr)
        return 130


def evidence_files_with_secret(folder, secret):
    """Every evidence file under `folder` whose bytes contain `secret`."""
    if not secret:
        return []
    stripped = secret.strip()
    if not stripped:
        return []
    needles = [stripped.encode("utf-8"), stripped.encode("utf-16-le"), stripped.encode("utf-16-be")]
    found = []
    for path in sorted(Path(folder).rglob("*")):
        if path.is_file():
            try:
                content = path.read_bytes()
                if any(needle in content for needle in needles):
                    found.append(path)
            except OSError:
                pass
    return found


def evidence_file_with_secret(folder, secret):
    """The first evidence file under `folder` whose bytes contain `secret`, or None."""
    found = evidence_files_with_secret(folder, secret)
    return found[0] if found else None


def sign_in_step(agent, label, *args, input_text=None, log=None, blank_detail=False, accounts="test"):
    """One direct gpui-agent sign-in step. The verification code never appears in `args`; failures name only the step,
    because gpui-agent error output can quote what a field contains."""
    code, out, err = agent.run(*args, timeout=90, input_text=input_text)
    if code:
        detail = (err or out).strip()
        if log is not None:
            detail = log.redact(detail)
        if input_text is not None or blank_detail:
            detail = ""
        raise SuiteError(f"--accounts {accounts} sign-in failed at {label}: {detail[-240:] or 'gpui-agent refused the step'}")


def sign_in_log_target(args):
    """The target a direct sign-in step names in the evidence log, rather than its CLI option."""
    if len(args) >= 3 and args[0] == "wait-until" and args[1] == "--id":
        return args[2]
    return args[1] if len(args) > 1 else args[0]


def sign_in_mock_account(agent, log):
    """Sign the mock-mode app in as the runner's invented first account. The deterministic mock code reaches
    gpui-agent only on stdin and is never a recipe parameter, command argument or log line here."""
    t0 = time.monotonic()
    steps = [
        ("start", ("click", "gate-start-continue"), None),
        ("email page", ("wait-until", "--id", "gate-email", "--timeout-ms", "10000"), None),
        ("email", ("type", "gate-email", mock_account_params()["account_a"], "--no-read-back"), None),
        ("continue", ("click", "gate-continue"), None),
        ("code page", ("wait-until", "--id", "gate-code-boxes", "--timeout-ms", "20000"), None),
        ("code", ("type", "gate-code-boxes", "--stdin", "--no-read-back"), mock_account_params()["code_1"]),
        ("set PIN page", ("wait-until", "--id", "set-pin-page", "--timeout-ms", "20000"), None),
        ("set PIN", ("type", "set-pin-first", "--stdin", "--no-read-back"), mock_account_params()["owner_pin"]),
        ("set PIN again", ("type", "set-pin-again", "--stdin", "--no-read-back"), mock_account_params()["owner_pin"]),
        ("set PIN done", ("click", "set-pin-done"), None),
        ("signed in", ("wait-until", "--id", "setup-solo", "--timeout-ms", "30000"), None),
    ]
    for label, args, stdin in steps:
        step_t0 = time.monotonic()
        sign_in_step(agent, label, *args, input_text=stdin, log=log,
                     blank_detail=label in ("code", "set PIN", "set PIN again", "signed in"), accounts="mock")
        log.line("sign-in-mock", sign_in_log_target(args), label,
                 (time.monotonic() - step_t0) * 1000)
    return {"name": "sign-in-mock", "status": "pass", "ms": int((time.monotonic() - t0) * 1000), "steps": []}


def sign_in_test_account(agent, code, log, before_code=None, pending=None):
    """Sign the launched app in as the fixed production test account, through its real sign-in page. The fixed
    verification code reaches gpui-agent only on stdin and is never a recipe parameter, command argument or log line."""
    t0 = time.monotonic()
    steps = [
        ("start", ("click", "gate-start-continue"), None),
        ("email page", ("wait-until", "--id", "gate-email", "--timeout-ms", "10000"), None),
        ("email", ("type", "gate-email", TEST_ACCOUNT_EMAIL, "--no-read-back"), None),
        ("continue", ("click", "gate-continue"), None),
        ("code page", ("wait-until", "--id", "gate-code-boxes", "--timeout-ms", "20000"), None),
        ("code", ("type", "gate-code-boxes", "--stdin", "--no-read-back"), code),
        ("set PIN page", ("wait-until", "--id", "set-pin-page", "--timeout-ms", "20000"), None),
        ("set PIN", ("type", "set-pin-first", "--stdin", "--no-read-back"), TEST_ACCOUNT_DEVICE_PIN),
        ("set PIN again", ("type", "set-pin-again", "--stdin", "--no-read-back"), TEST_ACCOUNT_DEVICE_PIN),
        ("set PIN done", ("click", "set-pin-done"), None),
        ("signed in", ("wait-until", "--id", "setup-solo", "--timeout-ms", "30000"), None),
    ]
    for label, args, stdin in steps:
        if label == "code" and before_code is not None:
            before_code()
        step_t0 = time.monotonic()
        sign_in_step(agent, label, *args, input_text=stdin, log=log,
                     blank_detail=label in ("code", "signed in"))
        if pending is not None and label == "continue":
            pending(True)
        if pending is not None and label == "signed in":
            pending(False)
        log.line("sign-in-test", sign_in_log_target(args), label,
                 (time.monotonic() - step_t0) * 1000)
    return {"name": "sign-in-test", "status": "pass", "ms": int((time.monotonic() - t0) * 1000), "steps": []}


def report_pending_test_sign_in(env, log):
    """Report a pre-code pending sign-in honestly: this client-side state is removed, but no server cancel has happened."""
    path = env.get(PENDING_FILE_VAR)
    if not path:
        return "pending, not cancelled: no local pending sign-in state remained"
    try:
        Path(path).unlink(missing_ok=True)
    except OSError as error:
        return f"pending, not cancelled: local state could not be removed: {log.redact(error)}"
    return "pending, not cancelled: local pending sign-in state removed"


def sign_out_test_account(agent, log, form_factor="desktop", target="macos"):
    """Best-effort test-account cleanup through Settings > Account. An already signed-out gate is success: the
    suite's own sign-out recipe may have done the cleanup first. Failure stays visible and fails the run."""
    narrow = form_factor == "phone" or target == "linux"
    if narrow:
        first = ("account menu", ("click", "nb-avatar"))
        rest = [
            ("settings menu", ("wait-until", "--id", "nb-menu-settings", "--timeout-ms", "5000")),
            ("open settings", ("click", "nb-menu-settings")),
        ]
    else:
        first = ("account row", ("click", "account-row"))
        rest = [
            ("account menu", ("wait-until", "--id", "menu-account", "--timeout-ms", "5000")),
            ("account settings", ("click", "menu-account")),
        ]
    rest += [
        ("account page", ("wait-until", "--id", "settings-nav-account", "--timeout-ms", "5000")),
        ("open account page", ("click", "settings-nav-account")),
        ("sign out row", ("wait-until", "--id", "settings-account-sign-out", "--timeout-ms", "5000")),
        ("sign out", ("click", "settings-account-sign-out")),
        ("confirm sign out", ("wait-until", "--id", "settings-sign-out-yes", "--timeout-ms", "5000")),
        ("confirm yes", ("click", "settings-sign-out-yes")),
        ("signed out", ("wait-until", "--id", "gate-start", "--timeout-ms", "20000")),
        ("locked", ("wait-until", "--id", "locked-screen", "--timeout-ms", "5000")),
    ]
    try:
        try:
            sign_in_step(agent, first[0], *first[1])
        except SuiteError as first_error:
            try:
                sign_in_step(agent, "already signed out", "wait-until", "--id", "gate-start", "--timeout-ms", "1000")
            except SuiteError:
                raise first_error from None
            log.line("sign-in-test", "sign-out", "already signed out", 0)
            return True
        for label, args in rest:
            sign_in_step(agent, label, *args)
        log.line("sign-in-test", "sign-out", "signed out", 0)
        return True
    except SuiteError as error:
        log.line("sign-in-test", "sign-out", f"not completed: {error}; the account may still be signed in", 0)
        return False


def run(args):
    suite = load_suite(args.suite)
    if not hasattr(args, "accounts"):
        args.accounts = "bypass"
    account_params = mock_account_params() if args.accounts == "mock" else {}
    suite_mode_skip = accounts_filter_skip_reason(suite, args.accounts) \
        if suite.get("accounts") is None or valid_account_modes(suite.get("accounts")) else None
    if suite_mode_skip:
        raise SuiteError(f"the suite cannot run in --accounts {args.accounts}: it {suite_mode_skip}")
    problems = check_suite(suite, feature_check=None, extra_params={**account_params, "out": "$out"}, accounts=args.accounts)
    if problems:
        raise SuiteError("the suite cannot run:\n  " + "\n  ".join(problems))
    mode_skips = selected_accounts_skips(suite, args.accounts, only=args.only)
    if mode_skips:
        raise SuiteError(f"every selected entry would be skipped in --accounts {args.accounts}: " +
                         "; ".join(mode_skips))
    if args.accounts == "test" and not cli_supports_type_stdin(args.cli):
        raise SuiteError("--accounts test needs a gpui-agent-cli whose type command supports --stdin")
    if suite.get("runner_mock_relay") and args.accounts != "mock":
        raise SuiteError('suite "runner_mock_relay" needs --accounts mock: the relay proof is part of the controlled loopback run')
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    device_root = getattr(args, "device_root", None)
    out = Path(args.out) if args.out else default_out_dir(args.target, stamp, device_root=device_root)
    out = out.expanduser().resolve()
    out.mkdir(parents=True, exist_ok=True)
    test_marker = None
    test_marker_path = out / TEST_RUNNER_MARKER_NAME if args.accounts == "test" else None
    token = os.environ.get("GPUI_AGENT_TOKEN") or secrets.token_hex(16)
    addr = args.addr or os.environ.get("GPUI_AGENT_ADDR") or DEFAULT_ADDR
    mock_db = mock_device_dir = None
    if args.accounts in ("mock", "test"):
        db_kwargs = {"accounts": args.accounts}
        if device_root:
            db_kwargs["device_root"] = device_root
        mock_db, mock_device_dir = default_database(args.target, stamp, **db_kwargs)
    # What the app (and every gpui-agent call) gets: a dry-run test build, no live SFTP or relay settings, no remote
    # account server. nsh-run-agent sets and unsets the same again after `just` reads .env, and BIR_DOTENV_SKIP keeps
    # the app's own later .env read from undoing those guards. Mock mode is rooms mode: BIR_DEVICE_DIR names this
    # run's device folder and BIR_DATABASE_PATH the contained pre-seam fallback database.
    verification_code = getattr(args, "verification_code", None)
    if verification_code is None:
        verification_code = os.environ.get(VERIFICATION_CODE_ENV)
    launch_input = dict(os.environ)
    if verification_code is not None:
        launch_input[VERIFICATION_CODE_ENV] = verification_code
    env = {}
    secret_values = [token] + [os.environ[name] for name in ("BIR_SFTP_PASSWORD", "BIR_SFTP_USERNAME")
                               if os.environ.get(name)]
    if verification_code:
        secret_values.append(verification_code)
    if args.accounts == "mock":
        fixtures = mock_account_params()
        secret_values.extend(fixtures[f"code_{number}"] for number in range(1, 9))
        secret_values.append(fixtures["legacy_pin"])
        secret_values.append(fixtures["legacy_recovery_key"])
        secret_values.append(fixtures["owner_pin"])
        secret_values.append(fixtures["owner_pin_reset"])
    log = RunLog(out / "run.log", secrets_=secret_values)
    header = {"suite": suite["_path"].stem, "target": args.target, "started": stamp, "out": str(out),
              "cli_version": installed_cli_version(args.cli), "app_commit": git_head()}
    proc = None
    mock_proc = None
    relay_proc = None
    relay_state = {"proc": None}
    relay_root = None
    mock_reverse = None
    android_dev_env_state = {}
    results = []
    made_db = None
    mock_db_folder = None
    account_state = ()
    test_signin_done = False
    test_signin_pending = False
    evidence_secret_leak = None
    window = None
    try:
        if args.accounts == "test":
            test_marker = write_test_runner_marker(out)
        mock_relay = suite.get("mock_relay") is True
        if mock_relay and not args.allow_send:
            raise SuiteError('suite "mock_relay" makes the loopback mock answer a real relay send; pass --allow-send')
        env = launch_env(launch_input, token, addr, accounts=args.accounts, device_dir=mock_device_dir,
                         database_path=mock_db, test_marker=test_marker, test_run_dir=out, mock_relay=mock_relay)
        apply_suite_launch_env(env, suite, out=out)
        if not args.no_launch and (port_answers(addr) or port_answers(data_plane(addr))):
            raise SuiteError(f"something already listens on {addr} or {data_plane(addr)}: stop it, or pass "
                             "--no-launch to drive it")
        if args.accounts in ("mock", "test"):
            prepare_mock_device_dir(mock_device_dir)
            mock_db_folder = mock_device_dir
            if args.target == "android":
                env["E2E_ANDROID_DEVICE_DIR"] = str(mock_device_dir)
        if args.accounts == "mock":
            mock_proc = start_mock_account(args.just, env, out, log, args.launch_timeout,
                                           state_dir=args.mock_state,
                                           practice=MOCK_REVIEW_ACCOUNT if mock_relay else None,
                                           seed_tins=suite.get("mock_seed_tins"),
                                           tin_mail=suite.get("mock_tin_mail"),
                                           copy_state=suite.get("mock_copy"),
                                           seed_shares=suite.get("mock_seed_shares"),
                                           approve_added_tins=suite.get("mock_approve_added_tins") is True,
                                           filings=suite.get("mock_filings"),
                                           returns_online=suite.get("mock_returns_online") is True)
            for seed in suite.get("mock_seed_details") or []:
                error = seed_mock_details_now(seed, log)
                if error:
                    raise SuiteError(f"mock_seed_details: {error}")
            if args.target == "android":
                mock_reverse = android_mock_reverse(env, log)
        if suite.get("runner_mock_relay"):
            relay_port, relay_url = reserve_mock_relay_port()
            relay_proc, _listened, _root = start_mock_relay(args.just, env, out, log, args.launch_timeout,
                                                            port=relay_port, failure=suite.get("runner_mock_relay_failure", "unavailable"))
            relay_state["proc"] = relay_proc
            relay_root = out / "mock-relay"
            env["BIR_RELAY_URL"] = relay_url
            env["E2E_MOCK_RELAY"] = relay_url
            header["mock_relay_url"] = relay_url
        if not args.no_launch:
            if args.accounts in ("mock", "test"):
                db = mock_db
            elif args.db:
                db = Path(args.db)
            else:
                db_kwargs = {"accounts": args.accounts}
                if device_root:
                    db_kwargs["device_root"] = device_root
                db, mock_db_folder = default_database(args.target, stamp, **db_kwargs)
            made_db = None if args.db or args.accounts in ("mock", "test") else db
            if not (args.target == "android" and args.accounts in ("mock", "test")):
                db.parent.mkdir(parents=True, exist_ok=True)
            if args.accounts in ("mock", "test"):
                account_state = pin_account_state(env, db)
                if not remove_files(account_state, log):
                    raise SuiteError("--accounts mock: stale sign-in state could not be removed")
                if suite.get("plant") and args.target != "android":
                    plant = suite.get("plant")
                    if plant == "released-v020-lock":
                        plant_released_v020_lock(mock_db_folder, log)
                    else:
                        review_user = mock_practice_user_id(MOCK_REVIEW_ACCOUNT) if plant == "room-fixture" else None
                        plant_legacy_fixture(args.just, mock_db_folder, log, plant,
                                             solo=plant in ("solo-fixture", "room-fixture"),
                                             locked=plant == "locked-fixture",
                                             locked_recovery=plant == "locked-recovery-fixture",
                                             room_user_id=review_user)
                        if review_user:
                            seed_mock_room_store(mock_db_folder, review_user, MOCK_REVIEW_ACCOUNT)
            if args.target == "android":
                if args.accounts != "mock":
                    assert_android_dev_env_not_mock(env, log)
                if not args.keep_data:
                    if args.accounts == "mock":
                        dev_env = android_mock_dev_env(addr, mock_device_dir, captures=not args.android_no_captures,
                                                       shell_poll=env.get("BIR_SHELL_POLL") == "1")
                    elif args.accounts == "bypass":
                        dev_env = android_bypass_dev_env(addr)
                    else:
                        dev_env = None
                    if dev_env is not None:
                        env["E2E_ANDROID_DEV_ENV"] = dev_env
                    fresh_android(env, log, dev_env=dev_env, dev_env_state=android_dev_env_state)
                if suite.get("plant") and args.accounts in ("mock", "test"):
                    # Android plants after fresh_android: the emulator-side run folder must first be created by the
                    # freshness step (it refuses a stale one); the push then writes the fixture into it.
                    plant = suite.get("plant")
                    review_user = mock_practice_user_id(MOCK_REVIEW_ACCOUNT) if plant == "room-fixture" else None
                    plant_legacy_fixture(args.just, mock_db_folder, log,
                                         solo=plant in ("solo-fixture", "room-fixture"),
                                         locked_recovery=plant == "locked-recovery-fixture",
                                         room_user_id=review_user)
                    if review_user:
                        seed_mock_room_store(mock_db_folder, review_user, MOCK_REVIEW_ACCOUNT)
            proc = launch(args.target, db, env, out, log, args.just)
        window = Agent(args.cli, addr, env, log, args.reply_timeout_ms)
        hello = wait_for(window, proc, args.launch_timeout if proc else 30, log, "window plane")
        if not hello:
            raise SuiteError(f"the window's control plane on {addr} never answered (see {out / 'app.log'})")
        maybe_size_linux_window(args, suite, log, header)
        if args.accounts in ("mock", "test"):
            if args.target == "android":
                wait_for_android_device_marker(env, mock_device_dir, proc, out / "app.log", log, timeout_s=10)
            else:
                wait_for_device_marker(mock_device_dir, proc, out / "app.log", log, timeout_s=10)
            assert_sign_in_gate(window)
        features = list(hello.get("features") or [])
        form_factor = args.form_factor or ("phone" if hello.get("platform") == "mobile" else "desktop")
        header.update(platform=hello.get("platform"), os=hello.get("os"), features=features, form_factor=form_factor)
        if args.target == "ios" and suite.get("status_bar"):
            ios_status_bar_preset(suite["status_bar"], log)
        data = Agent(args.cli, data_plane(addr), env, log, args.reply_timeout_ms)
        launched_desktop = not args.no_launch and args.target in ("macos", "linux", "windows")
        probe_reply = None
        probe_error = None
        if args.accounts in ("mock", "test"):
            header["data_plane"] = False
            header["database"] = None
        else:
            if launched_desktop:
                probe_reply = wait_for(data, None, 60, log, "data plane",
                                       probe=lambda agent: env_guard_probe(agent)[0])
                header["data_plane"] = bool(probe_reply)
            else:
                header["data_plane"] = bool(wait_for(data, None, 60, log, "data plane"))
            header["database"] = app_database(data, log) if header["data_plane"] else None
        if args.no_launch and header["database"] != "test":
            raise SuiteError(f"the app on {addr} does not answer app.info with \"database\": \"test\" "
                             f"({header['database'] or 'no answer'}): drive only a test build on a scratch database")
        context = {"target": args.target, "form_factor": form_factor, "features": features,
                   "env": os.environ if args.no_launch else env, "launched": not args.no_launch, "data": data,
                   "database": header["database"], "params": {**account_params, "out": str(out)}, "accounts": args.accounts,
                   "data_plane": header["data_plane"], "allow_send": args.allow_send,
                   "device_dir": mock_device_dir, "cli_version": header["cli_version"],
                   "recorder": (lambda folder: Recorder(args.target, folder, env, log)) if args.record else None,
                   "just": args.just, "out": out, "launch_timeout": args.launch_timeout,
                   "mock_relay_root": relay_root, "mock_relay_state": relay_state,
                   "suite_launch_env": suite.get("launch_env") or {}}
        if not args.no_launch and args.target == "ios":
            # The iOS lock path's foreground relaunch: the same nsh-run-agent launch as the first one,
            # so a killed app comes back inside the control plane rather than bare (#1044 box 7).
            context["ios_udid"] = booted_simulator()

            def ios_relaunch():
                """Start the same scratch-device iOS app again through nsh-run-agent (the first launch's
                own path); answer an error string or None."""
                nonlocal proc, window
                if proc is not None:
                    stop(proc, log)
                    proc = None
                try:
                    shutil.copyfile(out / "app.log", out / "app-before-relaunch.log")
                except OSError:
                    pass
                proc = launch(args.target, db, env, out, log, args.just)
                window = Agent(args.cli, addr, env, log, args.reply_timeout_ms)
                hello = wait_for(window, proc, args.launch_timeout, log, "window plane after the agent-path relaunch")
                if not hello:
                    return f"the relaunched window's control plane on {addr} never answered"
                log.line("relaunch", str(mock_device_dir or db), "same scratch device and data", 0)
                return None

            context["ios_relaunch"] = ios_relaunch
        if launched_desktop:
            def relaunch_app():
                """Start the same scratch-device desktop app again after a recipe's runner-owned relaunch op."""
                nonlocal proc, window
                stop(proc, log)
                proc = None
                try:
                    shutil.copyfile(out / "app.log", out / "app-before-relaunch.log")
                except OSError:
                    pass
                deadline = time.monotonic() + 30
                while (port_answers(addr) or port_answers(data_plane(addr))) and time.monotonic() < deadline:
                    time.sleep(0.25)
                if port_answers(addr) or port_answers(data_plane(addr)):
                    raise SuiteError(f"the app did not release {addr} before relaunch")
                proc = launch(args.target, db, env, out, log, args.just)
                window = Agent(args.cli, addr, env, log, args.reply_timeout_ms)
                hello = wait_for(window, proc, args.launch_timeout, log, "window plane after relaunch")
                if not hello:
                    raise SuiteError(f"the relaunched window's control plane on {addr} never answered")
                if args.accounts == "mock" and mock_device_dir:
                    context["relaunch_layout_proof_needed"] = True
                log.line("relaunch", str(mock_device_dir or db), "same scratch device and data", 0)
                return window

            context["relaunch"] = relaunch_app
        if args.accounts in ("mock", "test"):
            header["rooms_mode"] = True
            header["device_dir"] = str(mock_device_dir)
        planned = []
        prevalidated = set()
        for index, entry in enumerate(suite["recipes"]):
            if args.only and entry["name"] not in args.only:
                continue
            if plan_entry(entry, suite, context)[2] is None:
                planned.append((index, entry))
                prevalidated.add(index)
        problems = check_suite(suite, feature_check=context, indexed_entries=planned,
                               extra_params={**account_params, "out": "$out"}, accounts=args.accounts)
        if problems:
            raise SuiteError("the suite cannot run on this host:\n  " + "\n  ".join(problems))
        if args.accounts == "mock" and not any(entry.get("sign_in") for entry in suite["recipes"]):
            try:
                sign_in = sign_in_mock_account(window, log)
            except SuiteError as error:
                redacted = log.redact(str(error))
                results.append({"name": "sign-in-mock", "status": "fail", "ms": 0, "steps": [],
                                "error": redacted})
                raise SuiteError(redacted) from None
            results.append(sign_in)
        if args.accounts == "test":
            def arm_test_signout():
                nonlocal test_signin_done
                test_signin_done = True

            def mark_test_signin_pending(value):
                nonlocal test_signin_pending
                test_signin_pending = value

            try:
                sign_in = sign_in_test_account(window, verification_code or "", log,
                                               before_code=arm_test_signout, pending=mark_test_signin_pending)
            except SuiteError as error:
                redacted = log.redact(str(error))
                results.append({"name": "sign-in-test", "status": "fail", "ms": 0, "steps": [],
                                "error": redacted})
                raise SuiteError(redacted) from None
            results.append(sign_in)
        # Only a desktop process starts in a filesystem that can hold the repository .env; Android and iOS cannot.
        # The probe is mandatory there: a launch whose guard cannot be checked at all never runs a window recipe.
        # Mock mode's data plane is still locked here; test mode is probed immediately after its sign-in opens it.
        if launched_desktop and args.accounts != "mock":
            if args.accounts == "test":
                probe_reply, probe_error = env_guard_probe(data)
            if not probe_reply:
                detail = f": {probe_error}" if probe_error else ""
                raise SuiteError(f"the app's data plane never admitted the app.env_guard probe{detail}")
            removed = LIVE_SEND_VARS + (VERIFICATION_CODE_ENV,) + tuple(dotenv_skip_keys(env.get(LAUNCH_REMOVE)))
            problems = env_guard_problems(probe_reply, removed)
            if problems:
                raise SuiteError("the launched app's dotenv guard does not hold: " + "; ".join(problems))
        stopped = None
        for index, entry in enumerate(suite["recipes"], 1):
            if args.only and entry["name"] not in args.only:
                continue
            if stopped:
                results.append({"name": entry["name"], "status": "not run", "ms": 0,
                                "note": f"{stopped} failed and the suite needs it"})
                continue
            if args.accounts in ("mock", "test") and not context.get("rooms_database_proven") and (
                    entry.get("plane") == "data" or (not entry.get("sign_in") and not entry.get("observe"))):
                if not mock_layout_is_proven(data, context, log, need_database=True):
                    raise SuiteError("the rooms-mode database proof failed: "
                                     f"{context.get('layout_error') or 'no answer'}; stopping before a recipe that writes")
                context["rooms_database_proven"] = True
                header["database_path"] = context.get("database_path")
                # A mock send is refused before this proof, so it is not in the first live validation. Now that the
                # proof is in the context, validate every newly runnable entry before any of them runs.
                unvalidated = []
                for later_index, later_entry in enumerate(suite["recipes"]):
                    if args.only and later_entry["name"] not in args.only:
                        continue
                    if later_index in prevalidated:
                        continue
                    if plan_entry(later_entry, suite, context)[2] is None:
                        unvalidated.append((later_index, later_entry))
                problems = check_suite(suite, feature_check=context, indexed_entries=unvalidated,
                                       extra_params={**account_params, "out": "$out"}, accounts=args.accounts)
                if problems:
                    raise SuiteError("the suite cannot run on this host after the rooms-mode database proof:\n  " +
                                     "\n  ".join(problems))
                prevalidated.update(index for index, _entry in unvalidated)
            agent = data if entry.get("plane") == "data" else window
            result = run_entry(index, entry, suite, context, agent, log, out)
            results.append(result)
            if entry.get("required") and result["status"] not in SUCCESS_STATUSES:
                stopped = entry["name"]
        if mock_relay and suite.get("mock_counts"):
            count_problems = mock_count_problems(out / "mock-account.log", suite["mock_counts"])
            if count_problems:
                raise SuiteError("the loopback mock counts do not prove the suite's relay path: " +
                                 "; ".join(count_problems))
    except SuiteError as error:
        raise SuiteError(log.redact(str(error))) from None
    finally:
        try:
            if test_signin_done and window is not None:
                header["test_sign_out"] = sign_out_test_account(window, log, form_factor=form_factor, target=args.target)
                if not header["test_sign_out"]:
                    results.append({"name": "test-account-sign-out", "status": "fail", "ms": 0,
                                    "note": "the account may still be signed in"})
            stop(proc, log)
            if proc is not None:
                close_device(args.target, addr, env, log)
            restore_android_dev_env(android_dev_env_state, log)
            if mock_reverse:
                remove_android_mock_reverse(mock_reverse, log)
            stop_mock_account(mock_proc, log)
            stop(relay_state.get("proc") or relay_proc, log, "mock-relay")
        finally:
            try:
                if relay_root is not None:
                    header["mock_relay_submissions"] = mock_relay_submission_count(relay_root)
                redact_file(out / "app.log", log)
                redact_file(out / "mock-account.log", log)
                redact_file(out / "mock-relay.log", log)
            finally:
                try:
                    if args.accounts == "test" and test_signin_pending:
                        header["test_sign_in_pending"] = report_pending_test_sign_in(env, log)
                finally:
                    try:
                        header = redact_evidence_value(header, log)
                        results = redact_evidence_value(results, log)
                        write_report(out, header, results)
                    finally:
                        try:
                            if mock_db_folder:
                                remove_mock_scratch(mock_db_folder, log)
                            elif made_db:
                                remove_scratch(made_db, log)
                            if account_state and not mock_db_folder and remove_files(account_state, log):
                                log.line("clean", account_state[0], "mock sign-in state removed", 0)
                        finally:
                            try:
                                if test_marker_path is not None:
                                    try:
                                        test_marker_path.unlink(missing_ok=True)
                                    except OSError as error:
                                        print(f"e2e: the test-account runner marker could not be deleted: {log.redact(error)}", file=sys.stderr)
                            finally:
                                if args.accounts == "test":
                                    leaking_files = evidence_files_with_secret(out, verification_code or "")
                                    if leaking_files:
                                        removals = []
                                        for leaking in leaking_files:
                                            display = log.redact(str(leaking))
                                            try:
                                                leaking.unlink()
                                                removal = "deleted"
                                            except OSError as error:
                                                removal = f"could not be deleted: {log.redact(error)}"
                                                try:
                                                    leaking.write_bytes(b"")
                                                    removal += "; truncated"
                                                except OSError as truncate_error:
                                                    removal += f"; truncation failed: {log.redact(truncate_error)}"
                                            removals.append(f"{display} ({removal})")
                                        evidence_secret_leak = ", ".join(removals)
                                        if sys.exc_info()[1] is not None:
                                            print(f"e2e: --accounts test evidence file contains the verification code: "
                                                  f"{evidence_secret_leak}", file=sys.stderr)
    if evidence_secret_leak:
        raise SuiteError(f"--accounts test evidence file contains the verification code: {evidence_secret_leak}")
    print(f"e2e {header['suite']} on {args.target}: {summary(results)}{window_summary_note(header)}. Report: {out / 'report.md'}")
    unproven = run_proved_nothing(results, suite, args.only)
    if unproven and all(r["status"] in SUCCESS_STATUSES for r in results):
        print(f"e2e: nothing was proven: every proof entry was skipped in --accounts {args.accounts}", file=sys.stderr)
    return 1 if unproven or not all(r["status"] in SUCCESS_STATUSES for r in results) else 0


def mock_layout_path(path):
    """`path` in the one form mock-layout comparisons use. Windows' extended-length prefixes are spelling, not
    location: `\\\\?\\C:\\x` is `C:\\x`, and `\\\\?\\UNC\\server\\share` is `\\\\server\\share`. Concrete host paths
    are then canonicalised; a pure Windows path is only normalised, for the portability tests."""
    text = str(path)
    if is_android_device_path(text):
        return PurePosixPath(text.replace("\\", "/"))
    windows_spelling = text.startswith("\\\\") or bool(re.match(r"[A-Za-z]:[\\/]", text))
    if isinstance(path, PureWindowsPath) or os.name == "nt" or windows_spelling:
        if text.startswith("\\\\?\\UNC\\"):
            text = "\\\\" + text[len("\\\\?\\UNC\\"):]
        elif text.startswith("\\\\?\\"):
            text = text[len("\\\\?\\"):]
    if isinstance(path, PureWindowsPath) and not isinstance(path, Path):
        return type(path)(text)
    if os.name != "nt" and windows_spelling:
        return PureWindowsPath(text)
    return Path(text).expanduser().resolve(strict=False)


def canonical_within(path, folder):
    """True when `path` canonicalises to `folder` itself or a child of it."""
    try:
        path = mock_layout_path(path)
        folder = mock_layout_path(folder)
    except (OSError, RuntimeError):
        return False
    return path == folder or path.is_relative_to(folder)


def platform_default_data_dir(target, env=None, home=None):
    """The platform's default app data folder for dev.goldcoders.bir, as platform/*.rs computes it."""
    env = os.environ if env is None else env
    home = Path.home() if home is None else Path(home)
    if target in ("macos", "ios"):
        return home / "Library" / "Application Support" / "dev.goldcoders.bir"
    if target == "linux":
        xdg = env.get("XDG_DATA_HOME")
        base = Path(xdg) if xdg and Path(xdg).is_absolute() else home / ".local" / "share"
        return base / "dev.goldcoders.bir"
    if target == "windows":
        base = env.get("LOCALAPPDATA")
        if not base:
            base = str(home / "AppData" / "Local")
        return Path(base) / "dev.goldcoders.bir"
    if target == "android":
        return PurePosixPath("/data/data") / ANDROID_HOST / "files" / "nsh" / "dev.goldcoders.bir"
    return None


def rooms_database_problem(database_path, device):
    """Why `database_path` is not exactly `<device>/rooms/<one room id>/bir_data.db` as path components, or None."""
    try:
        database = mock_layout_path(database_path)
    except (OSError, RuntimeError) as error:
        return (f"the open database {database_path!r} cannot be canonicalised ({error}); anything else is "
                "single-room, not rooms mode")
    try:
        relative = database.relative_to(device)
    except ValueError:
        shape = False
    else:
        parts = relative.parts
        shape = len(parts) == 3 and parts[0] == "rooms" and bool(parts[1]) and parts[2] == "bir_data.db"
    if not shape:
        return (f"the open database {database} is not <device_dir>/rooms/<room id>/bir_data.db; that is "
                "single-room, not rooms mode")
    if not is_android_device_path(database) and not database.is_file():
        return f"the rooms-mode database {database} does not exist"
    return None


def mock_layout_problem(info, folder, default_dir=None, need_database=False):
    """Why an app.info answer is not the rooms-mode scratch layout this run launched, or None."""
    if not isinstance(info, dict):
        return "the info answer is missing device_dir, rooms_mode and database_path"
    missing = []
    device_dir = info.get("device_dir")
    if not isinstance(device_dir, str) or not device_dir:
        missing.append("device_dir")
    if info.get("rooms_mode") is not True:
        missing.append("rooms_mode: true")
    database_path = info.get("database_path")
    if need_database and (not isinstance(database_path, str) or not database_path):
        missing.append("database_path")
    if missing:
        return "the info answer is missing " + ", ".join(missing)
    try:
        folder = mock_layout_path(folder)
        device = mock_layout_path(device_dir)
    except (OSError, RuntimeError) as error:
        return f"the rooms-mode device folder cannot be canonicalised: {error}"
    if default_dir is not None:
        default = mock_layout_path(default_dir)
        if device == default:
            return f"device_dir {device} is the platform's default data folder"
    if not canonical_within(device, folder):
        return f"device_dir {device} is outside the per-run folder {folder}"
    if need_database:
        if not canonical_within(database_path, folder):
            return f"the open database {database_path} is outside the per-run folder {folder}"
        problem = rooms_database_problem(database_path, device)
        if problem:
            return problem
    return None


def is_android_device_path(path):
    """Whether `path` is inside the Android host app's private data, not the runner machine's filesystem."""
    spelling = str(path).replace("\\", "/")
    return PurePosixPath(spelling).is_relative_to(PurePosixPath(f"/data/data/{ANDROID_HOST}"))


def android_prepare_device_dir(adb, serial, folder):
    """Create the emulator-side per-run device folder, refusing a stale one before the app is launched."""
    folder = str(folder)
    exists = run_child([adb, "-s", serial, "shell", "run-as", ANDROID_HOST, "test", "-e", folder],
                       capture_output=True, text=True, timeout=30)
    if exists.returncode == 0:
        raise SuiteError(f"the per-run Android device folder already exists: {folder}")
    made = run_child([adb, "-s", serial, "shell", "run-as", ANDROID_HOST, "mkdir", "-p", folder],
                     capture_output=True, text=True, timeout=30)
    if made.returncode:
        raise SuiteError("--accounts mock on android: the per-run device folder could not be created: "
                         f"{(made.stderr or made.stdout).strip() or 'no error text'}")


DEVICE_MARKER_NAME = ".ebirforms-test-device.json"
NO_DEVICE_SEAM_REFUSAL = ("this app build has no BIR_DEVICE_DIR seam: mock sign-in runs need an app with it "
                          "(see docs/proof/E2E.md)")


def prepare_mock_device_dir(folder):
    """Create mock mode's per-run device folder only when it is fresh. A pre-existing folder can carry a stale
    launch marker, sign-in state or room, so it is refused before anything is launched. Android's folder is
    device-side: fresh_android proves and creates it there before launch."""
    if is_android_device_path(folder):
        return PurePosixPath(str(folder))
    folder = Path(folder)
    if folder.exists():
        marker = folder / DEVICE_MARKER_NAME
        detail = f" with stale marker {DEVICE_MARKER_NAME}" if marker.exists() else ""
        raise SuiteError(f"the per-run mock device folder already exists{detail}: {folder}")
    folder.mkdir(parents=True)
    return folder


def device_marker_problem(data, folder):
    """Why a launch marker is not the exact per-run rooms-mode device this runner launched, or None."""
    folder = mock_layout_path(folder)
    if not isinstance(data, dict):
        return "the device marker is not a JSON object"
    if data.get("seam") != 1:
        return "the device marker does not say seam: 1"
    if data.get("rooms") is not True:
        return "the device marker does not say rooms: true"
    device = data.get("device_dir")
    if not isinstance(device, str) or not device:
        return "the device marker has no device_dir"
    try:
        canonical = mock_layout_path(device)
    except (OSError, RuntimeError):
        return f"the device marker's device_dir {device!r} cannot be canonicalised"
    if canonical != folder:
        return f"the device marker's device_dir {canonical} is not the per-run folder {folder}"
    pid = data.get("pid")
    if isinstance(pid, bool) or not isinstance(pid, int) or pid <= 0:
        return "the device marker's pid is not a positive integer"
    return None


def launcher_output_error(log_path):
    """The app's own last launcher-output line for an early launcher exit, or a pointer to the log."""
    try:
        lines = [line.strip() for line in Path(log_path).read_text(encoding="utf-8", errors="replace").splitlines()
                 if line.strip()]
    except OSError:
        lines = []
    return lines[-1][-300:] if lines else f"see {log_path}"


def note_marker_pid(data, log):
    """POSIX only: a dead marker pid is evidence worth logging, never a proof failure. The launcher is a shell or
    PowerShell wrapper around the app, so the contract deliberately does not require the pids to match."""
    if os.name == "nt" or not isinstance(data, dict):
        return
    pid = data.get("pid")
    if isinstance(pid, bool) or not isinstance(pid, int) or pid <= 0:
        return
    try:
        os.kill(pid, 0)
    except PermissionError:
        pass
    except OSError as error:
        log.line("device-marker", pid, f"marker pid not alive at proof time: {error}", 0)


def android_device_file_text(adb, serial, path):
    """One file in the Android host app's private data, or None when it does not exist."""
    command = f"run-as {ANDROID_HOST} cat {shlex.quote(str(path))}"
    done = run_child([adb, "-s", serial, "shell", command], capture_output=True, text=True, timeout=30)
    return done.stdout if done.returncode == 0 else None


def wait_for_android_device_marker(env, folder, proc, log_path, log, timeout_s=10, poll_s=0.25):
    """The device-marker proof through adb for an Android emulator-side rooms folder."""
    adb = android_adb(env)
    if not adb:
        raise SuiteError("--accounts mock on android: no adb: set ANDROID_HOME")
    serial = env.get("ANDROID_SERIAL") or android_serial(adb)
    if not serial:
        raise SuiteError("--accounts mock on android: no Android emulator is online (adb devices)")
    marker = PurePosixPath(str(folder)) / DEVICE_MARKER_NAME
    deadline = time.monotonic() + timeout_s
    last_error = None
    while True:
        text = android_device_file_text(adb, serial, marker)
        if text is not None:
            try:
                data = json.loads(text)
            except ValueError as error:
                last_error = error
            else:
                problem = device_marker_problem(data, folder)
                if problem:
                    raise SuiteError(problem)
                log.line("device-marker", marker, "rooms-mode Android device marker proved", 0)
                return data
        if proc is not None and proc.poll() is not None:
            raise SuiteError(f"the app ended before writing its device marker (exit {proc.returncode}): "
                             f"{launcher_output_error(log_path)}")
        if time.monotonic() >= deadline:
            if last_error is not None:
                raise SuiteError(f"the Android device marker could not be read as JSON before the deadline: {last_error}")
            raise SuiteError(NO_DEVICE_SEAM_REFUSAL)
        time.sleep(poll_s)


def wait_for_device_marker(folder, proc, log_path, log, timeout_s=10, poll_s=0.25, sleep=time.sleep,
                           now=time.monotonic):
    """The launch-time proof of the BIR_DEVICE_DIR seam: the app atomically writes DEVICE_MARKER_NAME before the
    account gate, so this works while every info plane is still locked. A partial or briefly locked marker is retried
    until the bound; no marker then means a pre-seam app, and launcher output explains an early launcher exit."""
    folder = mock_layout_path(folder)
    marker = folder / DEVICE_MARKER_NAME
    deadline = now() + timeout_s
    last_error = None
    while True:
        if marker.exists():
            try:
                data = json.loads(marker.read_text(encoding="utf-8"))
            except (ValueError, OSError) as error:
                last_error = error
            else:
                problem = device_marker_problem(data, folder)
                if problem:
                    raise SuiteError(problem)
                note_marker_pid(data, log)
                log.line("device-marker", marker, "rooms-mode device marker proved", 0)
                return data
        if proc is not None and proc.poll() is not None:
            raise SuiteError(f"the app ended before writing its device marker (exit {proc.returncode}): "
                             f"{launcher_output_error(log_path)}")
        if now() >= deadline:
            if last_error is not None:
                raise SuiteError(f"the device marker could not be read as JSON before the deadline: {last_error}")
            raise SuiteError(NO_DEVICE_SEAM_REFUSAL)
        sleep(poll_s)


def app_info(data, log):
    """The app's app.info object, found inside gpui-agent's JSON answer, or None when it does not answer."""
    t0 = time.monotonic()
    code, reply, err = data.json("invoke", "app.info", timeout=30)

    def find(value):
        if isinstance(value, dict):
            if any(key in value for key in ("database", "device_dir", "database_path", "rooms_mode")):
                return value
            return next((found for found in map(find, value.values()) if found), None)
        if isinstance(value, list):
            return next((found for found in map(find, value) if found), None)
        return None

    info = find(reply) if code == 0 else None
    log.line("app.info", "info", "answered" if info else f"no answer: {err[-200:]}", (time.monotonic() - t0) * 1000)
    return info


def mock_layout_is_proven(data, context, log, need_database=False, timeout_s=30, poll_s=0.25, sleep=time.sleep,
                          now=time.monotonic):
    """The post-sign-in rooms proof, retried inside a 30 s bound: sign-in opens the room asynchronously on slower
    hosts, and the first writing recipe must wait for app.info to report that room inside the per-run folder."""
    deadline = now() + timeout_s
    while True:
        info = app_info(data, log)
        problem = mock_layout_problem(info, context["device_dir"], platform_default_data_dir(context["target"]),
                                      need_database=need_database)
        context["layout_error"] = problem
        if not problem and isinstance(info, dict):
            context["rooms_mode"] = True
            context["device_dir_answer"] = info.get("device_dir")
            if info.get("database_path"):
                context["database_path"] = info.get("database_path")
            return True
        if now() >= deadline:
            return False
        sleep(poll_s)


def just_has_recipe(name, justfile=None):
    """Whether this checkout's justfile defines recipe `name`."""
    text = Path(justfile or ROOT / "justfile").read_text(encoding="utf-8")
    return bool(re.search(rf"(?m)^{re.escape(name)}(?:\s|:)", text))


def mock_practice_user_id(email):
    """mock_account's deterministic practice user id (crates/bir-core/src/mock_account.rs), loopback test support."""
    digest = hashlib.sha256(email.lower().encode()).hexdigest()
    return "practice-user-" + digest[:16]


def mock_room_id(user_id):
    """The rooms.rs id of the fixed loopback mock origin and user id."""
    origin = MOCK_ACCOUNT_URL
    material = b"buwiz-room-v1\0" + origin.encode() + b"\0" + user_id.encode()
    return hashlib.sha256(material).hexdigest()[:32]


def seed_mock_room_store(folder, user_id, email, run=run_child):
    """The device.db row of the runner's planted mock room, matching rooms.rs's fixed schema (device schema v1).
    An Android emulator-side run folder gets the file built in a host staging folder and written through
    `adb shell run-as`, exactly as the room's database is."""
    if is_android_device_path(folder):
        adb = android_adb(os.environ)
        if not adb:
            raise SuiteError("the android room store needs adb: set ANDROID_HOME")
        serial = os.environ.get("ANDROID_SERIAL") or android_serial(adb)
        if not serial:
            raise SuiteError("the android room store: no Android emulator is online (adb devices)")
        with tempfile.TemporaryDirectory(prefix="e2e-room-store-") as staging:
            seed_mock_room_store(staging, user_id, email)
            encoded = base64.b64encode((Path(staging) / "device.db").read_bytes()).decode()
        target = str(PurePosixPath(str(folder)) / "device.db")
        push = [adb, "-s", serial, "shell",
                f"run-as {ANDROID_HOST} sh -c 'umask 077 && base64 -d > {target}'"]
        try:
            pushed = run(push, input=encoded, capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired:
            raise SuiteError("the android room store push did not finish within 60 s") from None
        if pushed.returncode:
            raise SuiteError("the android room store push failed: " +
                             ((pushed.stderr or pushed.stdout).strip() or "no error text"))
        return
    path = Path(folder) / "device.db"
    if path.exists():
        return
    room = mock_room_id(user_id)
    connection = sqlite3.connect(path)
    try:
        connection.executescript("""
CREATE TABLE device_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE rooms (
    room_id TEXT PRIMARY KEY, origin TEXT NOT NULL, user_id TEXT NOT NULL,
    email TEXT, created_at TEXT NOT NULL, from_legacy INTEGER NOT NULL DEFAULT 0,
    UNIQUE (origin, user_id));
CREATE TABLE owner_lock (
    room_id TEXT PRIMARY KEY REFERENCES rooms(room_id),
    pin_phc TEXT,
    set_at TEXT,
    biometrics_on INTEGER NOT NULL DEFAULT 0,
    apple_domain_state BLOB);
CREATE TABLE pin_attempts (
    room_id TEXT NOT NULL,
    subject TEXT NOT NULL,
    failures INTEGER NOT NULL DEFAULT 0,
    wait_secs INTEGER NOT NULL DEFAULT 0,
    started_unix INTEGER NOT NULL DEFAULT 0,
    started_boot_secs INTEGER NOT NULL DEFAULT 0,
    started_boot_id TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (room_id, subject));
CREATE TABLE migration (key TEXT PRIMARY KEY, value TEXT NOT NULL);
""")
        connection.execute(
            "INSERT INTO rooms (room_id, origin, user_id, email, created_at, from_legacy) VALUES (?, ?, ?, ?, ?, 0)",
            (room, MOCK_ACCOUNT_URL, user_id, email, dt.datetime.now(dt.timezone.utc).isoformat()))
        connection.execute("PRAGMA user_version = 1")
        connection.commit()
    finally:
        connection.close()


def plant_legacy_fixture(just, folder, log, plant="legacy-fixture", solo=False, locked=False, locked_recovery=False, room_user_id=None, run=run_child):
    """Generate the pre-rooms database at exactly <run>/bir_data.db, or an existing room database for room_user_id.
    An Android emulator-side run folder is not writable by the host binary: the fixture is generated in a host
    staging folder and then written device-side through `adb shell run-as`, exactly as dev.env is."""
    if plant not in ("legacy-fixture", "legacy-fixture-locked", "solo-fixture", "room-fixture", "locked-fixture",
                     "locked-recovery-fixture"):
        raise SuiteError(f'unknown suite "plant" {plant!r}')
    recipe = "legacy-fixture-locked" if plant == "legacy-fixture-locked" else "legacy-fixture"
    if not just_has_recipe(recipe):
        raise SuiteError(f'suite "plant" needs the app-side just recipe "{recipe}", which this checkout '
                         "does not have")
    android = is_android_device_path(folder)
    relative = ("rooms/" + mock_room_id(room_user_id) + "/bir_data.db") if room_user_id else "bir_data.db"
    if android:
        # Device paths stay pure-posix strings: Path() would rewrite them with the host's separators.
        path = PurePosixPath(str(folder)) / relative
    else:
        path = Path(folder) / relative
        if room_user_id:
            path.parent.mkdir(parents=True, exist_ok=True)
    staging = None
    written = path
    if android:
        staging = tempfile.mkdtemp(prefix="e2e-legacy-fixture-")
        written = Path(staging) / "bir_data.db"
    shape = "locked-recovery" if locked_recovery else "locked" if locked else "solo" if solo else ""
    command = [str(just), recipe, str(written)] + (([shape] if shape else []) if recipe == "legacy-fixture" else [])
    try:
        done = run(command, cwd=ROOT, capture_output=True, text=True, timeout=120, env=launch_env(os.environ, "", ""))
    except subprocess.TimeoutExpired:
        raise SuiteError("just legacy-fixture did not finish within 120 s") from None
    if done.returncode:
        raise SuiteError("just legacy-fixture failed: " +
                         log.redact((done.stderr or done.stdout).strip() or "no error text"))
    if android:
        adb = android_adb(os.environ)
        if not adb:
            raise SuiteError("suite \"plant\" on android needs adb: set ANDROID_HOME")
        serial = os.environ.get("ANDROID_SERIAL") or android_serial(adb)
        if not serial:
            raise SuiteError("suite \"plant\" on android: no Android emulator is online (adb devices)")
        device_path = str(path)
        parent = str(PurePosixPath(device_path).parent)
        encoded = base64.b64encode(Path(written).read_bytes()).decode()
        push = [adb, "-s", serial, "shell",
                f"run-as {ANDROID_HOST} sh -c 'umask 077 && mkdir -p {parent} && base64 -d > {device_path}'"]
        try:
            pushed = run(push, input=encoded, capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired:
            raise SuiteError("the android fixture push did not finish within 60 s") from None
        if pushed.returncode:
            raise SuiteError("the android fixture push failed: " +
                             log.redact((pushed.stderr or pushed.stdout).strip() or "no error text"))
    log.line("plant", path, f"{plant} generated", 0)
    return path


def plant_released_v020_lock(folder, log):
    """Plant the committed released-v0.2.0 locked fixture at exactly <run>/bir_data.db."""
    source = ROOT / "docs" / "proof" / "524" / "v0.2.0-release-produced.db"
    target = Path(folder) / "bir_data.db"
    if target.exists():
        raise SuiteError("the released-v0.2.0 fixture target already exists")
    shutil.copyfile(source, target)
    log.line("plant", target, "released-v0.2.0 locked fixture copied", 0)
    return target


def prove_test_database(data, context, log, timeout_s=60):
    """The scratch-database proof, taken when the data plane is expected to answer. True only for `database: test`."""
    if context.get("database") == "test":
        return True
    ready = bool(wait_for(data, None, timeout_s, log, "data plane"))
    kind = app_database(data, log) if ready else None
    context["data_plane"] = ready
    context["database"] = kind
    return ready and kind == "test"


def app_database(data, log):
    """What the app's data plane says its database is (`app.info` -> `database`: `test` or `real`), or None."""
    info = app_info(data, log)
    return info.get("database") if isinstance(info, dict) and isinstance(info.get("database"), str) else None


def close_device(target, addr, env, log):
    """The app stopped on the Simulator or the emulator too, and the emulator's forwarded ports removed: the next run
    must not find this one's control plane."""
    t0 = time.monotonic()
    commands = []
    if target == "ios":
        commands.append(["xcrun", "simctl", "terminate", booted_simulator() or "booted", ANDROID_HOST])
    elif target == "android":
        adb = android_adb(env)
        if adb:
            port = int(addr.rpartition(":")[2])
            commands += [[adb, "shell", "am", "force-stop", ANDROID_HOST],
                         [adb, "forward", "--remove", f"tcp:{port}"], [adb, "forward", "--remove", f"tcp:{port + 1}"]]
    for command in commands:
        try:
            run_child(command, capture_output=True, timeout=30)
        except (OSError, subprocess.SubprocessError):
            pass
    if commands:
        log.line("close", target, "the app stopped on the device", (time.monotonic() - t0) * 1000)


def booted_simulator():
    """The UDID of the one booted Simulator, or None (none, several, or no simctl)."""
    try:
        listed = json.loads(run_child(["xcrun", "simctl", "list", "devices", "booted", "-j"],
                                           capture_output=True, text=True, timeout=30).stdout or "{}")
    except (OSError, subprocess.SubprocessError, ValueError):
        return None
    booted = [device.get("udid") for devices in (listed.get("devices") or {}).values() for device in devices
              if device.get("state") == "Booted"]
    return booted[0] if len(booted) == 1 else None


def remove_files(paths, log):
    """Remove every file in `paths`, retrying briefly on Windows where grandchildren can still hold them. False when
    one remains; each failure is logged once its retry budget is spent (or at once elsewhere)."""
    removed = True
    for path in paths:
        path = Path(path)
        deadline = time.monotonic() + 20
        while True:
            try:
                path.unlink()
                break
            except FileNotFoundError:
                break
            except OSError as error:
                if os.name != "nt" or time.monotonic() >= deadline:
                    removed = False
                    log.line("clean", path, f"not removed: {error}", 0)
                    break
                time.sleep(0.5)
    return removed


E2E_AGENTS_DIR_ENV = "E2E_AGENTS_DIR"


def override_device_root(device_root=None, env=None):
    """Explicit scratch/device root from --device-root or E2E_AGENTS_DIR (--device-root wins), or None."""
    raw = device_root if device_root else (os.environ if env is None else env).get(E2E_AGENTS_DIR_ENV)
    if not raw:
        return None
    return Path(raw).expanduser().resolve(strict=False)


def resolve_agents_root(device_root=None, env=None, home=None):
    """Folder holding scratch databases and mock/test device directories."""
    override = override_device_root(device_root=device_root, env=env)
    if override is not None:
        return override
    base = (Path.home() if home is None else Path(home)).expanduser().resolve(strict=False)
    return base / "BuwizNsh" / "agents"


def default_out_dir(target, stamp, device_root=None, env=None, home=None):
    """Default --out report directory; follows --device-root / E2E_AGENTS_DIR when set."""
    override = override_device_root(device_root=device_root, env=env)
    if override is not None:
        return override / "evidence" / "e2e" / f"{target}-{stamp}"
    base = (Path.home() if home is None else Path(home)).expanduser().resolve(strict=False)
    return base / "BuwizNsh" / "evidence" / "e2e" / f"{target}-{stamp}"


def default_database(target, stamp, accounts="bypass", home=None, unique=None, device_root=None, env=None):
    """The default scratch database path and the per-run device folder mock mode owns. In mock mode the returned
    database path is the legacy-fixture/sign-in-pinning location inside that folder and is also passed to the app
    as BIR_DATABASE_PATH: the seam ignores it, while a pre-seam app stays contained there and fails the marker proof.
    A plain run keeps the old shared agents folder and its
    single scratch database file. Both follow --device-root / E2E_AGENTS_DIR when set."""
    agents = resolve_agents_root(device_root=device_root, env=env, home=home)
    if accounts in ("mock", "test"):
        unique = unique or secrets.token_hex(4)
        if target == "android":
            folder = platform_default_data_dir("android") / "test-data" / f"e2e-{target}-{stamp}-{unique}"
        else:
            folder = agents / f"e2e-{target}-{stamp}-{unique}"
        db = folder / "test-data" / "bir_data.db" if target == "android" else folder / "bir_data.db"
        return db, folder
    return agents / f"e2e-{target}-{stamp}.db", None


def remove_mock_scratch(folder, log):
    """Remove mock mode's whole per-run device folder. Unlike plain scratch cleanup this owns the folder itself:
    it holds only this run's rooms, device database, install id, device key and pinned sign-in files."""
    if is_android_device_path(folder):
        folder = PurePosixPath(str(folder))
        adb = android_adb(os.environ)
        serial = adb and (os.environ.get("ANDROID_SERIAL") or android_serial(adb))
        if not adb or not serial:
            log.line("clean", folder, "not removed: no Android emulator is online", 0)
            return False
        done = run_child([adb, "-s", serial, "shell", "run-as", ANDROID_HOST, "rm", "-rf", str(folder)],
                         capture_output=True, text=True, timeout=30)
        if done.returncode:
            log.line("clean", folder, f"not removed: {(done.stderr or done.stdout).strip() or 'no error text'}", 0)
            return False
        log.line("clean", folder, "Android mock device store removed", 0)
        return True
    if not folder.exists():
        return True
    try:
        shutil.rmtree(folder)
        log.line("clean", folder, "mock device store and scratch database removed", 0)
        return True
    except OSError as error:
        log.line("clean", folder, f"not removed: {error}", 0)
        return False


def remove_scratch(db, log):
    """The run's scratch database and its SQLite side files only. Sign-in state is never part of scratch cleanup:
    mock mode removes its own pinned files separately, and no mode removes a file in the app's shared device folder."""
    paths = (db, Path(f"{db}-wal"), Path(f"{db}-shm"), Path(f"{db}-journal"))
    if remove_files(paths, log):
        log.line("clean", db, "scratch database removed", 0)


def android_bypass_dev_env(addr):
    """The private Android dev.env of a bypass run: the same pinned settings the bake in nsh-run-agent
    already carries (BIR_AUTH_BYPASS included, justfile's android_dev_env), so the write is a harmless
    restatement that keeps the bypass run independent of the bake's timing (#751)."""
    return "\n".join((
        "EBIR_TEST_ENV=1",
        "BIR_AUTH_BYPASS=1",
        "BUWIZ_NO_KEYCHAIN=1",
        "BIR_SFTP_DRY_RUN=1",
        "GPUI_AGENT=1",
        f"GPUI_AGENT_ADDR={addr}",
    )) + "\n"


def android_mock_dev_env(addr, device_dir=None, captures=True, shell_poll=False):
    """The private Android dev.env of a mock run: the same pinned settings baked into the development build, with the
    bypass set to 0 (set, but not exactly 1) so an old file cannot re-open the account gate. `shell_poll`: the suite's
    launch_env asks for the frame's polls, which an Android app can only read from here."""
    return "\n".join((
        "EBIR_TEST_ENV=1",
        "BIR_AUTH_BYPASS=0",
        "BUWIZ_NO_KEYCHAIN=1",
        "BIR_SFTP_DRY_RUN=1",
        f"BUWIZ_SERVER_URL={MOCK_ACCOUNT_URL}",
        f"BUWIZ_ACCOUNT_URL={MOCK_ACCOUNT_URL}",
        "GPUI_AGENT=1",
        f"GPUI_AGENT_ADDR={addr}",
    ) + (("BIR_ANDROID_CAPTURES=1",) if captures else ())
    + (("BIR_SHELL_POLL=1",) if shell_poll else ())
    + (("BIR_DEVICE_DIR=" + str(device_dir),) if device_dir is not None else ())) + "\n"


def android_host_installed(adb, serial):
    listed = run_child([adb, "-s", serial, "shell", "pm", "path", ANDROID_HOST], capture_output=True, text=True,
                            timeout=30)
    return listed.returncode == 0 and listed.stdout.strip().startswith("package:")


def write_android_dev_env_raw(adb, serial, text):
    command = (f"run-as {ANDROID_HOST} sh -c 'umask 077 && mkdir -p {ANDROID_DEV_ENV_DIR} && "
               f"cat > {ANDROID_DEV_ENV}'")
    return run_child([adb, "-s", serial, "shell", command], input=text, capture_output=True, text=True,
                          timeout=30)


def capture_android_dev_env(adb, serial):
    """The private dev.env before a mock run replaces it, without copying it anywhere else."""
    state = {"adb": adb, "serial": serial, "installed": android_host_installed(adb, serial), "exists": False,
             "text": None, "written": False}
    if not state["installed"]:
        return state
    command = (f"run-as {ANDROID_HOST} sh -c 'if [ -f {ANDROID_DEV_ENV} ]; then cat {ANDROID_DEV_ENV}; "
               "else exit 44; fi'")
    done = run_child([adb, "-s", serial, "shell", command], capture_output=True, text=True, timeout=30)
    if done.returncode == 44:
        return state
    if done.returncode:
        raise SuiteError("--accounts mock on android: the private dev.env could not be read before pinning it: "
                         f"{done.stderr.strip() or 'no error text'}")
    state.update(exists=True, text=done.stdout)
    return state


def restore_android_dev_env(state, log):
    """Put back the dev.env a mock run replaced (or remove the one it created); cleanup failures are logged, never
    hidden, and do not mask the run's own error."""
    if not state.get("written"):
        return
    state["written"] = False
    adb, serial = state["adb"], state["serial"]
    t0 = time.monotonic()
    try:
        if state.get("exists") and android_dev_env_mock_settings(state.get("text")):
            command = f"run-as {ANDROID_HOST} rm -f {ANDROID_DEV_ENV}"
            done = run_child([adb, "-s", serial, "shell", command], capture_output=True, text=True, timeout=30)
            action = "stale"
        elif state.get("exists"):
            done = write_android_dev_env_raw(adb, serial, state.get("text") or "")
            action = "restored"
        else:
            command = f"run-as {ANDROID_HOST} rm -f {ANDROID_DEV_ENV}"
            done = run_child([adb, "-s", serial, "shell", command], capture_output=True, text=True, timeout=30)
            action = "removed"
    except (OSError, subprocess.SubprocessError) as error:
        log.line("clean", f"{serial}:{ANDROID_DEV_ENV}", f"not restored: {error}", 0)
        return
    if done.returncode:
        log.line("clean", f"{serial}:{ANDROID_DEV_ENV}", "not restored: "
                 f"{(done.stderr or done.stdout).strip() or 'no error text'}", 0)
    elif action == "stale":
        log.line("clean", f"{serial}:{ANDROID_DEV_ENV}", "stale mock dev.env removed, not restored",
                 (time.monotonic() - t0) * 1000)
    else:
        log.line("clean", f"{serial}:{ANDROID_DEV_ENV}", f"mock dev.env {action}", (time.monotonic() - t0) * 1000)


def write_android_dev_env(adb, serial, text, log, state=None):
    """Overwrite the emulator's private dev.env with `text` after capturing what was there. A failed write restores
    the capture at once; the same state lets the run's `finally` restore it after every outcome."""
    t0 = time.monotonic()
    captured = capture_android_dev_env(adb, serial)
    if state is None:
        state = captured
    else:
        state.clear()
        state.update(captured)
    if not state["installed"]:
        # android-handoff.sh writes the pinned file as soon as the host exists; cleanup still owns that write.
        state["written"] = True
        log.line("fresh", f"{serial}:{ANDROID_DEV_ENV}", "host not installed; the launch hand-off pins it", 0)
        return state
    state["written"] = True
    try:
        done = write_android_dev_env_raw(adb, serial, text)
    except BaseException:
        restore_android_dev_env(state, log)
        raise
    if done.returncode:
        restore_android_dev_env(state, log)
        raise SuiteError("--accounts mock on android: the private dev.env could not be pinned: "
                         f"{(done.stderr or done.stdout).strip() or 'no error text'}")
    log.line("fresh", f"{serial}:{ANDROID_DEV_ENV}", "pinned", (time.monotonic() - t0) * 1000)
    return state


def parse_dev_env(text):
    values = {}
    for line in (text or "").splitlines():
        line = line.strip()
        if line and not line.startswith("#") and "=" in line:
            key, value = line.split("=", 1)
            values[key.strip()] = value.strip()
    return values


def android_dev_env_mock_settings(text):
    """The keys that make a private dev.env a stale mock-run file. Values are never repeated in errors."""
    values = parse_dev_env(text)
    settings = []
    if "BIR_AUTH_BYPASS" in values and values["BIR_AUTH_BYPASS"] != "1":
        settings.append("BIR_AUTH_BYPASS")
    for name in ACCOUNT_VARS:
        value = values.get(name, "")
        if is_loopback_url(value) and value.rstrip("/").endswith(":3008"):
            settings.append(name)
    return settings


def read_android_dev_env(adb, serial):
    if not android_host_installed(adb, serial):
        return None
    command = (f"run-as {ANDROID_HOST} sh -c 'if [ -f {ANDROID_DEV_ENV} ]; then cat {ANDROID_DEV_ENV}; "
               "else exit 44; fi'")
    done = run_child([adb, "-s", serial, "shell", command], capture_output=True, text=True, timeout=30)
    if done.returncode == 44:
        return None
    if done.returncode:
        raise SuiteError("android: the host app's private dev.env could not be read: "
                         f"{done.stderr.strip() or 'no error text'}")
    return done.stdout


def powershell_quote(text):
    """One PowerShell argument: bare only for a plain path/flag alphabet, single-quoted otherwise."""
    text = str(text)
    if text and re.fullmatch(r"[A-Za-z0-9_./:\\-]+", text):
        return text
    return "'" + text.replace("'", "''") + "'"


def command_for_user(command):
    """`command` as a command line the user can paste into the shell docs/proof/E2E.md names: PowerShell on Windows,
    a POSIX shell elsewhere. A bare first word stays bare so simple commands paste into cmd too; a quoted first word
    needs PowerShell's call operator `&`."""
    parts = [str(part) for part in command]
    if os.name == "nt":
        rendered = " ".join(powershell_quote(part) for part in parts)
        if parts and powershell_quote(parts[0]) != parts[0]:
            return "& " + rendered
        return rendered
    return shlex.join(parts)


def assert_android_dev_env_not_mock(env, log):
    """A bypass-mode Android run refuses a stale mock dev.env rather than starting at the gate against a dead mock."""
    adb = android_adb(env)
    if not adb:
        raise SuiteError("no adb: set ANDROID_HOME")
    serial = env.get("ANDROID_SERIAL") or android_serial(adb)
    if not serial:
        raise SuiteError("no Android emulator is online (adb devices)")
    text = read_android_dev_env(adb, serial)
    settings = android_dev_env_mock_settings(text)
    if settings:
        remove = command_for_user([adb, "-s", serial, "shell", "run-as", ANDROID_HOST, "rm", "-f", ANDROID_DEV_ENV])
        raise SuiteError("android: the host app's private dev.env carries mock settings ("
                         + ", ".join(settings) + "); remove it: " + remove)


def fresh_android(env, log, dev_env=None, dev_env_state=None):
    """A fresh first run on the emulator: the development build's guarded test database is removed (never real data:
    the test-data folder exists only under EBIR_TEST_ENV). In mock mode its private dev.env is overwritten too."""
    adb = android_adb(env)
    if not adb:
        raise SuiteError("no adb: set ANDROID_HOME")
    serial = env.get("ANDROID_SERIAL") or android_serial(adb)
    if not serial:
        raise SuiteError("no Android emulator is online (adb devices)")
    t0 = time.monotonic()
    paths = [ANDROID_TEST_DB, ANDROID_TEST_DB + "-wal", ANDROID_TEST_DB + "-shm"]
    if dev_env is not None:
        paths += [ANDROID_TEST_ACCOUNT, ANDROID_TEST_PENDING]
    done = run_child([adb, "-s", serial, "shell", "run-as", ANDROID_HOST, "rm", "-f"] + paths,
                          capture_output=True, text=True)
    log.line("fresh", f"{serial}:{ANDROID_TEST_DB}", "removed" if done.returncode == 0 else
             f"not removed ({done.stderr.strip() or 'host not installed yet'})", (time.monotonic() - t0) * 1000)
    if dev_env is not None:
        device_dir = parse_dev_env(dev_env).get("BIR_DEVICE_DIR")
        if device_dir and android_host_installed(adb, serial):
            android_prepare_device_dir(adb, serial, device_dir)
        elif device_dir:
            log.line("fresh", f"{serial}:{device_dir}", "host not installed; the launch hand-off creates it", 0)
        write_android_dev_env(adb, serial, dev_env, log, state=dev_env_state)


def git_head():
    try:
        return run_child(["git", "-C", str(ROOT), "rev-parse", "--short=8", "HEAD"], capture_output=True,
                              text=True, timeout=10).stdout.strip() or None
    except (OSError, subprocess.SubprocessError):
        return None
