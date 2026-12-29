using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using Windows.Media.Control;
using WinNotch.Core;

namespace WinNotch.Tools;

/// <summary>Shows and controls whatever Windows reports as the current media session.</summary>
public sealed class MediaTool : ITool
{
    private const int PollMs = 1000;

    private readonly ActivityList _activities;
    private readonly TextBlock _title = new() { FontSize = 18, TextTrimming = TextTrimming.CharacterEllipsis, HorizontalAlignment = HorizontalAlignment.Center };
    private readonly TextBlock _artist = new() { Foreground = Brushes.Silver, TextTrimming = TextTrimming.CharacterEllipsis, HorizontalAlignment = HorizontalAlignment.Center };
    private readonly StackPanel _buttons = new() { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center, Margin = new Thickness(0, 12, 0, 0) };
    private GlobalSystemMediaTransportControlsSessionManager? _manager;
    private long _nextPoll;
    private bool _polling;

    public MediaTool(ActivityList activities)
    {
        _activities = activities;
        AddButton("Previous", "\uE892", s => s.TrySkipPreviousAsync().AsTask());
        AddButton("Play or pause", "\uE768", s => s.TryTogglePlayPauseAsync().AsTask());
        AddButton("Next", "\uE893", s => s.TrySkipNextAsync().AsTask());
        View = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Children = { _title, _artist, _buttons } };
        ShowNothing();
    }

    public string Name => "Media";
    public string Icon => "\uE8D6";
    public FrameworkElement View { get; }

    public async void Tick(long nowMs)
    {
        if (_polling || nowMs < _nextPoll)
        {
            return;
        }
        _polling = true;
        try
        {
            await Poll();
        }
        catch (COMException)
        {
            ShowNothing(); // The player closed while it was being read.
        }
        finally
        {
            _nextPoll = nowMs + PollMs;
            _polling = false;
        }
    }

    private async Task Poll()
    {
        _manager ??= await GlobalSystemMediaTransportControlsSessionManager.RequestAsync();
        var session = _manager.GetCurrentSession();
        if (session is null)
        {
            ShowNothing();
            return;
        }
        var media = await session.TryGetMediaPropertiesAsync();
        _title.Text = media.Title;
        _artist.Text = media.Artist;
        _buttons.Visibility = Visibility.Visible;
        if (session.GetPlaybackInfo().PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing)
        {
            _activities.Show(new("media", Icon, media.Title, ActivityPriority.Media));
        }
        else
        {
            _activities.Clear("media");
        }
    }

    private void ShowNothing()
    {
        _title.Text = "Nothing playing";
        _artist.Text = "";
        _buttons.Visibility = Visibility.Collapsed;
        _activities.Clear("media");
    }

    private void AddButton(string name, string icon, Func<GlobalSystemMediaTransportControlsSession, Task> action)
    {
        var button = new Button { Content = icon, FontFamily = new FontFamily("Segoe MDL2 Assets"), ToolTip = name };
        AutomationProperties.SetName(button, name);
        button.Click += async (_, _) =>
        {
            try
            {
                if (_manager?.GetCurrentSession() is { } session)
                {
                    await action(session);
                }
            }
            catch (COMException)
            {
                ShowNothing();
            }
        };
        _buttons.Children.Add(button);
    }
}
