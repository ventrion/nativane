# The screen of Windows for `nativane-gallery`, and a user in front of it:
#   screen.ps1 <verb> [arguments...]
# Places are in physical pixels. It changes settings of the session (dark mode,
# the scale), so it is for a runner only.

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class Screen {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    delegate bool Visit(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr window, int index);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int what, out Rect rect, int size);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int what, out int value, int size);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern bool SystemParametersInfo(uint action, uint value, string data, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessageTimeout(IntPtr window, uint message, UIntPtr w, string l, uint flags, uint timeout, out UIntPtr result);

    // The windows of a process that are seen, the front one first.
    public static List<KeyValuePair<IntPtr, Rect>> Windows(uint wanted) {
        var found = new List<KeyValuePair<IntPtr, Rect>>();
        EnumWindows((window, data) => {
            uint process; GetWindowThreadProcessId(window, out process);
            int cloaked; DwmGetWindowAttribute(window, 14, out cloaked, 4);
            if (process != wanted || !IsWindowVisible(window) || cloaked != 0) return true;
            // Without the shadow and the invisible border, which DWM knows.
            Rect rect;
            if (DwmGetWindowAttribute(window, 9, out rect, 16) != 0) GetWindowRect(window, out rect);
            // The outermost pixels of a window with a title let what is behind
            // show through.
            if ((GetWindowLong(window, -16) & 0xC00000) == 0xC00000) {
                rect.Left += 2; rect.Top += 1; rect.Right -= 2; rect.Bottom -= 2;
            }
            if (rect.Right - rect.Left > 1 && rect.Bottom - rect.Top > 1)
                found.Add(new KeyValuePair<IntPtr, Rect>(window, rect));
            return true;
        }, IntPtr.Zero);
        return found;
    }

    // The scale of the primary screen, as the Settings app sets it. Windows has
    // no documented function for this: the number is a step from the scale that
    // is recommended.
    [StructLayout(LayoutKind.Sequential)]
    struct Header { public int Type; public int Size; public uint Adapter; public int AdapterHigh; public uint Id; }
    [StructLayout(LayoutKind.Sequential)]
    struct GetScale { public Header Header; public int Lowest; public int Current; public int Highest; }
    [StructLayout(LayoutKind.Sequential)]
    struct SetScale { public Header Header; public int Wanted; }
    [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint paths, out uint modes);
    [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint paths, byte[] path, ref uint modes, byte[] mode, IntPtr topology);
    [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(ref GetScale info);
    [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(ref SetScale info);

    public static string Scale(int percent) {
        uint paths, modes;
        if (GetDisplayConfigBufferSizes(2, out paths, out modes) != 0) return "no screen";
        var path = new byte[72 * paths];
        var mode = new byte[64 * modes];
        if (QueryDisplayConfig(2, ref paths, path, ref modes, mode, IntPtr.Zero) != 0) return "no paths";
        var get = new GetScale();
        get.Header.Type = -3; get.Header.Size = Marshal.SizeOf(get);
        get.Header.Adapter = BitConverter.ToUInt32(path, 0); get.Header.AdapterHigh = BitConverter.ToInt32(path, 4); get.Header.Id = BitConverter.ToUInt32(path, 8);
        int error = DisplayConfigGetDeviceInfo(ref get);
        if (error != 0) return "no scale: error " + error;
        int[] steps = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };
        int recommended = -get.Lowest;
        int wanted = Math.Min(Array.IndexOf(steps, percent) - recommended, get.Highest);
        var set = new SetScale();
        set.Header = get.Header; set.Header.Type = -4; set.Header.Size = Marshal.SizeOf(set);
        set.Wanted = wanted;
        int status = DisplayConfigSetDeviceInfo(ref set);
        return "scale " + steps[recommended + get.Current] + " to " + steps[recommended + wanted] + ", status " + status;
    }
}
'@
# Else Windows scales the places for this program.
[void][Screen]::SetProcessDpiAwarenessContext([IntPtr]::new(-4))

function Press([byte[]]$keys) {
    foreach ($key in $keys) {
        [Screen]::keybd_event($key, 0, 0, [UIntPtr]::Zero)
        [Screen]::keybd_event($key, 0, 2, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 100
    }
}

$verb = $args[0]
switch ($verb) {
    'setup' {
        if (-not $env:CI) { throw 'this changes the session and the folder of documents: run it on a runner' }
        # The runner starts with a warning about its paging file on the screen.
        Get-Process | Where-Object { $_.MainWindowTitle -like 'System Properties*' } | Stop-Process -Force
        # Nothing of others behind the edges and corners of a window.
        (New-Object -ComObject Shell.Application).MinimizeAll()
        [void][Screen]::SystemParametersInfo(0x14, 0, '', 2)
        Get-Process | Where-Object MainWindowTitle | ForEach-Object { "open: $($_.ProcessName): $($_.MainWindowTitle)" }
        # The dialogs for files start here, with the folder of the runner.
        $documents = [Environment]::GetFolderPath('MyDocuments')
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue "$documents\*"
        New-Item -ItemType Directory -Force "$documents\Archive" | Out-Null
        foreach ($name in 'budget.txt', 'meeting-notes.txt', 'travel-plan.txt') {
            Set-Content "$documents\$name" 'Invented for a picture.'
        }
        # 200% needs a large screen, which not every runner offers.
        foreach ($size in @(@(1920, 1080), @(2560, 1440))) {
            try { Set-DisplayResolution -Width $size[0] -Height $size[1] -Force | Out-Null } catch { "resolution: $_" }
        }
        [Screen]::Scale(200)
        "screen $([Screen]::GetSystemMetrics(0)) x $([Screen]::GetSystemMetrics(1))"
    }
    'stage' {
        # A large application needs all of the screen: a smaller scale, and no
        # task bar over it.
        if (-not $env:CI) { throw 'this changes the session: run it on a runner' }
        [Screen]::Scale(150)
        [void][Screen]::ShowWindow([Screen]::FindWindow('Shell_TrayWnd', $null), 0)
    }
    'scheme' {
        $light = [int]($args[1] -eq 'light')
        $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
        Set-ItemProperty -Path $key -Name AppsUseLightTheme -Value $light -Type DWord
        Set-ItemProperty -Path $key -Name SystemUsesLightTheme -Value $light -Type DWord
        $result = [UIntPtr]::Zero
        [void][Screen]::SendMessageTimeout([IntPtr]0xffff, 0x1a, [UIntPtr]::Zero, 'ImmersiveColorSet', 2, 1000, [ref]$result)
    }
    'windows' {
        foreach ($window in [Screen]::Windows([uint32]$args[1])) {
            $r = $window.Value
            "$($r.Left) $($r.Top) $($r.Right - $r.Left) $($r.Bottom - $r.Top)"
        }
    }
    'screen' {
        $width = [Screen]::GetSystemMetrics(0)
        $height = [Screen]::GetSystemMetrics(1)
        $bitmap = [System.Drawing.Bitmap]::new($width, $height)
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        $graphics.CopyFromScreen(0, 0, 0, 0, $bitmap.Size)
        $bitmap.Save($args[1], [System.Drawing.Imaging.ImageFormat]::Png)
    }
    'arrange' {
        # The pointer is in no picture, and the window has the keyboard.
        [void][Screen]::SetCursorPos([Screen]::GetSystemMetrics(0) - 1, [Screen]::GetSystemMetrics(1) - 1)
        $windows = [Screen]::Windows([uint32]$args[1])
        if ($windows.Count -gt 0) {
            # The one at the back is the main one. It may reach over the screen.
            $main = $windows[$windows.Count - 1]
            if ($main.Value.Right -gt [Screen]::GetSystemMetrics(0) -or $main.Value.Bottom -gt [Screen]::GetSystemMetrics(1)) {
                [void][Screen]::SetWindowPos($main.Key, [IntPtr]::Zero, 40, 12, 0, 0, 0x15)
            }
        }
        # In front of its own window the key would open the menu bar.
        if ($windows.Count -gt 0 -and [Screen]::GetForegroundWindow() -ne $windows[0].Key) {
            # Windows lets a program in the background bring a window to the front
            # after a key of its own.
            Press @(0x12)
            [void][Screen]::SetForegroundWindow($windows[0].Key)
        }
    }
    'key' {
        # F10 goes to the menu bar, Down opens its menu; F4 opens a list.
        if ($args[2] -eq 'menu') { Press @(0x79, 0x28) } else { Press @(0x73) }
    }
    'context' {
        [void][Screen]::SetCursorPos([int]$args[1], [int]$args[2])
        [Screen]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero)
        [Screen]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero)
    }
    'menubar' { }
    default { throw "no verb $verb" }
}
