param([switch]$TestOnly,[string]$TargetDir='D:\BMWDiagnosticBuild')
$ErrorActionPreference='Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $repoRoot
$vswherePath = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vsInstallPath = & $vswherePath -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsInstallPath) { throw 'Install Microsoft C++ Build Tools and a Windows SDK first.' }
Import-Module (Join-Path $vsInstallPath 'Common7\Tools\Microsoft.VisualStudio.DevShell.dll')
Enter-VsDevShell -VsInstallPath $vsInstallPath -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64'
$env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH
$env:CARGO_TARGET_DIR = $TargetDir
$buildTempDir = Join-Path $TargetDir 'temp'
New-Item -ItemType Directory -Path $buildTempDir -Force | Out-Null
$env:TEMP = $buildTempDir
$env:TMP = $buildTempDir
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '1' }
& (Join-Path $PSScriptRoot 'stage-x5-runtimes.ps1') -TargetDir $TargetDir
node --test 'x5-tests/*.test.mjs'
if ($LASTEXITCODE -ne 0) { throw 'X5 JavaScript tests failed.' }
python -m unittest discover -s scripts -p 'test_inspect_*.py'
if ($LASTEXITCODE -ne 0) { throw 'Static CIC reader tests failed.' }
python -m unittest discover -s scripts -p 'test_maintenance_*.py'
if ($LASTEXITCODE -ne 0) { throw 'Maintenance persistence tests failed.' }
cargo test --manifest-path src-tauri/Cargo.toml --lib --locked
if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed.' }
$checksDir = Join-Path $TargetDir 'checks'
New-Item -ItemType Directory -Path $checksDir -Force | Out-Null
$previousManifestDir = $env:CARGO_MANIFEST_DIR
try {
    $env:CARGO_MANIFEST_DIR = Join-Path $repoRoot 'src-tauri'
    rustc --edition 2021 --test src-tauri/tests/async_commands.rs -o (Join-Path $checksDir 'async-x5.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Could not compile async boundary checks.' }
    & (Join-Path $checksDir 'async-x5.exe')
    if ($LASTEXITCODE -ne 0) { throw 'Async boundary checks failed.' }
} finally { $env:CARGO_MANIFEST_DIR = $previousManifestDir }
if (-not $TestOnly) {
    node node_modules/@tauri-apps/cli/tauri.js build --target x86_64-pc-windows-msvc --bundles nsis
    if ($LASTEXITCODE -ne 0) { throw 'Windows build failed.' }
}
