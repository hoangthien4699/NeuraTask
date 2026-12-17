param([switch]$Grid, [switch]$Check, [switch]$BuildOnly)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$tools = Join-Path $PSScriptRoot 'target\tools'
if (Test-Path "$tools\cargo\bin\cargo.exe") {
    $env:CARGO_HOME = "$tools\cargo"
    $env:RUSTUP_HOME = "$tools\rustup"
    $env:Path = "$tools\cargo\bin;$tools\mingw64\bin;$env:Path"
}
$env:CARGO_PROFILE_DEV_DEBUG = '0'
cargo build --locked --features gpu,iced/web-colors
if ($LASTEXITCODE) { throw 'Cargo build failed' }
$bin = Join-Path $PSScriptRoot 'target\debug'
$hostLine = (rustc -vV | Select-String '^host:').Line
if ($hostLine -match 'windows-gnu') {
    $arch = if ($hostLine -match 'x86_64') { 'x64' } elseif ($hostLine -match 'aarch64') { 'arm64' } else { 'x86' }
    $loader = Get-ChildItem "$bin\build\webview2-com-sys*\*\out\$arch\WebView2Loader.dll","$bin\build\webview2-com-sys*\out\$arch\WebView2Loader.dll" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (!$loader) { throw 'WebView2Loader.dll missing' }
    $dest = Join-Path $bin 'WebView2Loader.dll'
    if (!(Test-Path $dest) -or (Get-FileHash $loader.FullName).Hash -ne (Get-FileHash $dest).Hash) {
        Copy-Item -LiteralPath $loader.FullName -Destination $dest
    }
}
if ($BuildOnly) { return }
$exe = Join-Path $bin 'NeuraTask.exe'
if ($Check) { & $exe --check-embedded-terminal; exit $LASTEXITCODE }
if ($Grid) { & $exe --terminal-grid } else { & $exe }
