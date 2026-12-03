# nsh-run-agent Windows timing evidence

Before CSVs are the loops from the first timing investigation. justfile, scripts/tests/test_nsh_run_agent_windows.py, and .github/workflows/ci.yml are byte-identical between that checkout (0265dc6103482b201d017ea512f3700918fb927e) and this branch base (97a96fb70c78a9681318d52396c0c7b938c75b6d). After CSVs are this branch. Loaded rows are four concurrent fresh worker loops, 30 full-class runs each. The timeouts seen on GitHub's Windows runners (issue #480) were not reproduced and are not claimed fixed by this change; the new failure message (process tree, partial output, step timeline) is how the next one will be diagnosed.

| evidence | class runs | test invocations | failed tests | runs with failures | slowest test (s) |
|---|---:|---:|---:|---:|---:|
| after-baseline-class-30.csv | 30 | 300 | 0 | 0 | 7.956 |
| after-loaded-class-1-30.csv | 30 | 300 | 0 | 0 | 8.151 |
| after-loaded-class-2-30.csv | 30 | 300 | 0 | 0 | 8.082 |
| after-loaded-class-3-30.csv | 30 | 300 | 0 | 0 | 8.073 |
| after-loaded-class-4-30.csv | 30 | 300 | 0 | 0 | 8.166 |
| before-baseline-class-30.csv | 30 | 300 | 3 | 3 | 11.120 |
| before-loaded-class-1-30.csv | 30 | 300 | 2 | 2 | 14.609 |
| before-loaded-class-2-30.csv | 30 | 300 | 2 | 2 | 14.673 |
| before-loaded-class-3-30.csv | 30 | 300 | 3 | 3 | 14.584 |
| before-loaded-class-4-30.csv | 30 | 300 | 2 | 2 | 14.090 |

The before single-test loops are also included: `test_android_sdk_root_is_used_when_android_home_is_unset` failed once in 100 runs and `test_a_cancelled_launch_stops_the_token_writer` passed 100 of 100. `before-failure-details.txt` shows the Stop-Job/Receive-Job errors. `normal-timeline-after.txt` is a normal traced run; `forced-timeout-example-after.txt` is the new diagnostic failure output.

## Close-out, 2026-12-02

The instrumented runner failure showed rustup's `cargo.exe --version` proxy still running after the recipe's `nsh --version` probe. The test gives the recipe an empty home, so that proxy has no installed toolchain of its own there; the merged test change puts a stand-in `cargo` first on the test PATH, so the recipe never asks that proxy. `test_with_two_devices_the_token_goes_to_the_one_nsh_launches` now asserts both Windows regressions directly: the no-git provenance fallback (#412) and the stand-in cargo line (#480).

`closeout-ci-green-runs.tsv` is the post-fix audit of the latest CI logs checked on 2026-12-02: 40 consecutive Windows jobs in which the class ran had all 12 tests green, with no timeout failure phrase. Rows whose job conclusion is `failure` failed in unrelated tests; the class itself was still 12/12 green. The GitHub-runner quarantine is already absent from main, and this evidence is the ten-green-runs close-out required by #480.
