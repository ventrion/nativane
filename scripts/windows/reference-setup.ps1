# The steps of the references of the skill for coding agents on Windows, as
# scripts/reference-setup.sh has them for Linux: makes an application next to a
# checkout, builds it, starts it, reaches it with the command `nativane` and closes
# it. `cargo xtask gen` copies what is between the markers into the skill.
#
#   scripts/windows/reference-setup.ps1 cpp|python|go|typescript|csharp
#
# It needs the command, from `cargo build -p nativane-cli`.
param([Parameter(Mandatory)][ValidateSet("cpp", "python", "go", "typescript", "csharp")][string]$Language)
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true

$root = (Resolve-Path "$PSScriptRoot\..\..").Path
# With a space, as the name of a user can give a directory one: the steps have to
# bear it.
$work = "$root\target\reference setup"
$checkout = "$work\nativane"

$build = @{
    cpp    = {
        Copy-Item "$root\docs\reference\apps\CMakeLists.txt" .
        Copy-Item "$root\bindings\cpp\examples\tasks.cpp" main.cpp
        # snippet: cpp-build
        # The library of Nativane, installed from the checkout into a directory.
        cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
        cmake -S ..\nativane\bindings\cpp -B build-nativane `
            "-DNATIVANE_LIBRARY=$PWD\..\nativane\target\debug\nativane_ffi.dll"
        cmake --install build-nativane --prefix "$PWD\nativane-installed"
        # The application, which finds it there.
        cmake -B build "-DCMAKE_PREFIX_PATH=$PWD\nativane-installed"
        cmake --build build --config Release
        # end: cpp-build
    }
    python = {
        Copy-Item "$root\bindings\python\examples\tasks.py" notes.py
        # snippet: python-build
        cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
        $env:PYTHONPATH = "$PWD\..\nativane\bindings\python\src"
        $env:NATIVANE_LIBRARY = "$PWD\..\nativane\target\debug\nativane_ffi.dll"
        # end: python-build
    }
    go     = {
        Copy-Item "$root\bindings\go\examples\tasks\main.go" .
        $env:GOCACHE = "$root\target\go-cache"
        $env:GOTOOLCHAIN = "local"
        $env:GOPROXY = "off"
        # snippet: go-build
        cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
        # In a directory of its own: next to it, cargo leaves a static library that the
        # linker would take instead.
        mkdir lib
        copy ..\nativane\target\debug\nativane_ffi.dll lib
        go mod init example.com/notes
        go mod edit -require "github.com/ventrion/nativane/bindings/go@v0.0.0" `
            -replace "github.com/ventrion/nativane/bindings/go=../nativane/bindings/go"
        # Go splits it at spaces, but not what is in quotes of its own.
        $env:CGO_LDFLAGS = "`"-L$PWD\lib`""
        # Windows looks for the library here, or next to the program.
        $env:PATH = "$PWD\lib;$env:PATH"
        # end: go-build
    }
    typescript = {
        Copy-Item "$root\bindings\typescript\examples\tasks.ts" notes.ts
        $env:npm_config_offline = "true"
        $env:npm_config_audit = "false"
        $env:npm_config_fund = "false"
        # The reader is in the shell of Visual Studio already.
        $studio = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" `
            -latest -products * -property installationPath
        & "$studio\Common7\Tools\Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 `
            -SkipAutomaticLocation
        # snippet: typescript-build
        cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
        mkdir node-files
        node ..\nativane\scripts\node-files.mjs node-files
        tar -xzf node-files\headers.tar.gz -C node-files --strip-components=3
        cl -nologo -std:c11 -utf-8 -O2 -LD -I node-files -I ..\nativane\crates\nativane-ffi\include `
            ..\nativane\bindings\typescript\native\*.c -Fe:nativane.node `
            ..\nativane\target\debug\nativane_ffi.dll.lib node-files\node.lib user32.lib
        # Windows looks for the library next to the addon.
        copy ..\nativane\target\debug\nativane_ffi.dll .
        $env:NATIVANE_ADDON = "$PWD\nativane.node"
        npm init --yes
        npm pkg set type=module
        npm install ..\nativane\bindings\typescript
        # end: typescript-build
    }
    csharp = {
        Copy-Item "$root\docs\reference\apps\Notes.csproj" .
        Copy-Item "$root\bindings\csharp\examples\tasks\Program.cs" .
        # snippet: csharp-build
        cargo build -p nativane-ffi --manifest-path ..\nativane\Cargo.toml
        dotnet build
        # end: csharp-build
    }
}
$run = @{
    cpp    = {
        # snippet: cpp-run
        $env:NATIVANE_INSPECT = 1
        .\build\Release\notes.exe
        # end: cpp-run
    }
    python = {
        # snippet: python-run
        $env:NATIVANE_INSPECT = 1
        python notes.py
        # end: python-run
    }
    go     = {
        # snippet: go-run
        $env:NATIVANE_INSPECT = 1
        go run .
        # end: go-run
    }
    typescript = {
        # snippet: typescript-run
        $env:NATIVANE_INSPECT = 1
        node notes.ts
        # end: typescript-run
    }
    csharp = {
        # snippet: csharp-run
        $env:NATIVANE_INSPECT = 1
        dotnet run
        # end: csharp-run
    }
}

New-Item -ItemType Directory -Force $work | Out-Null
if (-not (Test-Path $checkout)) {
    New-Item -ItemType Junction -Path $checkout -Target $root | Out-Null
}
if (Test-Path "$work\$Language") { Remove-Item -Recurse -Force "$work\$Language" }
New-Item -ItemType Directory "$work\$Language\sockets" | Out-Null
Set-Location "$work\$Language"
. $build[$Language]

# In this console, with a directory for the socket that no other application uses.
$app = Start-ThreadJob -ArgumentList $PWD.Path, $run[$Language].ToString() -ScriptBlock {
    param($directory, $steps)
    Set-Location $directory
    $env:LOCALAPPDATA = "$directory\sockets"
    . ([scriptblock]::Create($steps)) 2>&1
    # The status of the application, which may also fail while it closes.
    if ($LASTEXITCODE -ne 0) { throw "the application ended with status $LASTEXITCODE" }
}
$env:LOCALAPPDATA = "$work\$Language\sockets"
$nativane = "$root\target\debug\nativane.exe"
$PSNativeCommandUseErrorActionPreference = $false
# The first start may compile.
$deadline = (Get-Date).AddSeconds(200)
while ($true) {
    $tree = & $nativane tree 2>$null | Out-String
    if ($LASTEXITCODE -eq 0) { break }
    if ($app.State -notin "NotStarted", "Running" -or (Get-Date) -gt $deadline) {
        Receive-Job $app
        throw "the application cannot be reached"
    }
    Start-Sleep -Milliseconds 100
}
if ($tree -notmatch '"Tasks"') { throw "that is another application: $tree" }
& $nativane close main
if (-not (Wait-Job $app -Timeout 20)) { throw "the application does not end" }
Receive-Job $app
if ($app.State -ne "Completed") { throw "the application failed" }
Write-Output "the application for $Language was built, reached and closed"
