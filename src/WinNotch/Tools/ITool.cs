using System.Windows;

namespace WinNotch.Tools;

public interface ITool
{
    string Name { get; }

    /// <summary>A Segoe MDL2 Assets glyph.</summary>
    string Icon { get; }

    FrameworkElement View { get; }

    void Tick(long nowMs);
}
