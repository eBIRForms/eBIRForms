Evidence comment draft for the pull request.

The visible macOS flow is presently blocked before the email-code page by #871 (`docs/proof/572/sign-in-blocked-871.png`), so this branch does not yet have a passing before/after screenshot pair, GIF or MP4 of the refusal flow. The proof that is in this branch is:

- red-first routing tests, now green (7/7): practice no longer forces client-side dry run or blocks the Buwiz route;
- loopback server integration: one ticket POST, exact `account_practice` refusal, zero submission POSTs;
- headless UI test: the exact refusal sentence is shown in the form's send notice without the generic account-fix sentence;
- gpui-agent suite `review-account-refusal` added and statically validated, ready to rerun after #871 lands.

No production relay or real BIR was contacted.
