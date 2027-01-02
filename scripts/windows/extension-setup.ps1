# The steps of docs/extensions.md that differ on Windows, as scripts/extension-setup.sh has
# them for Linux: begins an extension next to a checkout, and has a program in C++, Python,
# Go, TypeScript and C# show its control. `cargo xtask gen` copies what is between the markers into
# the page.
#
#   scripts/windows/extension-setup.ps1
#
# It needs the command, from `cargo build -p nativane-cli`, and Git for Windows, whose Bash also
# makes the addon for TypeScript.
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true

$root = (Resolve-Path "$PSScriptRoot\..\..").Path
# With a space, as the name of a user can give a directory one.
$work = "$root\target\extension setup"
$checkout = "$work\nativane"
$gauge = "$work\acme-gauge"

New-Item -ItemType Directory -Force $work | Out-Null
if (-not (Test-Path $checkout)) {
    New-Item -ItemType Junction -Path $checkout -Target $root | Out-Null
}
if (Test-Path $gauge) { Remove-Item -Recurse -Force $gauge }
New-Item -ItemType Directory "$gauge\sockets" | Out-Null
Set-Location $gauge
$env:GOCACHE = "$root\target\go-cache"
$env:GOTOOLCHAIN = "local"
$env:GOPROXY = "off"
$env:npm_config_audit = "false"
$env:npm_config_fund = "false"
$env:npm_config_ignore_scripts = "true"

# Not the bash of Windows itself, which is that of another system.
& "$env:ProgramFiles\Git\bin\bash.exe" ../nativane/scripts/extension-new.sh acme-gauge Gauge github.com/acme/widgets/go
cargo run --manifest-path ..\nativane\Cargo.toml -p nativane-bindgen -- extension.toml .
# Not for the reader: the checkout above has a workspace.
Add-Content Cargo.toml "`n[workspace]"
Copy-Item "$root\Cargo.lock" .
cargo build --release --lib --no-default-features --features "c-abi widget"
cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml

# Starts a program, changes its number as an agent does, and closes it.
function Operate([string]$run) {
    $app = Start-ThreadJob -ArgumentList $PWD.Path, $run -ScriptBlock {
        param($directory, $command)
        Set-Location $directory
        . ([scriptblock]::Create($command)) 2>&1
        if ($LASTEXITCODE -ne 0) { throw "the program ended with status $LASTEXITCODE" }
    }
    $nativane = "$root\target\debug\nativane.exe"
    $PSNativeCommandUseErrorActionPreference = $false
    # The first start may compile.
    $deadline = (Get-Date).AddSeconds(200)
    while ($true) {
        & $nativane tree 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) { break }
        if ($app.State -notin "NotStarted", "Running" -or (Get-Date) -gt $deadline) {
            Receive-Job $app
            throw "the program cannot be reached: $run"
        }
        Start-Sleep -Milliseconds 100
    }
    $changed = & $nativane set-value number 7 | Out-String
    if ($changed -notmatch 'Gauge .*value="7"') { throw "the number was not changed: $changed" }
    & $nativane close main | Out-Null
    if (-not (Wait-Job $app -Timeout 20)) { throw "the program does not end" }
    Receive-Job $app
    if ($app.State -ne "Completed") { throw "the program failed: $run" }
    Write-Output "${run}: the program was built, operated and closed"
}
$env:LOCALAPPDATA = "$gauge\sockets"
$env:NATIVANE_INSPECT = 1

# snippet: windows
# C++
cmake -S ..\nativane\bindings\cpp -B build-nativane `
    "-DNATIVANE_LIBRARY=$PWD\..\nativane\target\debug\nativane_ffi.dll"
cmake --install build-nativane --prefix "$PWD\nativane-installed"
cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-installed"
cmake --build build --config Release
# Run .\build\Release\number.exe

# Python: both libraries are named.
$env:PYTHONPATH = "$PWD\python\src;$PWD\..\nativane\bindings\python\src"
$env:NATIVANE_LIBRARY = "$PWD\..\nativane\target\debug\nativane_ffi.dll"
$env:ACME_GAUGE_LIBRARY = "$PWD\target\release\acme_gauge.dll"
# Run python examples\number.py

# Go, which needs a GCC: both libraries in a directory of their own, where the
# linker and Windows look for them.
mkdir lib
copy ..\nativane\target\debug\nativane_ffi.dll lib
copy target\release\acme_gauge.dll lib
$env:CGO_LDFLAGS = "`"-L$PWD\lib`""
$env:PATH = "$PWD\lib;$env:PATH"
# Run go -C go run ./examples/number

# TypeScript: Git Bash makes the addon, and the package finds the library in `lib`.
& "$env:ProgramFiles\Git\bin\bash.exe" ../nativane/scripts/typescript-addon.sh ../nativane/target/debug
$env:NATIVANE_ADDON = "$PWD\..\nativane\target\debug\nativane.node"
mkdir typescript\lib\win32-x64
copy target\release\acme_gauge.dll typescript\lib\win32-x64
cd typescript
npm install --no-save ..\..\nativane\bindings\typescript
cd ..
# Run node typescript\examples\number.ts

# C#: both libraries beside the program.
dotnet build csharp\examples\number -o build-csharp
copy ..\nativane\target\debug\nativane_ffi.dll build-csharp
copy target\release\acme_gauge.dll build-csharp
# Run .\build-csharp\number.exe
# end: windows

Operate ".\build\Release\number.exe"
Operate "python examples\number.py"
Operate "go -C go run ./examples/number"
# By its package, and not by the variable that Python needs.
$env:ACME_GAUGE_LIBRARY = ""
Operate "node typescript\examples\number.ts"
Operate ".\build-csharp\number.exe"
