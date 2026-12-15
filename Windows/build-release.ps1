param(
    [string]$TargetDir = "D:\dev\excalibur-t",
    [string]$CefPath = "D:\dev\cef",
    [string]$WinSdk = "D:\dev\winsdk",
    [switch]$SkipChecks
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot   # the Windows folder holds the Cargo workspace

$msvcRoot = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC"
$msvc = (Get-ChildItem $msvcRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
if (-not $msvc) {
    throw "MSVC BuildTools not found under $msvcRoot"
}

$cmake = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin"
$ninja = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja"

$env:CARGO_TARGET_DIR = $TargetDir
$env:CEF_PATH = $CefPath
$env:PATH = "$msvc\bin\Hostx64\x64;$cmake;$ninja;$WinSdk\bin\x64;$CefPath;$env:PATH"
$env:INCLUDE = "$msvc\include;$WinSdk\sdk\include\ucrt;$WinSdk\sdk\include\um;$WinSdk\sdk\include\shared;$WinSdk\sdk\include\winrt"
$env:LIB = "$msvc\lib\x64;$WinSdk\sdk\lib\ucrt\x64;$WinSdk\sdk\lib\um\x64"

if (-not $SkipChecks) {
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    cargo clippy --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Get-Process -Name "excalibur" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

cargo build --release -p excalibur-app
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$cleanupPaths = @(
    (Join-Path $TargetDir "debug"),
    (Join-Path $TargetDir "release\build"),
    (Join-Path $TargetDir "release\incremental"),
    (Join-Path $TargetDir "release\examples"),
    (Join-Path $TargetDir "release\excalibur.pdb"),
    (Join-Path $TargetDir "release\excalibur.d")
)

$freedBytes = 0
foreach ($path in $cleanupPaths) {
    if (Test-Path $path) {
        $item = Get-Item $path -ErrorAction SilentlyContinue
        if ($item.PSIsContainer) {
            $freedBytes += (Get-ChildItem $path -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
        } else {
            $freedBytes += $item.Length
        }
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $path
    }
}

foreach ($tempItem in (Get-ChildItem $env:TEMP -Filter "excalibur_*" -ErrorAction SilentlyContinue)) {
    if ($tempItem.PSIsContainer) {
        $freedBytes += (Get-ChildItem $tempItem.FullName -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
    } else {
        $freedBytes += $tempItem.Length
    }
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tempItem.FullName
}

$remainingBytes = (Get-ChildItem (Join-Path $TargetDir "release") -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
Write-Output ("Cleaned previous/intermediate build artifacts: {0:N2} MB freed" -f ($freedBytes / 1MB))
Write-Output ("Ready: {0} ({1:N2} MB total runtime)" -f (Join-Path $TargetDir "release\excalibur.exe"), ($remainingBytes / 1MB))
