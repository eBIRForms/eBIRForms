$ErrorActionPreference = 'Continue'
$env:RUSTUP_TOOLCHAIN = '1.99.0'
$env:CARGO_INCREMENTAL = '0'
$env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'
$env:RUST_MIN_STACK = '268435456'
$env:BUWIZ_NO_KEYCHAIN = '1'
$env:EBIR_TEST_ENV = '1'
$env:BIR_AUTH_BYPASS = '1'
$env:BIR_SFTP_DRY_RUN = '1'
$env:CARGO_TARGET_DIR = 'C:\Users\Administrator\BuwizNsh\target-kit081app'
$env:NSH_TOOLS = 'C:\Users\Administrator\BuwizNsh\tools-kit081'
$env:PATH = 'C:\Users\Administrator\BuwizNsh\tools-kit081\bin;C:\Strawberry\perl\bin;C:\Strawberry\perl\site\bin;C:\Strawberry\c\bin;C:\Program Files\NASM;' + $env:PATH
$root = 'C:\Users\Administrator\kit081run\buwiz-forms'
$out = 'C:\Users\Administrator\BuwizNsh\evidence\kit081\screen-081'
New-Item -ItemType Directory -Force $out | Out-Null
Set-Location (Join-Path $root 'nsh')
[string[]]$files = git ls-files -- '*.test.ts' '*.test.tsx' | Where-Object { $_ -notlike 'verify/*' }
[Array]::Sort($files, [StringComparer]::Ordinal)
$failed = @(); $passed = @(); $ran = 0
$nshExe = Join-Path $env:NSH_TOOLS 'bin\nsh.exe'
foreach ($file in $files) {
  $ran++
  $safe = ($file -replace '[\/]', '_') + '.log'
  $sw = [Diagnostics.Stopwatch]::StartNew()
  & $nshExe test "./$file" *> (Join-Path $out $safe)
  $rc = $LASTEXITCODE
  $sw.Stop()
  "$file`t$rc`t$([math]::Round($sw.Elapsed.TotalSeconds,3))" | Out-File -Append -Encoding utf8 (Join-Path $out 'summary.tsv')
  if ($rc -ne 0) { $failed += $file } else { $passed += $file }
}
"ran=$ran passed=$($passed.Count) failed=$($failed.Count)" | Out-File -Encoding utf8 (Join-Path $out 'totals.txt')
$failed | Out-File -Encoding utf8 (Join-Path $out 'failed-files.txt')
exit ($(if ($failed.Count) { 1 } else { 0 }))
