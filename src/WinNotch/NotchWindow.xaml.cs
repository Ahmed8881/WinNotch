using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using Microsoft.Win32;
using WinNotch.Core;
using WinNotch.Tools;

namespace WinNotch;

public partial class NotchWindow : Window
{
    private static readonly Size RestingSize = new(200, 32);
    private static readonly Size OpenSize = new(440, 240);

    private readonly NotchState _state = new();
    private readonly ActivityList _activities = new();
    private readonly DispatcherTimer _timer = new();
    private readonly ITool[] _tools;
    private readonly ClipboardTool _clipboard;
    private IntPtr _handle;

    public NotchWindow()
    {
        InitializeComponent();
        _clipboard = new ClipboardTool(_activities);
        _tools = [new HomeTool(), new MediaTool(_activities), new TimerTool(_activities), _clipboard];
        foreach (var tool in _tools)
        {
            var tab = new Button { Content = tool.Icon, FontFamily = new FontFamily("Segoe MDL2 Assets"), ToolTip = tool.Name };
            AutomationProperties.SetName(tab, tool.Name);
            tab.Click += (_, _) => Body.Content = tool.View;
            Tabs.Children.Add(tab);
        }
        Body.Content = _tools[0].View;
        _timer.Tick += (_, _) => Tick();
    }

    protected override void OnSourceInitialized(EventArgs e)
    {
        base.OnSourceInitialized(e);
        _handle = new WindowInteropHelper(this).Handle;
        Native.MakeOverlay(_handle);
        HwndSource.FromHwnd(_handle).AddHook(OnMessage);
        Native.AddClipboardFormatListener(_handle);
        Place();
        SystemEvents.DisplaySettingsChanged += OnDisplayChanged;
        Tick();
        _timer.Start();
    }

    protected override void OnClosed(EventArgs e)
    {
        _timer.Stop();
        Native.RemoveClipboardFormatListener(_handle);
        SystemEvents.DisplaySettingsChanged -= OnDisplayChanged;
        base.OnClosed(e);
    }

    private IntPtr OnMessage(IntPtr window, int message, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (message == Native.WM_CLIPBOARDUPDATE)
        {
            _clipboard.OnClipboardChanged();
        }
        return IntPtr.Zero;
    }

    private void OnDisplayChanged(object? sender, EventArgs e) => Dispatcher.BeginInvoke(Place);

    private void Place()
    {
        Left = (SystemParameters.PrimaryScreenWidth - Width) / 2;
        Top = 0;
    }

    private void Tick()
    {
        var now = Environment.TickCount64;
        var before = _state.Phase;
        _state.Update(IsPointerInside(), !Native.IsFullscreenAppOver(_handle), now);
        if (_state.Phase != before)
        {
            Apply(_state.Phase);
        }
        foreach (var tool in _tools)
        {
            tool.Tick(now);
        }
        var activity = _activities.Current(now);
        RestingIcon.Text = activity?.Icon ?? "";
        RestingIcon.Visibility = activity is null ? Visibility.Collapsed : Visibility.Visible;
        RestingText.Text = activity?.Text ?? DateTime.Now.ToString("t");
        _timer.Interval = TimeSpan.FromMilliseconds(_state.Phase is NotchPhase.Resting or NotchPhase.Hidden ? 100 : 40);
    }

    private bool IsPointerInside()
    {
        if (!Shell.IsVisible || !Native.GetCursorPos(out var cursor))
        {
            return false;
        }
        var point = Shell.PointFromScreen(new Point(cursor.X, cursor.Y));
        return new Rect(Shell.RenderSize).Contains(point);
    }

    private void Apply(NotchPhase phase)
    {
        Shell.Visibility = phase == NotchPhase.Hidden ? Visibility.Collapsed : Visibility.Visible;
        var open = phase is NotchPhase.Opening or NotchPhase.Open;
        Panel.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
        Resting.Visibility = open ? Visibility.Collapsed : Visibility.Visible;
        var size = open ? OpenSize : RestingSize;
        Animate(WidthProperty, size.Width);
        Animate(HeightProperty, size.Height);
    }

    private void Animate(DependencyProperty property, double to) =>
        Shell.BeginAnimation(property, new DoubleAnimation(to, TimeSpan.FromMilliseconds(NotchState.AnimationMs))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut },
        });

    private void OnQuit(object sender, RoutedEventArgs e) => Application.Current.Shutdown();
}
