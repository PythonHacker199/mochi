# Builds the files for a public download into dist\.
#
# The program gets the C runtime built in, so it runs on a fresh Windows 11.
# Folder names of this PC are removed from it.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$version = [regex]::Match((Get-Content Cargo.toml -Raw), 'version = "([\d.]+)"').Groups[1].Value
$target = 'x86_64-pc-windows-msvc'
$before = $env:RUSTFLAGS
$env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$env:USERPROFILE=home --remap-path-prefix=$PWD=mochi"
try { cargo build --release -p mochi-desktop --target $target } finally { $env:RUSTFLAGS = $before }
if ($LASTEXITCODE) { throw 'The build failed.' }
$folder = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory

New-Item -ItemType Directory -Force dist | Out-Null
$exe = "dist\MOCHI-$version.exe"
$zip = "dist\MOCHI-$version-windows-x64.zip"
$dll = 'dist\mochi-brain.dll'
Copy-Item "$folder\$target\release\mochi-desktop.exe" $exe -Force
# The part in Blood. It lies beside the program.
& "$PSScriptRoot\brain.ps1" -Out "$PWD\dist"
if (-not (Test-Path $dll)) { throw 'mochi-brain.dll is missing.' }

$pack = Join-Path ([IO.Path]::GetTempPath()) "mochi-$PID"
New-Item -ItemType Directory $pack | Out-Null
Copy-Item $exe "$pack\MOCHI.exe"
Copy-Item $dll $pack
Copy-Item scripts\read-me-first.txt "$pack\Read me first.txt"
Compress-Archive "$pack\*" $zip -Force
Remove-Item $pack -Recurse

$lines = foreach ($file in $exe, $dll, $zip) {
    '{0}  {1}' -f (Get-FileHash $file -Algorithm SHA256).Hash.ToLower(), (Split-Path $file -Leaf)
}
$lines | Set-Content "dist\SHA256SUMS.txt" -Encoding ascii
Get-ChildItem dist | Select-Object Name, Length
