# Apple store material for 1.0.0

## Owner-only steps before submission

1. Merge and re-audit the review-account server-refusal behavior: the notes in `review-notes.md` are **not paste-ready at audited main `7b426ced`** because main still makes a practice/review account a client-side dry run before any server request.
2. Re-check every line of this folder against the exact v1.0.0 tag after the version cut.
3. Enter the listing text, reviewer notes, privacy-policy URL and App Privacy answers in App Store Connect.
4. Publish the App Privacy answers in App Store Connect.
5. Submit the apps for review. This job never opens App Store Connect and never presses Submit.

## Files

- `listing.md` — paste-ready promotional text, description and keywords for the iPhone, iPad and Mac listings.
- `review-notes.md` — paste-ready reviewer notes, with no real code, password or taxpayer secret, plus the internal release blocker at the bottom.
- `privacy-answers.md` — App Privacy answer sheet beside the exact privacy-manifest lines.
- `claim-audit.md` — sentence-by-sentence TRUE / FALSE / UNPROVEN audit and corrected wording.

The audit base is `origin/main` `7b426ced962a1e1217bdad2801213e9b813720d5`.
