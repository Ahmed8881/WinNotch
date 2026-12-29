using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace WinNotch.Tools;

public sealed class HomeTool : ITool
{
    private readonly TextBlock _time = new() { FontSize = 48, FontWeight = FontWeights.SemiBold, HorizontalAlignment = HorizontalAlignment.Center };
    private readonly TextBlock _date = new() { FontSize = 14, Foreground = Brushes.Silver, HorizontalAlignment = HorizontalAlignment.Center };

    public HomeTool() => View = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Children = { _time, _date } };

    public string Name => "Home";
    public string Icon => "\uE80F";
    public FrameworkElement View { get; }

    public void Tick(long nowMs)
    {
        var now = DateTime.Now;
        _time.Text = now.ToString("t");
        _date.Text = now.ToString("D");
    }
}
