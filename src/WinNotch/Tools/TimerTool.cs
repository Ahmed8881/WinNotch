using System.Media;
using System.Windows;
using System.Windows.Controls;
using WinNotch.Core;

namespace WinNotch.Tools;

public sealed class TimerTool : ITool
{
    private readonly ActivityList _activities;
    private readonly Countdown _countdown = new();
    private readonly TextBlock _left = new() { FontSize = 48, HorizontalAlignment = HorizontalAlignment.Center };

    public TimerTool(ActivityList activities)
    {
        _activities = activities;
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
        foreach (var minutes in new[] { 1, 5, 10, 25 })
        {
            var start = new Button { Content = $"{minutes} min" };
            start.Click += (_, _) => _countdown.Start(TimeSpan.FromMinutes(minutes), Environment.TickCount64);
            buttons.Children.Add(start);
        }
        var cancel = new Button { Content = "Cancel" };
        cancel.Click += (_, _) => _countdown.Cancel();
        buttons.Children.Add(cancel);
        View = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Children = { _left, buttons } };
    }

    public string Name => "Timer";
    public string Icon => "\uE916";
    public FrameworkElement View { get; }

    public void Tick(long nowMs)
    {
        if (_countdown.TryFinish(nowMs))
        {
            _activities.Show(new("timer-done", Icon, "Timer done", ActivityPriority.Alert, nowMs + 10_000));
            SystemSounds.Exclamation.Play();
        }
        _left.Text = Countdown.Format(_countdown.Remaining(nowMs));
        if (_countdown.IsRunning)
        {
            _activities.Show(new("timer", Icon, _left.Text, ActivityPriority.Timer));
        }
        else
        {
            _activities.Clear("timer");
        }
    }
}
