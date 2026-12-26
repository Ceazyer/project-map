param([string]$Tools = $env:PROJECT_MAP_TOOLS, [switch]$Offline, [switch]$Check)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if ($Tools) {
    $rust = Join-Path $Tools 'rust/bin'
    $gnu = Join-Path $Tools 'rust/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained'
    $llvm = (Get-Item "$Tools/llvm-mingw-*/bin" | Select-Object -First 1).FullName
    $env:Path = "$rust;$llvm;$gnu;$env:Path"
    $env:CARGO_HOME = "$PSScriptRoot/.cache"
    $env:CARGO_ENCODED_RUSTFLAGS = @('-C',"dlltool=$llvm/llvm-dlltool.exe",'-C','link-self-contained=yes','-C',"linker=$gnu/x86_64-w64-mingw32-gcc.exe") -join [char]31
}
if ($Offline) { $env:CARGO_NET_OFFLINE = 'true' }
if ($Check) { cargo check --all-targets; exit $LASTEXITCODE }
cargo fmt
if ($LASTEXITCODE) {throw 'format failed'}
cargo test --locked
if ($LASTEXITCODE) {throw 'test failed'}
cargo build --release --locked
if ($LASTEXITCODE) {throw 'build failed'}
New-Item -ItemType Directory -Path release -Force | Out-Null
foreach ($name in 'ProjectMap.exe','project-map-mcp.exe') {
    $source = Join-Path $PSScriptRoot "target/release/$name"
    $dest = Join-Path $PSScriptRoot "release/$name"
    try { Copy-Item -LiteralPath $source -Destination $dest -Force }
    catch {
        # Running Windows executables can generally be renamed while mapped.
        if (!(Test-Path -LiteralPath $dest -PathType Leaf)) { throw }
        $old = Join-Path $PSScriptRoot "target/$name.$([guid]::NewGuid()).previous"
        [IO.File]::Move($dest, $old)
        try { [IO.File]::Copy($source, $dest) }
        catch {
            if (!(Test-Path -LiteralPath $dest)) { [IO.File]::Move($old, $dest) }
            throw
        }
    }
}
