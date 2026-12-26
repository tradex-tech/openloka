param(
  [Parameter(Mandatory = $false)]
  [string]$ProcessName = "openloom",
  [Parameter(Mandatory = $true)]
  [string]$OutPath
)

$ErrorActionPreference = "Stop"

Add-Type -ReferencedAssemblies System.Drawing, System.Windows.Forms @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class WinCapture {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [DllImport("user32.dll")]
    public static extern bool SetProcessDpiAwarenessContext(IntPtr dpiContext);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    public static bool IsMostlyBlack(Bitmap bmp) {
        int stepX = Math.Max(1, bmp.Width / 20);
        int stepY = Math.Max(1, bmp.Height / 20);
        int dark = 0;
        int total = 0;
        for (int y = 0; y < bmp.Height; y += stepY) {
            for (int x = 0; x < bmp.Width; x += stepX) {
                Color c = bmp.GetPixel(x, y);
                if (c.R < 5 && c.G < 5 && c.B < 5) dark++;
                total++;
            }
        }
        return total > 0 && ((double)dark / total) > 0.96;
    }

    public static void Capture(IntPtr hwnd, string outPath) {
        try { SetProcessDpiAwarenessContext(new IntPtr(-4)); } catch {}
        ShowWindow(hwnd, 9);
        SetForegroundWindow(hwnd);
        System.Threading.Thread.Sleep(250);

        RECT rect;
        if (!GetWindowRect(hwnd, out rect)) {
            throw new InvalidOperationException("GetWindowRect failed");
        }
        int width = Math.Max(1, rect.Right - rect.Left);
        int height = Math.Max(1, rect.Bottom - rect.Top);

        using (Bitmap bmp = new Bitmap(width, height, PixelFormat.Format32bppArgb)) {
            bool ok = false;
            using (Graphics g = Graphics.FromImage(bmp)) {
                IntPtr hdc = g.GetHdc();
                try {
                    ok = PrintWindow(hwnd, hdc, 2); // PW_RENDERFULLCONTENT
                } finally {
                    g.ReleaseHdc(hdc);
                }
            }
            if (!ok || IsMostlyBlack(bmp)) {
                using (Graphics g = Graphics.FromImage(bmp)) {
                    g.CopyFromScreen(rect.Left, rect.Top, 0, 0, new Size(width, height), CopyPixelOperation.SourceCopy);
                }
            }
            string dir = System.IO.Path.GetDirectoryName(outPath);
            if (!string.IsNullOrEmpty(dir) && !System.IO.Directory.Exists(dir)) {
                System.IO.Directory.CreateDirectory(dir);
            }
            bmp.Save(outPath, ImageFormat.Png);
        }
    }
}
"@

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $proc) {
  throw "No visible window found for process '$ProcessName'."
}

[WinCapture]::Capture($proc.MainWindowHandle, $OutPath)
Write-Output "Captured $ProcessName (HWND=$($proc.MainWindowHandle)) -> $OutPath"
