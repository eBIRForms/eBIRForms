# #1079 move-lock proof — macOS, tree 3b291a9a (rehearse/1079-on-batch10, tree 0c6365f4)

Host: dev harness macOS host, gpui-agent driven, mock accounts, BIR_AUTH_BYPASS=0.
Fixture: locked big (122 MB, PIN 1357, uv29-generated) unless noted.

## Row 1 — suites (just e2e macos --accounts mock), 3 runs each
- legacy-unlock-one-pin: 3/3 PASS (2 recipes per run, 0 fail)
- legacy-v020-lock: 3/3 PASS (2 recipes per run, 0 fail)

## Row 2 — timing, old PIN -> landing
- small locked fixture: 2.45 s / 2.43 s / 2.38 s
- big 122 MB fixture: 30.7 s (another Mac on an earlier tree: 45 s)
- During the whole 30 s the page shows NO progress: static "This older data is locked."
  with the Old PIN cells — looks hung (see t2big1-mid-*.png series: identical at 0/14/28 s).

## Row 3 — kill rows, 3x midcopy + 3x postcopy (SIGKILL)
midcopy kills: kA +35.0s@32MB, kmid2 +32.3s@32MB, kmid3 +39.1s@32MB
postcopy kills: kpost1 +30.9s@125MB, kpost2 +32.0s@125MB, kpost3 +29.8s@125MB
ALL SIX: relaunch -> owner-lock page -> 1357 -> move finishes -> lands on the fixture
room's sign-in page (auth-tin/auth-tp-pin; correct for a helpdesk fixture).
- original preserved inside the room: bir_data.migrated-<stamp>.db, integrity ok, uv29, profiles 2, drafts 2 — every iteration
- nothing legacy left device-wide — every iteration
- no "the room database is open elsewhere" error — every iteration
- aside byte-shas differ from the planted bytes AND from each other across iterations
  (uv29 generated fixture: in-place open rewrites page layout non-deterministically;
  content identical: integrity ok, same counts. Known artifact — real v24 files are
  byte-preserved, proven in the earlier hash watch.)
- move anatomy: room file ~4 KB for ~25 s (in-place migration of the original),
  then the backup bursts 87->125 MB in the last 2-5 s; aside + pre-rooms zip land together.

## Row 4 — display sleep + wake mid-copy (big fixture)
- copy essentially complete (125 MB) when sleep hit at +34.5 s; wake -> in front: the OWNER LOCK page
  (owner-lock-pin) — NOT the stale legacy page.
- the move did NOT finish while the lock page sat unanswered (watched 135 s).
- after typing 1357: move finished -> room sign-in page. Nothing lost: aside integrity ok,
  profiles 2, device root clean.

## Row 5 — second instance same account/device mid-move
Note: the dev harness (just nsh-run-agent) can NOT double-launch — the session tool
replaces the first session (SIGTERM). First attempt became an accidental extra kill test:
even so the move finished (aside 7e833182 intact, device root clean) — the relaunched/second
process completes the recorded move. True double-launch results: see row5b section appended below.

### row5 final answer
The dev harness can NOT run two parallel instances of one device:
(a) a second `just nsh-run-agent` REPLACES the session — the first host is SIGTERMed
    (log: "replacing the NSH development session on port 8790" / "host exited with signal: 15");
(b) the host binary standalone starts but never wires the UI/agent (no gate reachable in 150 s).
What the replacement attempt DID prove: the first process was SIGTERMed mid-move, and the
next launch on the same device still finished the move — aside 7e8331822b1658b6 integrity ok,
profiles 2, nothing left device-wide, no lock left behind. A true open -n parallel test needs
a release build; not reproducible in the dev harness.
