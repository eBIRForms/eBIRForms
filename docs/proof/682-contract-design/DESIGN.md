# Issue #682 control/session contract design

Status: design proposal only. This document is not a product-code change and does not recommend merging the WIP as-is.

Investigated revisions:

- WIP `try/682-amount-leave-wip` at `d04956c49df732d6658d8457a780091fca719cce`
- main at `3fa4794980bcbcb13b494a06ac8396080dee1ca8`
- focused regression: `nsh/screens/form/rowDrawer.test.tsx`, “typing a tax base with no ATC …”, run headless at the WIP with temporary, uncommitted probe logging

## 1. Exact lifecycle: leaver registration vs redraw and close settlement

### Ownership today

1. `FormSession` owns only keyed function maps. `registerLeave(k, leave)` stores a zero-argument closure in `this.leavers`; `null` deletes whatever is currently stored for the key (`nsh/screens/form/session.ts`). The registration carries no control-instance identity, generation, owner, result, or liveness proof.
2. `rows.tsx` wires a field's callbacks into the control: `onEdit` is `s.edit(f.k, text)`, `onFocus`/`onBlur` are session focus notifications, and `leaveRef` is `s.registerLeave(f.k, leave)`.
3. `FieldControl` unregisters blur and leaver in its cleanup. The inner `MaskedField` owns the actual edit session: its `focused` signal, visible `text` signal, focus-start value, native input ref, comma state, and outside-value state are all closure-local.
4. `MaskedField` registers a zero-argument closure capturing that one instance. The closure is meaningful only while that instance still owns the live native edit session. Its cleanup also calls `finishLeave(false)` if its local `focused` is true.
5. `finishLeave` reads instance-local `text`, decides whether to call `report(value)`, and only then clears local focus state and calls `onBlur`. Therefore the session cannot infer the visible blank text unless that exact control instance reports it.
6. NSH keyed reconciliation can retain a native input node while the surrounding reactive owner redraws. The native node id is not proof that the same JS control instance, closure and focus-session state survived. Conversely the session map cannot tell whether the closure it holds is the live owner, a stale owner, or a newer owner that never began a focus session.

### Measured failing sequence in the focused regression

The headless probe did not show a second control instance in this particular path; the same `MaskedField` instance and registration remained. It did show a close-settlement generation problem that produces the same externally visible boundary:

1. Typing `1000` focuses `TaxBase1`; because the new commit-on-leave behavior writes nothing per key, the session has no value and no refusal yet.
2. First Done press: `rows-close-request … blocked=false`, `session-settleClose focus=TaxBase1`, then `leaveFocusedNow` invokes the registered leaver.
3. The leaver belongs to the focused instance and works: it reads `1000`, reports it once, and `session-blur` runs. `closeSettling` in `rows.tsx` is then armed while `settleClose` waits for the host answer, validation, autosave and quiet state.
4. The host refuses the row because ATC is blank. The refusal redraws the row chrome/messages; the row line remains “No rows yet.” because the refused value was never stored. The drawer correctly remains open.
5. The filer focuses the same input again and clears it. The control now holds the blank only in instance-local state. No write is made while focused, by design.
6. Second Done press happens before the first close settlement has finished. `rows.tsx` records only `rows-close-while-settling … wanted=null`; it does not call `settleClose` again, so it never invokes the leaver for the new focus session.
7. The first settlement then wakes and judges the old refusal: `rows-close-callback … blocked=true open=0`. The drawer stays open. The blank text is still trapped in the control; `FormSession.edit()` never receives `""`; `blankRefusalDiscards` is never marked; the tentative-row discard cannot run.

This measurement does not disprove the redraw/orphaned-registration failure described in the WIP. It shows an adjacent and sufficient failure in the same contract: close attempts are not generation-aware, and a later close does not re-force the current focused control's leave. A redraw makes the registration question worse because a keyed native input can survive while the JS owner/registration lifetime does not.

### Why the WIP session-side inference is not a contract

The WIP tries to infer the discard in `FormSession.edit(k, "")` and execute it in `blur(k)`. That depends on four accidents aligning:

- the registered leaver is still the instance that owns the focused text;
- the close request actually invokes that leaver;
- a blank report reaches `edit` before `blur`;
- the first close settlement does not swallow the later close.

None of those is represented in the contract. `leaveRef` is only `(() => void) | null`: it cannot say who registered it, whether leave ran, what text was read, whether the control was focused, or whether the leave is stale. `rows.tsx` separately owns `closeSettling` as two local variables with no generation or cancellation contract.

## 2. Minimal contract-change options

### Option A — instance-owned re-registration on redraw

Change registration from a bare closure to an owned handle, for example:

```ts
type LeaveRegistration = {
  owner: object;
  leave(): void;
};
registerLeave(key, registration: LeaveRegistration | null): void;
```

`null` unregisters only if it names the same owner. A redrawn control registers its new instance; an old owner cannot delete the new registration. The session can at least know which instance it is about to invoke.

Blast radius:

- `contract.ts`, `FieldControl`, `MaskedField`, `FormSession.registerLeave`, `leaveFocusedNow`, and every direct test fixture that registers a leaver.
- Moderate type churn, but conceptually small.
- Requires care around cleanup ordering: parent `FieldControl` cleanup and child `MaskedField` cleanup must not erase a replacement registration.

What breaks / does not solve:

- Re-registration alone does not transfer `focused`, visible text, focus-start value, comma state, or outside-value state from the old control instance to the new one.
- It does not fix the measured close-generation swallow: a second Done can still be collapsed into the first settlement and never invoke the new leave.
- If the redraw replaces the JS owner while retaining the native input, the new registration can be “live” yet still not own the old edit session.

Tests that prove it:

- a control redraw while focused must not leave a stale registration or erase the replacement registration;
- the existing row-drawer regression;
- focused forced leave before Check/Queue/Save after a keyed redraw;
- unit tests for unregister ordering: old-owner null after new-owner registration must not delete the new owner.

### Option B — control-local tentative-row detection, reported as an explicit leave fact

Keep ownership of visible text in the control. At `finishLeave`, the control already knows:

- the exact visible text (`reading`);
- whether it is blank;
- `amountStored()`;
- the live box refusal accessor available through its field props.

Add an explicit semantic report such as `onAmountLeave({ value, text, unstoredRefusedBlank })`, or a narrower `onUnstoredRefusedBlank()`, instead of making the session infer the same fact from an ordinary `edit(k, "")`.

Blast radius:

- `contract.ts`, `MaskedField`/`MoneyInput`, `FieldControl`, `rows.tsx`, `FormSession.edit/blur/deleteRow` glue.
- Smaller code churn than hoisting edit state, and it preserves the “controls do not write while focused” rule.
- It is narrower than a full live-value mirror.

What breaks / does not solve:

- If the wrong instance's leaver is invoked, or the close is swallowed before any leaver runs, there is no leave fact to report.
- If the report is made before `blur`, `deleteRow` can still re-enter focus/close settlement; if after `blur`, the visible control may already have been redrawn. Ordering must be specified.
- It risks weakening the “controls are dumb” rule if framed as the control deciding to delete a row. It should be framed as reporting a user act: “this focused amount leave ended blank on an unstored refused cell”; the session still decides deletion.

Tests that prove it:

- the existing clearing regression and every way-out matrix case;
- a blank leave on a stored row must not delete it;
- a blank leave on a new row with no refusal must not delete it;
- an invalid nonblank leave must keep the refused text and must not delete;
- unmount cleanup and session-forced leave must produce the same single report, not two.

### Option C — versioned leave/close contract: session asks the current focused control and receives a result

Replace the zero-argument fire-and-forget leaver with a versioned control handle and result, conceptually:

```ts
type AmountLeave = {
  owner: object;
  leave(): { ran: boolean; text: string; value: string; unstoredRefusedBlank: boolean } | { ran: false };
};
```

The session invokes the registered handle synchronously and receives the outcome. A `{ran:false}` result is explicit evidence of a stale/non-owner registration, not a silent no-op. Close requests also need generations: the latest close supersedes an earlier pending close and forces the current focused amount to leave again; the older close callback must not later judge the world for the newer request.

Blast radius:

- Largest of the three: registration type, all leave call sites, close settlement in `rows.tsx`, `FormSession.settleClose`, and tests that fake controls.
- It changes the contract from notification/inference to a synchronous query/result, so reentrancy must be documented: control reports user acts; session performs validation/deletion after the control has finished its leave.

What breaks / does not solve:

- It does not magically transfer focus-session state across a redraw. A replacement control can truthfully return `ran:false` or “not focused”; the session must treat that as a lost/stale ownership boundary rather than inventing a value.
- More call-site churn and more test updates than A or B.
- If implemented without close generations, it still misses the measured second-Done failure.

Tests that prove it:

- all tests from A and B;
- a stale leaver cannot silently pass a close gate;
- a second close while the first is settling starts a new generation and re-leaves the currently focused box;
- the first close's late callback cannot close or block based on stale state;
- redraw during focus either preserves one declared owner or reports `ran:false` deterministically.

## 3. Recommendation

Do not merge the WIP's `edit(k, "")`/`blur` inference. It encodes the right product rule in the wrong layer and depends on unrepresented timing and ownership. The smallest coherent direction is Option C, narrowed to amount controls and schedule close settlement: make leaver registrations instance-owned and make forced leave return an explicit result, including the blank/unstored-refusal fact; make each drawer close a new generation so a later Done forces the current focused control to leave instead of being swallowed by the first close. If that is considered too large for the first patch, the useful implementation order is: (1) close generations, because the measured regression fails even without a control replacement; (2) instance-owned registration, because without it redraw behavior is undefined; (3) explicit leave outcome for the tentative-row discard. Options A or B alone are insufficient: A does not transfer edit state or cause a swallowed close to run, and B cannot report anything when no correct leaver is invoked.

I did not prototype on this branch: no single option is both clearly smallest and sufficient. A prototype of only B would be small but would not address the measured close-generation failure or the registration-ownership boundary; a correct prototype is the composite contract above and deserves its own implementation pass.

## 4. Focused proof obligations for the implementation PR

At minimum:

1. `rowDrawer.test.tsx` “typing a tax base with no ATC … clearing reopens it and the page saves” passes first on the implementation and fails on the pre-fix base.
2. Every exit in the existing way-out matrix behaves identically: Done, X, Escape, outside click, opening another row, part navigation and Back/scrim.
3. Forced leaves before Check, Queue, Save, Print, page/part changes, closing, signing out, locking and quitting still commit exactly once.
4. Redraw/unmount ordering tests prove an old owner cannot unregister a new owner and a non-owner leaver cannot silently satisfy close settlement.
5. Stored-row blanking, new-row blanking without refusal, invalid nonblank text, and hidden/zero computed cells do not delete rows.
