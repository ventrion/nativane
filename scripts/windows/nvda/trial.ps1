# Runs NVDA, drives programs with real keys and writes down, key by key, what
# NVDA says. Meant for the job `nvda` of check.yml: it types wherever the focus
# is, so do not run it on a computer that somebody works on. See README.md.
param(
    # The files with the steps, one after the other with one NVDA.
    [Parameter(Mandatory)] [string[]] $Steps,
    # Where the transcript, the log of NVDA and the pictures go.
    [string] $Out = 'nvda-out'
)
$ErrorActionPreference = 'Stop'

# The release, and the sum that its release notes give.
$version = '2026.3.3'
$sha256 = '30825468ff67afa161c7be0ba28560faa5a93a16a99f7e374a0f966612aeeb8e'

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$transcript = Join-Path $Out 'transcript.txt'
Set-Content $transcript ''
$log = Join-Path $Out 'nvda.log'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Keys {
    [StructLayout(LayoutKind.Explicit, Size = 40)]
    struct Input {
        [FieldOffset(0)] public uint type;
        [FieldOffset(8)] public ushort vk;
        [FieldOffset(10)] public ushort scan;
        [FieldOffset(12)] public uint flags;
    }
    [DllImport("user32.dll", SetLastError = true)]
    static extern uint SendInput(uint count, Input[] inputs, int size);
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint kind);
    [DllImport("user32.dll")] public static extern short VkKeyScanW(char c);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    public static void Send(ushort vk, ushort scan, bool extended, bool up) {
        if (scan == 0) scan = (ushort)MapVirtualKeyW(vk, 0);
        var input = new Input { type = 1, vk = vk, scan = scan,
            flags = (extended ? 1u : 0u) | (up ? 2u : 0u) };
        if (SendInput(1, new[] { input }, 40) != 1)
            throw new Exception("SendInput failed: " + Marshal.GetLastWin32Error());
    }
}
'@
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes

# name = virtual key, scan code (0: ask Windows), whether the key is extended
$names = @{
    tab = 9, 0, $false; enter = 13, 0, $false; escape = 27, 0, $false; space = 32, 0, $false
    backspace = 8, 0, $false; shift = 16, 0, $false; control = 17, 0, $false; alt = 18, 0, $false
    pageup = 33, 0, $true; pagedown = 34, 0, $true; end = 35, 0, $true; home = 36, 0, $true
    left = 37, 0, $true; up = 38, 0, $true; right = 39, 0, $true; down = 40, 0, $true
    delete = 46, 0, $true; apps = 93, 0, $true
    # NVDA's own key: the Insert among the arrows.
    nvda = 45, 0, $true
    # The number pad with Num Lock off, as NVDA's object navigation has it.
    numpad1 = 35, 0x4F, $false; numpad2 = 40, 0x50, $false; numpad3 = 34, 0x51, $false
    numpad4 = 37, 0x4B, $false; numpad5 = 12, 0x4C, $false; numpad6 = 39, 0x4D, $false
    numpad7 = 36, 0x47, $false; numpad8 = 38, 0x48, $false; numpad9 = 33, 0x49, $false
    numpadminus = 109, 0x4A, $false; numpadenter = 13, 0x1C, $true
}
foreach ($n in 1..12) { $names["f$n"] = (111 + $n), 0, $false }

function Find-Key([string] $name) {
    $key = $names[$name.ToLower()]
    if ($key) { return , $key }
    if ($name.Length -eq 1) { return , @([int][char]$name.ToUpper(), 0, $false) }
    throw "no key '$name'"
}

function Send-Combo([string] $combo) {
    $keys = @($combo.Split('+') | ForEach-Object { , (Find-Key $_) })
    foreach ($k in $keys) { [Keys]::Send($k[0], $k[1], $k[2], $false); Start-Sleep -Milliseconds 15 }
    [array]::Reverse($keys)
    foreach ($k in $keys) { [Keys]::Send($k[0], $k[1], $k[2], $true); Start-Sleep -Milliseconds 15 }
}

function Write-Line([string] $line) {
    Add-Content $transcript $line
    Write-Host $line
}

# What NVDA has logged since the last call.
$script:read = 0L
$script:rest = ''
function Read-Log {
    if (-not (Test-Path $log)) { return @() }
    $file = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
    try {
        $file.Position = $script:read
        $reader = [IO.StreamReader]::new($file, [Text.Encoding]::UTF8)
        $text = $script:rest + $reader.ReadToEnd()
        $script:read = $file.Length
    } finally { $file.Dispose() }
    $lines = $text -split "`r?`n"
    $script:rest = $lines[-1]
    if ($lines.Count -lt 2) { return @() }
    $lines[0..($lines.Count - 2)]
}

# The words of a line "Speaking [...]", without the commands among them.
function Get-Words([string] $line) {
    $line = $line -replace "(LangChangeCommand|PitchCommand|CharacterModeCommand) ?\([^)]*\)", ''
    $found = [regex]::Matches($line, "'((?:[^'\\]|\\.)*)'|""((?:[^""\\]|\\.)*)""")
    ($found | ForEach-Object { $_.Groups[1].Value + $_.Groups[2].Value }) -join ' | '
}

# Writes what NVDA says until it has been quiet for `quiet`, having waited at
# least `patience` for the first word, and at most `limit`.
function Write-Speech([double] $patience = 2.0, [double] $quiet = 0.8, [double] $limit = 8) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $last = $null
    $beeps = 0
    $said = 0
    while ($clock.Elapsed.TotalSeconds -lt $limit) {
        foreach ($line in Read-Log) {
            if ($line.StartsWith('Speaking ')) {
                $words = Get-Words $line
                if ($words) { Write-Line "  > $words"; $said++; $last = $clock.Elapsed.TotalSeconds }
            } elseif ($line.StartsWith('Beep ')) {
                $beeps++; $last = $clock.Elapsed.TotalSeconds
            } elseif ($line -match '^(ERROR|CRITICAL) ') {
                Write-Line "  ! $line"
            }
        }
        $now = $clock.Elapsed.TotalSeconds
        if ($null -ne $last) { if ($now - $last -ge $quiet) { break } }
        elseif ($now -ge $patience) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($beeps) { Write-Line "  > ($beeps beeps)" }
    if (-not $said -and -not $beeps) { Write-Line '  > (nothing)' }
}

function Write-Tree($element, [int] $depth) {
    $walker = [Windows.Automation.TreeWalker]::ControlViewWalker
    $c = $element.Current
    $parts = @(($c.ControlType.ProgrammaticName -replace 'ControlType.', ''), "'$($c.Name)'", $c.ClassName)
    if ($c.HelpText) { $parts += "help='$($c.HelpText)'" }
    if (-not $c.IsEnabled) { $parts += 'disabled' }
    if ($c.HasKeyboardFocus) { $parts += 'focused' }
    Write-Line ('  | ' + ('  ' * $depth) + ($parts -join ' '))
    $child = $walker.GetFirstChild($element)
    $count = 0
    while ($child -and $count -lt 12) {
        Write-Tree $child ($depth + 1)
        $child = $walker.GetNextSibling($child)
        $count++
    }
    if ($child) { Write-Line ('  | ' + ('  ' * ($depth + 1)) + '...') }
}

$script:program = $null
function Close-Program {
    if ($script:program -and -not $script:program.HasExited) {
        Stop-Process -Id $script:program.Id -Force
        $script:program.WaitForExit(5000) | Out-Null
    }
    $script:program = $null
}

function Start-Program([string] $command) {
    Close-Program
    $null = Read-Log
    $exe, $rest = $command -split ' ', 2
    $start = @{ FilePath = $exe; PassThru = $true }
    if ($rest) { $start.ArgumentList = $rest }
    if ($exe -ne 'notepad.exe') {
        $start.NoNewWindow = $true
        $name = [IO.Path]::GetFileNameWithoutExtension(($rest, $exe | Where-Object { $_ })[0])
        $start.RedirectStandardError = Join-Path $Out "$name.stderr.txt"
        $start.RedirectStandardOutput = Join-Path $Out "$name.stdout.txt"
    }
    $script:program = Start-Process @start
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $script:program.Refresh()
        if ($script:program.HasExited) { throw "$command ended at once" }
        if ($script:program.MainWindowHandle -ne 0) { break }
        if ($clock.Elapsed.TotalSeconds -gt 30) { throw "$command has shown no window" }
        Start-Sleep -Milliseconds 100
    }
    $owner = 0u
    $null = [Keys]::GetWindowThreadProcessId([Keys]::GetForegroundWindow(), [ref] $owner)
    if ($owner -ne $script:program.Id) {
        Write-Line '  (brought to the front by the driver)'
        Send-Combo 'alt'
        $null = [Keys]::SetForegroundWindow($script:program.MainWindowHandle)
    }
    Write-Speech -patience 5 -quiet 1.5 -limit 15
}

$launcher = Join-Path $env:RUNNER_TEMP "nvda_$version.exe"
$portable = Join-Path $env:RUNNER_TEMP 'nvda-portable'
$config = Join-Path $env:RUNNER_TEMP 'nvda-config'
Invoke-WebRequest "https://download.nvaccess.org/releases/$version/nvda_$version.exe" -OutFile $launcher
$hash = (Get-FileHash $launcher -Algorithm SHA256).Hash.ToLower()
if ($hash -ne $sha256) { throw "the download has the SHA-256 $hash, not $sha256" }
Start-Process $launcher -ArgumentList '--create-portable-silent', "--portable-path=$portable" -Wait
$nvda = Join-Path $portable 'nvda.exe'
if (-not (Test-Path $nvda)) { throw 'NVDA has made no portable copy' }

# A synthesizer that says nothing, and nothing that asks or phones home.
New-Item -ItemType Directory -Force $config | Out-Null
Set-Content (Join-Path $config 'nvda.ini') @'
schemaVersion = 2
[general]
	language = en
	showWelcomeDialogAtStartup = False
[update]
	askedAllowUsageStats = True
	allowUsageStats = False
	autoCheck = False
	startupNotification = False
[speech]
	synth = silence
'@

$started = Start-Process $nvda -PassThru -ArgumentList '--minimal', '--disable-addons',
    "--config-path=$config", "--log-file=$log", '--log-level=12'
try {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not ((Test-Path $log) -and (Select-String -Path $log -Pattern 'NVDA initialized' -Quiet))) {
        if ($clock.Elapsed.TotalSeconds -gt 90) { throw 'NVDA has not started' }
        Start-Sleep -Milliseconds 200
    }
    Write-Line "NVDA $version on $([Environment]::OSVersion.VersionString)"
    Write-Speech -patience 3 -quiet 2 -limit 15

    foreach ($file in $Steps) {
        foreach ($line in Get-Content $file) {
            $line = $line.Trim()
            if (-not $line -or $line.StartsWith('#')) { continue }
            $step, $rest = $line -split ' ', 2
            if ($step -eq 'say') { Write-Line "`n## $rest"; continue }
            Write-Line $line
            # One step that fails does not lose the rest of the run.
            try {
                switch ($step) {
                    'run' { Start-Program $rest }
                    'close' { Close-Program; Write-Speech }
                    'key' {
                        $combo, $times = $rest -split ' x', 2
                        if (-not $times) { $times = 1 }
                        foreach ($i in 1..[int]$times) {
                            Send-Combo $combo
                            Write-Speech
                        }
                    }
                    'type' {
                        foreach ($c in $rest.ToCharArray()) {
                            $scan = [Keys]::VkKeyScanW($c)
                            if ($scan -band 0x100) { [Keys]::Send(16, 0, $false, $false) }
                            [Keys]::Send($scan -band 0xFF, 0, $false, $false)
                            [Keys]::Send($scan -band 0xFF, 0, $false, $true)
                            if ($scan -band 0x100) { [Keys]::Send(16, 0, $false, $true) }
                            Start-Sleep -Milliseconds 60
                        }
                        Write-Speech
                    }
                    # What NVDA says by itself within so many seconds.
                    'wait' { Write-Speech -patience ([double]$rest) -quiet ([double]$rest) -limit ([double]$rest) }
                    'shot' {
                        $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
                        $picture = [Drawing.Bitmap]::new($area.Width, $area.Height)
                        $pen = [Drawing.Graphics]::FromImage($picture)
                        $pen.CopyFromScreen(0, 0, 0, 0, $picture.Size)
                        $picture.Save((Join-Path $Out "$rest.png"))
                        $pen.Dispose(); $picture.Dispose()
                    }
                    # The tree of UI Automation, to tell who is at fault.
                    'tree' {
                        $window = [Keys]::GetForegroundWindow()
                        Write-Tree ([Windows.Automation.AutomationElement]::FromHandle($window)) 0
                    }
                    default { throw "no step '$step'" }
                }
            } catch { Write-Line "  ! $($_.Exception.Message)" }
        }
        Close-Program
    }
} finally {
    Close-Program
    Start-Process $nvda -ArgumentList '--quit' -Wait
    if (-not $started.WaitForExit(15000)) { Stop-Process -Id $started.Id -Force }
}
