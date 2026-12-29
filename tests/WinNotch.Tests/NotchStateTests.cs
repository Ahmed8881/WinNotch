using Xunit;
using WinNotch.Core;

namespace WinNotch.Tests;

public class NotchStateTests
{
    private readonly NotchState _notch = new();

    private NotchPhase At(long now, bool inside, bool canShow = true)
    {
        _notch.Update(inside, canShow, now);
        return _notch.Phase;
    }

    [Fact]
    public void Opens_after_hover_delay_and_closes_after_grace()
    {
        Assert.Equal(NotchPhase.Resting, At(0, true));
        Assert.Equal(NotchPhase.Resting, At(119, true));
        Assert.Equal(NotchPhase.Opening, At(120, true));
        Assert.Equal(NotchPhase.Open, At(320, true));
        Assert.Equal(NotchPhase.Open, At(400, false));
        Assert.Equal(NotchPhase.Closing, At(550, false));
        Assert.Equal(NotchPhase.Resting, At(750, false));
    }

    [Fact]
    public void Brief_pointer_exit_keeps_it_open()
    {
        At(0, true); At(120, true); At(320, true);
        At(400, false);
        Assert.Equal(NotchPhase.Open, At(500, true));
        Assert.Equal(NotchPhase.Open, At(700, true));
    }

    [Fact]
    public void Passing_over_does_not_open_it()
    {
        At(0, true);
        At(100, false);
        Assert.Equal(NotchPhase.Resting, At(150, true));
    }

    [Fact]
    public void Returning_while_closing_reopens_it()
    {
        At(0, true); At(120, true); At(320, true); At(400, false); At(550, false);
        Assert.Equal(NotchPhase.Opening, At(600, true));
    }

    [Fact]
    public void Hides_from_any_phase_and_comes_back_resting()
    {
        At(0, true); At(120, true); At(320, true);
        Assert.Equal(NotchPhase.Hidden, At(330, true, canShow: false));
        Assert.Equal(NotchPhase.Resting, At(340, false));
    }
}
