using WinNotch.Core;
using Xunit;

namespace WinNotch.Tests;

public class CountdownTests
{
    [Fact]
    public void Finishes_once()
    {
        var timer = new Countdown();
        timer.Start(TimeSpan.FromMinutes(1), 500);
        Assert.False(timer.TryFinish(60_499));
        Assert.True(timer.TryFinish(60_500));
        Assert.False(timer.TryFinish(60_501));
        Assert.False(timer.IsRunning);
    }

    [Fact]
    public void Cancelled_timer_never_finishes()
    {
        var timer = new Countdown();
        timer.Start(TimeSpan.FromSeconds(1), 0);
        timer.Cancel();
        Assert.False(timer.TryFinish(5000));
    }

    [Theory]
    [InlineData(60_000, "1:00")]
    [InlineData(59_001, "1:00")]
    [InlineData(59_000, "0:59")]
    [InlineData(1, "0:01")]
    [InlineData(0, "0:00")]
    public void Formats_rounding_up(int ms, string text) =>
        Assert.Equal(text, Countdown.Format(TimeSpan.FromMilliseconds(ms)));
}
