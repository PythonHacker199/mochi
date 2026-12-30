# Checks, tests and builds the part of MOCHI that is written in Blood (the folder brain\).
#
#   powershell -ExecutionPolicy Bypass -File scripts\brain.ps1            beside a debug build
#   powershell -ExecutionPolicy Bypass -File scripts\brain.ps1 -Out DIR   somewhere else
#
# Needs Blood 0.0.27 (https://github.com/anomalyco/blood), Clang 16 or newer with
# lld-link, and the C++ build tools that Rust needs too.
param([string]$Out, [string]$Llvm = "$env:USERPROFILE\.llvm\LLVM\bin", [string]$Blood = "$env:USERPROFILE\.blood\bin")
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Out) {
    Push-Location $root
    try { $Out = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory + '\debug' }
    finally { Pop-Location }
}
New-Item -ItemType Directory -Force $Out | Out-Null

$kept = $env:PATH, $env:BLOOD_CC, $env:BLOOD_CPU, $env:_LINK_
Push-Location "$root\brain"
try {
    foreach ($folder in $Blood, $Llvm) { if (Test-Path $folder) { $env:PATH = "$folder;$env:PATH" } }
    if (Test-Path "$Llvm\clang.exe") { $env:BLOOD_CC = "$Llvm\clang.exe" }
    # Blood builds for newer processors than MOCHI asks for.
    $env:BLOOD_CPU = 'x86-64'
    foreach ($step in 'check', 'lint', 'test') {
        blood $step
        if ($LASTEXITCODE) { throw "blood $step failed." }
    }
    # The C runtime goes into the file, so it also runs on a fresh Windows 11.
    $env:_LINK_ = '/NODEFAULTLIB:msvcrt.lib /NODEFAULTLIB:vcruntime.lib /NODEFAULTLIB:ucrt.lib ' +
        'libcmt.lib libvcruntime.lib libucrt.lib'
    blood build brain --opt s --emit cdylib -o "$Out\mochi-brain.dll"
    if ($LASTEXITCODE) { throw 'blood build failed.' }
} finally {
    $env:PATH, $env:BLOOD_CC, $env:BLOOD_CPU, $env:_LINK_ = $kept
    Pop-Location
}
Remove-Item "$Out\mochi-brain.lib" -ErrorAction SilentlyContinue
Get-Item "$Out\mochi-brain.dll" | Select-Object Name, Length
