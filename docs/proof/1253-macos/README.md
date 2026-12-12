# #1253 macOS proof media

The a5-buwiz-address suite's seven recipes pass on macOS at `7c10b505`:

sign-in-mock, profile-shows-address, tax-year, profile-facts,
return-carries-address, tin-mail-off, after-refresh.

- `profile-address-shown.png` — the tax profile shows `000222333@buwiz.com` read-only while the mock's TIN_MAIL is on
- `return-carries-address.png` — the return's email box carries the Buwiz address from the profile
- `address-gone-after-tin-mail-off.png` — after the mock's TIN_MAIL goes off and the app relaunches, the address is gone
- `email-reresolved.png` — the return drafted while the row carried the address queues with the profile's own email after the clear
- `a5-suite-macos.mp4` — the full recorded run
