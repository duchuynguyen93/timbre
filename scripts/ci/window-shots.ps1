# Chụp cửa sổ thật của timbre.exe ở chế độ demo cho từng tab.
# Chạy trên runner Windows có desktop tương tác:
#   ./scripts/ci/window-shots.ps1 -Exe target/release/timbre.exe -OutDir shots
param(
    [string]$Exe = "target/release/timbre.exe",
    [string]$OutDir = "shots",
    [string[]]$Tabs = @("voice", "mic", "devices", "settings"),
    [string]$Title = "Timbre",
    [int]$TimeoutSec = 30
)
$ErrorActionPreference = "Stop"

Add-Type -ReferencedAssemblies System.Drawing, System.Drawing.Primitives, System.Threading.Thread, System.Runtime.InteropServices -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class Shot {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();

    // Gọi một lần trước mọi lệnh đo/chụp để toạ độ là pixel vật lý, ảnh không bị cắt khi scale > 100%.
    public static void InitDpi() { SetProcessDPIAware(); }

    public static IntPtr FindWindow(uint pid, string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid || !IsWindowVisible(h)) return true;
            var sb = new StringBuilder(256);
            GetWindowText(h, sb, 256);
            if (sb.ToString() == title) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static void Capture(IntPtr h, string path) {
        ShowWindow(h, 9); // SW_RESTORE
        SetForegroundWindow(h);
        System.Threading.Thread.Sleep(1500); // đợi khung hình đầu được vẽ xong
        RECT r; GetWindowRect(h, out r);
        int w = r.Right - r.Left, ht = r.Bottom - r.Top;
        if (w <= 0 || ht <= 0) throw new Exception("cửa sổ kích thước " + w + "x" + ht);
        using (var bmp = new Bitmap(w, ht, PixelFormat.Format32bppArgb))
        using (var g = Graphics.FromImage(bmp)) {
            g.CopyFromScreen(r.Left, r.Top, 0, 0, new Size(w, ht), CopyPixelOperation.SourceCopy);
            bmp.Save(path, ImageFormat.Png);
        }
    }
}
"@

[Shot]::InitDpi()
New-Item -ItemType Directory -Force $OutDir | Out-Null
$exePath = (Resolve-Path $Exe).Path
$logDir = Join-Path $env:LOCALAPPDATA "Timbre"
$failed = $false

foreach ($tab in $Tabs) {
    Write-Host "=== tab $tab ==="
    $env:TIMBRE_DEMO = "1"
    $env:TIMBRE_TAB = $tab
    $outLog = Join-Path $OutDir "$tab.stdout.log"
    $errLog = Join-Path $OutDir "$tab.stderr.log"
    $proc = Start-Process -FilePath $exePath -PassThru -RedirectStandardOutput $outLog -RedirectStandardError $errLog
    try {
        $hwnd = [IntPtr]::Zero
        $deadline = (Get-Date).AddSeconds($TimeoutSec)
        while ((Get-Date) -lt $deadline) {
            if ($proc.HasExited) { break }
            $hwnd = [Shot]::FindWindow([uint32]$proc.Id, $Title)
            if ($hwnd -ne [IntPtr]::Zero) { break }
            Start-Sleep -Milliseconds 300
        }
        if ($hwnd -eq [IntPtr]::Zero) {
            $failed = $true
            Write-Host "::error::Không thấy cửa sổ '$Title' cho tab $tab (exited=$($proc.HasExited))"
            foreach ($f in @($outLog, $errLog, (Join-Path $logDir "timbre.log"))) {
                if (Test-Path $f) { Write-Host "--- $f ---"; Get-Content $f -Tail 80 }
            }
            continue
        }
        [Shot]::Capture($hwnd, (Join-Path (Resolve-Path $OutDir).Path "$tab.png"))
        Write-Host "đã chụp $tab.png"
    }
    finally {
        if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
        $proc.WaitForExit(5000) | Out-Null
    }
}
Remove-Item Env:TIMBRE_DEMO, Env:TIMBRE_TAB -ErrorAction SilentlyContinue
if ($failed) { exit 1 }
