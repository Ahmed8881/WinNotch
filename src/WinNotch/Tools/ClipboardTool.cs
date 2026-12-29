using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using WinNotch.Core;

namespace WinNotch.Tools;

public sealed class ClipboardTool : ITool
{
    private readonly ActivityList _activities;
    private readonly ClipboardHistory _history = new();
    private readonly StackPanel _list = new();

    public ClipboardTool(ActivityList activities)
    {
        _activities = activities;
        var clear = new Button { Content = "Clear", HorizontalAlignment = HorizontalAlignment.Right };
        clear.Click += (_, _) => { _history.Clear(); Refresh(); };
        DockPanel.SetDock(clear, Dock.Bottom);
        View = new DockPanel
        {
            Children = { clear, new ScrollViewer { Content = _list, VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Focusable = false } },
        };
        Refresh();
    }

    public string Name => "Clipboard";
    public string Icon => "\uE8C8";
    public FrameworkElement View { get; }

    public void Tick(long nowMs) { }

    public void OnClipboardChanged()
    {
        try
        {
            var data = Clipboard.GetDataObject();
            if (data is null || IsPrivate(data) || data.GetData(DataFormats.UnicodeText) is not string text)
            {
                return;
            }
            _history.Add(text);
        }
        catch (ExternalException)
        {
            return; // Another app is holding the clipboard open.
        }
        Refresh();
        _activities.Show(new("copied", Icon, "Copied", ActivityPriority.Notice, Environment.TickCount64 + 2000));
    }

    /// <summary>Password managers mark what they copy with these formats.</summary>
    private static bool IsPrivate(IDataObject data) =>
        data.GetDataPresent("ExcludeClipboardContentFromMonitorProcessing")
        || (data.GetDataPresent("CanIncludeInClipboardHistory")
            && data.GetData("CanIncludeInClipboardHistory") is MemoryStream flag && flag.ReadByte() == 0);

    private void Refresh()
    {
        _list.Children.Clear();
        if (_history.Items.Count == 0)
        {
            _list.Children.Add(new TextBlock { Text = "Text you copy shows up here.", Margin = new Thickness(6) });
        }
        foreach (var text in _history.Items)
        {
            var preview = text.Length > 200 ? text[..200] : text;
            var item = new Button
            {
                Content = new TextBlock { Text = preview.ReplaceLineEndings(" ").Trim(), TextTrimming = TextTrimming.CharacterEllipsis },
                HorizontalContentAlignment = HorizontalAlignment.Left,
                ToolTip = "Copy again",
            };
            item.Click += (_, _) => Copy(text);
            _list.Children.Add(item);
        }
    }

    private void Copy(string text)
    {
        try
        {
            Clipboard.SetText(text);
        }
        catch (ExternalException)
        {
            _activities.Show(new("copied", Icon, "Clipboard is busy", ActivityPriority.Notice, Environment.TickCount64 + 2000));
        }
    }
}
