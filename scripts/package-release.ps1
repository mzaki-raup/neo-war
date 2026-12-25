# Builds the desktop game client as a release and puts what a release
# publishes into dist/:
#
#   neowar-client-windows-x64.exe   the game
#   SHA256SUMS.txt                  its checksum, in `sha256sum` layout
#
# Run by the release workflows of both forges, which set
# NEOWAR_RELEASE_REPO (where this build will look for updates) and
# NEOWAR_DEFAULT_SERVER before calling it. By hand:
#
#   pwsh scripts/package-release.ps1 -Tag v0.2.0
param(
    # The release's tag. It must be the workspace version in Cargo.toml:
    # the client compares a release's tag with the version it was built
    # with, so a mismatch would offer the same update for ever.
    [Parameter(Mandatory)][string]$Tag,
    # How many build jobs to run; 0 leaves it to cargo.
    [int]$Jobs = 0
)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

$inCargo = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"').Matches[0].Groups[1].Value
if ($Tag -ne "v$inCargo") { throw "Tag $Tag does not match the Cargo.toml version $inCargo." }

$build = @("build", "--release", "--locked", "-p", "neowar-client")
if ($Jobs -gt 0) { $build += @("-j", "$Jobs") }
cargo @build
if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
if (Test-Path dist) { Remove-Item dist -Recurse -Force }
New-Item -ItemType Directory dist | Out-Null
Copy-Item (Join-Path $target "release/neowar-client.exe") dist/neowar-client-windows-x64.exe

$exe = Get-Item dist/neowar-client-windows-x64.exe
$megabytes = [math]::Round($exe.Length / 1MB, 1)
# git.zacx.net sits behind a proxy that refuses an upload of 100 MB or more.
if ($exe.Length -ge 95MB) { throw "The game is $megabytes MB, too large to upload to the forge." }
$hash = (Get-FileHash $exe.FullName -Algorithm SHA256).Hash.ToLower()
"$hash  $($exe.Name)" | Set-Content dist/SHA256SUMS.txt -Encoding ascii
Write-Host "$($exe.Name): $megabytes MB"
Get-Content dist/SHA256SUMS.txt
