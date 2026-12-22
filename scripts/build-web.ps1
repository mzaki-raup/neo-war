# Builds the game client for the browser into web/pkg, which the server
# serves at /. Needs, once:
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock>
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

cargo build -p neowar-client --target wasm32-unknown-unknown --profile web-release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# cargo install puts tools in ~/.cargo/bin, which is not always on PATH.
$bindgen = Get-Command wasm-bindgen -ErrorAction SilentlyContinue
$bindgen = if ($bindgen) { $bindgen.Source } else { Join-Path $HOME '.cargo/bin/wasm-bindgen.exe' }

& $bindgen --target web --no-typescript --out-dir web/pkg `
    target/wasm32-unknown-unknown/web-release/neowar-client.wasm
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# The server sends this smaller copy to browsers that accept gzip.
$wasm = Join-Path (Get-Location) 'web/pkg/neowar-client_bg.wasm'
$in = [IO.File]::OpenRead($wasm)
$out = [IO.File]::Create("$wasm.gz")
$gzip = [IO.Compression.GZipStream]::new($out, [IO.Compression.CompressionLevel]::Optimal)
$in.CopyTo($gzip)
$gzip.Dispose(); $out.Dispose(); $in.Dispose()
