driver: gpui-agent-cli 0.5.0

# PR 674 with nsh-gpui-agent 365adda2

App `aac91f285a6199c07cf188b3adc3a3c868fcebf5`; NSH pin/tool/sibling checkout `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`; plug `365adda2ecfefc9e1c4b8f78be0770274d9798e6`.

- `macos/`: real-window smoke, `just e2e macos smoke --allow-send`. Sign-up passes; queue s18 and delete-row setup are the known pre-existing failures.
- `ios/`: iPhone 17 Pro Simulator smoke, `just e2e ios smoke --allow-send --record`. Sign-up fails twice at s10 (`new-tp-zip_code-opt-1000` not found), so the dependent recipes do not run; the first run is preserved on the machine and this is the retry evidence.
