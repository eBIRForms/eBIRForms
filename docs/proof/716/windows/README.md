driver: gpui-agent-cli 0.5.0

Interim evidence drop for #716 on Windows at d8e2d2e27b8c0f2043d583614d39135cd2e63801 (work in progress — the full README with commands, counts and findings follows in later commits). before/ holds the four driver captures of main b02e339ac (web-view preview); after/ the four of the branch (native canvas); p716-*.png the toolbar run's driver captures; frame-p716f19/f22.png machine-recording frames; receipts/ the runner's receipts.

Known open findings so far: the driver's key step cannot focus the preview window on Windows (suite stops at key-100); the machine recording shows the preview window light while the main window is dark — driver capture and recording disagree, under investigation.
