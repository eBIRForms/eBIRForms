@echo off
rem Windows counterpart of cargo-with-agent.sh: stands in for `cargo` while nsh builds the guarded e2e agent host,
rem so it carries the app's `agent` feature and `test-support` feature (agent control and the recipes' test-only invokes).
rem Only a `cargo build` in the generated workspace (nsh\.nsh\rust) is changed;
rem every other command passes through. Used by `just nsh-run-agent` on Windows; nothing else sets %CARGO%.
rem NSH_AGENT_PATCH_ONLY=1 only mirrors the generated workspace's NSH patch, for CI's cargo-tree proof.
setlocal
set "real=%NSH_REAL_CARGO%"
if not defined real set "real=cargo"
if /I not "%~1"=="build" goto pass
rem Each argument is read without its quotes into a quoted assignment and compared with delayed expansion, so a path
rem with & or a space is only text. nsh names the manifest with either slash, even both (...\nsh\.nsh/rust\Cargo.toml).
set "hit="
setlocal enabledelayedexpansion
:scan
if "%~1"=="" goto scanned
set "a=%~1"
set "a=!a:/=\!"
if not "!a:.nsh\rust\Cargo.toml=!"=="!a!" set "hit=!a!"
shift
goto scan
:scanned
endlocal & set "manifest=%hit%"
if not defined manifest goto pass
rem The plug's crates name hexuria/nsh as Git dependencies. The generated workspace is its own workspace root, so it
rem has to redirect them to the app's checkout itself, or the host links a second NSH and the window's listener never
rem starts (no error). Upstream 0.8 does not carry the app crate's own [patch] tables over; mirror the generated
rem crates-io patch under the plug's Git source, as cargo-with-agent.sh does.
findstr /L /C:"github.com/hexuria/nsh" "%manifest%" >nul 2>&1
if not errorlevel 1 goto build
set "NSH_AGENT_MANIFEST=%manifest%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$m=$env:NSH_AGENT_MANIFEST; $lines=Get-Content -LiteralPath $m; $in=$false; $out=@('', ('[patch.'+[char]34+'https://github.com/hexuria/nsh'+[char]34+']')); $seen=$false; foreach ($line in $lines) { if ($line -match '^\[patch\.crates-io\]') { $in=$true; $seen=$true; continue }; if ($in -and $line -match '^\[') { break }; if ($in -and $line -match '^nsh-') { $out += $line } }; if (-not $seen) { exit 2 }; Add-Content -LiteralPath $m -Value $out"
if errorlevel 1 goto nopatch
goto build
:nopatch
echo cargo-with-agent: "%manifest%" has no [patch.crates-io] NSH table to mirror. 1>&2
exit /b 1
:build
if /I "%NSH_AGENT_PATCH_ONLY%"=="1" exit /b 0
"%real%" %* --features app_nsh_app_ebirforms/agent,app_nsh_app_ebirforms/test-support
exit /b %errorlevel%
:pass
"%real%" %*
exit /b %errorlevel%
