# #865 sign-in code clear race proof

Before: the rejected code could be submitted again while its boxes cleared (`before-wrong-code-resubmitted.png`, three tries left).

After: the mock macOS recipe types a wrong code and race keys in one burst, deletes the two post-clear digits, signs in with the correct mock code, and reaches Set PIN (`receipt.json`; the recording is on the pull-request evidence branch). The recipe passed in 11.899 s. The screenshots show no mock sign-in code.
