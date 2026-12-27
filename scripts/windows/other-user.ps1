# Shows that another user of the computer cannot reach an application that is
# inspected, nor take its place, whether it runs as administrator or not. Creates a user for that and removes it again, so
# it needs an administrator and is meant for the job `windows` of check.yml.
# `cargo test` has to have built the example `sign_up`.
$ErrorActionPreference = 'Stop'
$example = Resolve-Path "$PSScriptRoot/../../target/debug/examples/sign_up.exe"
$user = 'nativane-other'
# Everybody may do everything here, so only the lists of our own files count.
$shared = Join-Path $env:PUBLIC 'nativane-other-user'
New-Item -ItemType Directory $shared | Out-Null
icacls $shared /grant '*S-1-1-0:(OI)(CI)(F)' | Out-Null

Set-Content "$shared/connect.ps1" @'
param($path)
try {
    $socket = [Net.Sockets.Socket]::new('Unix', 'Stream', 'Unspecified')
    $socket.Connect([Net.Sockets.UnixDomainSocketEndPoint]::new($path))
    'connected'
} catch { "$($_.Exception.GetBaseException().SocketErrorCode)" }
'@
Set-Content "$shared/take.ps1" @'
param($path)
(New-Item -ItemType Directory $path).FullName
'@

Set-Content "$shared/write.ps1" @'
param($path)
try {
    [IO.File]::Open($path, 'Open', 'Write', 'ReadWrite').Dispose()
    'opened'
} catch { $_.Exception.GetBaseException().GetType().Name }
'@

function As-Other($script, $path) {
    $output = "$shared/$([guid]::NewGuid()).txt"
    $arguments = '-NoProfile', '-File', "$shared/$script.ps1", $path
    Start-Process pwsh -Credential $credential -WorkingDirectory $shared -Wait `
        -ArgumentList $arguments -RedirectStandardOutput $output
    (Get-Content -Raw $output).Trim()
}

# `runas` takes the privileges away, and a program gets the integrity level of its
# file. That is what the user's programs have normally.
Copy-Item $example "$shared/normal.exe"
icacls "$shared/normal.exe" /setintegritylevel M | Out-Null

# Starts the example with this directory in the place of %LOCALAPPDATA%. At the end
# it writes its exit code.
function Start-Example($kind, $place, $output) {
    $program = if ($kind -eq 'normal') { "$shared\normal.exe" } else { $example }
    Set-Content "$output.cmd" @"
@echo off
set LOCALAPPDATA=$place
set NATIVANE_INSPECT=1
"$program" > "$output" 2> "$output.err"
echo %errorlevel% > "$output.code"
"@
    if ($kind -eq 'normal') {
        runas /trustlevel:0x20000 "cmd /c $output.cmd" | Out-Null
    } else {
        Start-Process cmd -ArgumentList '/c', "$output.cmd" -NoNewWindow
    }
}

function Read-Now($file) { "$(Get-Content -Raw $file -ErrorAction SilentlyContinue)".Trim() }

function Wait-Until($what, $condition) {
    $deadline = (Get-Date).AddSeconds(60)
    while (-not (& $condition)) {
        if ((Get-Date) -gt $deadline) { throw "it takes too long: $what" }
    }
}

function Assert-Same($what, $expected, $found) {
    if ($expected -ne $found) { throw "${what}: expected $expected, found $found" }
    "${what}: $found"
}

$password = ConvertTo-SecureString "aA1!$([guid]::NewGuid())" -AsPlainText -Force
New-LocalUser $user -Password $password | Out-Null
try {
    Add-LocalGroupMember -SID S-1-5-32-545 -Member $user
    $credential = [pscredential]::new("$env:COMPUTERNAME\$user", $password)

    foreach ($kind in 'normal', 'elevated') {
        $directory = if ($kind -eq 'normal') { 'nativane' } else { 'nativane-elevated' }
        $own = "$shared\own-$kind"
        New-Item -ItemType Directory $own | Out-Null
        $says = "$shared\says-$kind.txt"
        Start-Example $kind $own $says
        Wait-Until "the $kind example opens a socket" { (Read-Now $says).EndsWith('.sock') }
        $socket = Read-Now $says
        $process = Get-Process -Id ([IO.Path]::GetFileNameWithoutExtension($socket))
        try {
            Assert-Same "$kind, the directory" "$own\$directory" (Split-Path $socket)
            Assert-Same "$kind, the user connects" 'connected' (& "$shared/connect.ps1" $socket)
            Assert-Same "$kind, another user connects" 'AccessDenied' (As-Other 'connect' $socket)
            $lock = "$own\$directory\lock"
            Assert-Same "$kind, the user opens the lock" 'opened' (& "$shared/write.ps1" $lock)
            Assert-Same "$kind, another user opens the lock" 'UnauthorizedAccessException' `
                (As-Other 'write' $lock)
        } finally { Stop-Process $process }

        # Who comes first has the directory, and then no application uses it.
        New-Item -ItemType Directory "$shared/taken-$kind" | Out-Null
        $taken = "$shared\taken-$kind\$directory"
        Assert-Same "$kind, another user makes the directory" $taken (As-Other 'take' $taken)
        $refused = "$shared\refused-$kind.txt"
        Start-Example $kind "$shared\taken-$kind" $refused
        Wait-Until "the $kind example refuses it" { Read-Now "$refused.code" }
        Assert-Same "$kind, the exit code of the example" '1' (Read-Now "$refused.code")
        Assert-Same "$kind, what is in the directory" 0 @(Get-ChildItem $taken).Count
        Get-Content "$refused.err"
    }

    # That he can connect to what is open to him.
    $open = "$shared\open.sock"
    $listener = [Net.Sockets.Socket]::new('Unix', 'Stream', 'Unspecified')
    $listener.Bind([Net.Sockets.UnixDomainSocketEndPoint]::new($open))
    $listener.Listen()
    Assert-Same 'another user connects to an open socket' 'connected' (As-Other 'connect' $open)
    $listener.Dispose()
} finally {
    Remove-LocalUser $user
    Remove-Item -Recurse -Force $shared -ErrorAction SilentlyContinue
}
