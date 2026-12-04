#!/usr/bin/env bash
set -u
REPO=$HOME/repos/ebirforms-batch12-maincheck
ROOT=$HOME/proofs/batch12-mac
export PATH="$ROOT/python-shim:/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin"
mkdir -p "$ROOT/unit"
rununit() {
  local pr="$1" sha="$2"
  cd "$REPO" || exit 1
  git checkout --detach "$sha" >/dev/null 2>&1
  echo "python3 -m unittest discover -s scripts/tests   # python3: $(python3 -V 2>&1)" | tee "$ROOT/unit/$pr-unittest-py312.log"
  python3 -m unittest discover -s scripts/tests >>"$ROOT/unit/$pr-unittest-py312.log" 2>&1
  echo $? > "$ROOT/unit/$pr-unittest-py312.exit"
  echo "python3 -m unittest discover -s scripts/tests   # python3: $(python3 -V 2>&1)" > "$ROOT/unit/$pr-unittest-py312.head.txt"
}
rununit pr1122 eab4fd8f3359acd063fcf4a78cfc0240d652b547
rununit pr1077 c80cebbc60cf286388b7274e2959af2fd0f9bc7d
cd "$REPO" && git checkout --detach 403de4378e4ecc757e6bae6d2018fb27d9cb1925 >/dev/null 2>&1
