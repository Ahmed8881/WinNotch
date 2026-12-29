using System.Windows;

namespace WinNotch;

public partial class App : Application
{
    private Mutex? _single;

    protected override void OnStartup(StartupEventArgs e)
    {
        _single = new Mutex(true, "WinNotch.SingleInstance", out var first);
        if (!first)
        {
            Environment.Exit(0);
        }
        base.OnStartup(e);
    }
}
