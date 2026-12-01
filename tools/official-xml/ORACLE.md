# Oracle parity: artifact stages, engine modes, and evidence regeneration

How buwiz's submit artifacts are proven byte-identical to what the official
eBIRForms package files, and how to regenerate every piece of evidence.
The full methodology and the raw capture tree of the all-forms sweep:
<https://gist.github.com/hexuria/bf24e73ee1918cfa8c1fb3d1b4658d3b> (unlisted).

## The three artifact stages (never compare across them)

The official application writes different plaintext at different stages:

1. **Ordinary savefile** - what File > Save writes; the editable profile.
2. **Submit plaintext** - what `saveXMLsubmit(true)` builds for upload.
3. **Pre-encryption plaintext** - the exact bytes staged for `Encrypt.exe`.

They differ in escaping, in `txtFinalFlag`, and the submit/pre-encryption
stages append a literal `0` after the rights trailer
(`All Rights Reserved BIR 2012.`). Comparing buwiz's pre-encryption output
with an official ordinary savefile (or the reverse) produces false
differences that are not defects. The oracle comparison always uses the
pre-encryption stage on both sides.

## Engine modes: legacy vs edge, and what `toFixed` does in each

The official HTAs run in mshta. Forms **without** an `X-UA-Compatible` meta
run in legacy compatibility mode, whose JScript `Number.prototype.toFixed`
rounds the *shortest round-trip decimal representation* half up - unlike
modern spec JS, which rounds the exact binary double. Forms with `IE=edge`
(the 1700/1702RT family) were measured in real mshta to round `toFixed`
exactly like legacy mode in every probed case except one: `(1e21).toFixed(2)`
yields `1e+21` under IE=edge (see `docs/proof/814/mshta-rounding.md` on
PR #817); no fixture input reaches that magnitude. 2550Q uses `EmulateIE8`.

`runtime.js` emulates the legacy `toFixed` inside jsdom (see the patch in
`beforeParse`), so goldens regenerated through it match the real mshta
behavior for legacy-mode forms. Verified against the real sweep captures.

Whitespace of the container bytes (CRLF vs LF between `<div>` records) is
non-uniform inside the official package itself - official 0605 writes CRLF,
official 2550Q writes LF - because legacy IE `innerHTML` round-trips differ
per document mode. Byte-exactness is therefore *not* a correctness
criterion; comparisons are newline-normalized positional record comparisons.

## Regenerating goldens through the official scripts

```sh
cd tools/official-xml && npm install     # jsdom pinned in package.json
node runtime.js /path/to/buwiz-validation/package/forms/BIR-FormXXXX.hta \
  ../../crates/bir-core/tests/sample-payloads/<stem>.steps.json > out.xml
```

The steps file drives the official event handlers exactly as the filer
would; validation `alert()` texts go to stderr. `regen_samples.sh
<buwiz-validation dir>` does this for every sample.

## Regenerating the encryption pins honestly

`compress_and_encrypt` is proven byte-identical to the official
`Encrypt.exe` output by running the real binary under unicorn CPU emulation
(no Windows needed, nothing network-touching executes):

```sh
# one-time setup - the tool lives on branch handover/forms-push-2026-10-11:
mkdir -p /tmp/encrypt-tool /tmp/encexe
for f in official_encrypt_sha.py emu2.py emu.py pe.py; do
  git show origin/handover/forms-push-2026-10-11:handover/tools/$f > /tmp/encrypt-tool/$f
done
cp /path/to/buwiz-validation/app/Encrypt.exe /tmp/encexe/Encrypt.exe
pip3 install --user unicorn

# per plaintext:
python3 /tmp/encrypt-tool/official_encrypt_sha.py \
  crates/bir-core/tests/sample-payloads/<stem>.plain.xml \
  crates/bir-core/tests/sample-payloads/<stem>.iaf.xml
# prints: exit 0, official_sha256 <pin>, ours_identical True
```

The printed pin goes into the sample's `official_encrypt_sha256` argument.
`ours_identical` must be `True` - it means our encryptor matches the
official binary byte for byte on that plaintext.

**Security rules**: `Encrypt.exe` is a BIR native binary. It never enters
this repository, never gets committed or printed in full; it is only ever
executed under emulation as a pure offline function. Nothing it produces
is ever uploaded anywhere.

## The real-mshta evidence store

`crates/bir-core/tests/mshta-oracle/` holds the authoritative pre-encryption
artifacts captured on real Windows mshta for 77 of the 79 fixtures
(LF-normalized); the remaining two (1702RT-122025, 1702RT-122025-more) have
no clean capture because the official page reproducibly crashes in real
mshta, and are named in the test's UNPROVEN table. Provenance, per-capture
harness and validation notes are in its `PROVENANCE.md`; nine captures were
driven with steps altered to legacy-mshta-equivalent mechanisms, listed
there.
`crates/bir-core/tests/mshta_oracle_test.rs` is the gate: key sequences must
match exactly; values may diverge only for explicitly allowlisted keys, and
the allowlist only ever shrinks.
