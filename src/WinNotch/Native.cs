using System.Runtime.InteropServices;
using System.Text;

namespace WinNotch;

internal static class Native
{
    public const int WM_CLIPBOARDUPDATE = 0x031D;
    private const int GWL_STYLE = -16;
    private const int GWL_EXSTYLE = -20;
    private const int WS_CAPTION = 0x00C00000;
    private const int WS_EX_TOOLWINDOW = 0x00000080;
    private const int WS_EX_NOACTIVATE = 0x08000000;
    private const int MONITOR_DEFAULTTONEAREST = 2;

    [StructLayout(LayoutKind.Sequential)]
    public struct Point { public int X, Y; }

    [StructLayout(LayoutKind.Sequential)]
    private struct Rect { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    private struct MonitorInfo { public int Size; public Rect Monitor, Work; public int Flags; }

    [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll", SetLastError = true)] public static extern bool AddClipboardFormatListener(IntPtr window);
    [DllImport("user32.dll")] public static extern bool RemoveClipboardFormatListener(IntPtr window);
    [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] private static extern IntPtr MonitorFromWindow(IntPtr window, int flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
    [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] private static extern int GetWindowLong(IntPtr window, int index);
    [DllImport("user32.dll")] private static extern int SetWindowLong(IntPtr window, int index, int value);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(IntPtr window, StringBuilder name, int size);

    /// <summary>Keeps the window out of Alt+Tab and stops clicks on it taking focus.</summary>
    public static void MakeOverlay(IntPtr window) =>
        SetWindowLong(window, GWL_EXSTYLE, GetWindowLong(window, GWL_EXSTYLE) | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);

    /// <summary>True when another app fills the display that <paramref name="notch"/> is on.</summary>
    public static bool IsFullscreenAppOver(IntPtr notch)
    {
        var app = GetForegroundWindow();
        var monitor = MonitorFromWindow(notch, MONITOR_DEFAULTTONEAREST);
        if (app == IntPtr.Zero || app == notch || MonitorFromWindow(app, MONITOR_DEFAULTTONEAREST) != monitor)
        {
            return false;
        }
        // A maximized window also covers the display when the taskbar auto-hides, but it keeps its caption.
        if ((GetWindowLong(app, GWL_STYLE) & WS_CAPTION) == WS_CAPTION)
        {
            return false;
        }
        var name = new StringBuilder(64);
        GetClassName(app, name, name.Capacity);
        if (name.ToString() is "Progman" or "WorkerW")
        {
            return false;
        }
        var info = new MonitorInfo { Size = Marshal.SizeOf<MonitorInfo>() };
        return GetMonitorInfo(monitor, ref info) && GetWindowRect(app, out var r)
            && r.Left <= info.Monitor.Left && r.Top <= info.Monitor.Top
            && r.Right >= info.Monitor.Right && r.Bottom >= info.Monitor.Bottom;
    }
}
