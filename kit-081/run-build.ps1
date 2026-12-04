$ErrorActionPreference = 'Continue'
$env:RUSTUP_TOOLCHAIN = '1.99.0'
$env:CARGO_INCREMENTAL = '0'
$env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'
$env:RUST_MIN_STACK = '268435456'
$env:BUWIZ_NO_KEYCHAIN = '1'
$env:EBIR_TEST_ENV = '1'
$env:BIR_AUTH_BYPASS = '1'
$env:BIR_SFTP_DRY_RUN = '1'
Remove-Item Env:BIR_SFTP_LIVE -ErrorAction SilentlyContinue
$env:CARGO_TARGET_DIR = 'C:\Users\Administrator\BuwizNsh\target-kit081app'
$env:NSH_TOOLS = 'C:\Users\Administrator\BuwizNsh\tools-kit081'
$env:PATH = 'C:\Users\Administrator\BuwizNsh\tools\bin;C:\Strawberry\perl\bin;C:\Strawberry\perl\site\bin;C:\Strawberry\c\bin;C:\Program Files\NASM;' + $env:PATH
$root = 'C:\Users\Administrator\kit081run\buwiz-forms'
$out = 'C:\Users\Administrator\BuwizNsh\evidence\kit081'
Set-Location $root
just nsh-check *> (Join-Path $out 'nsh-check.log')
"checkrc=$LASTEXITCODE" | Out-File (Join-Path $out 'nsh-check-rc.txt')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Set-Location (Join-Path $root 'nsh')
nsh build *> (Join-Path $out 'nsh-build.log')
"buildrc=$LASTEXITCODE" | Out-File (Join-Path $out 'nsh-build-rc.txt')
exit $LASTEXITCODE
