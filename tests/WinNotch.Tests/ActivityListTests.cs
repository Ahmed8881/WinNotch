using WinNotch.Core;
using Xunit;

namespace WinNotch.Tests;

public class ActivityListTests
{
    private readonly ActivityList _list = new();

    [Fact]
    public void Notice_covers_media_until_it_expires()
    {
        _list.Show(new("media", "", "song", ActivityPriority.Media));
        _list.Show(new("copy", "", "Copied", ActivityPriority.Notice, 1000));
        Assert.Equal("copy", _list.Current(999)?.Id);
        Assert.Equal("media", _list.Current(1000)?.Id);
    }

    [Fact]
    public void Newest_wins_among_equals()
    {
        _list.Show(new("a", "", "", ActivityPriority.Notice));
        _list.Show(new("b", "", "", ActivityPriority.Notice));
        Assert.Equal("b", _list.Current(0)?.Id);
    }

    [Fact]
    public void Same_id_replaces_and_clear_removes()
    {
        _list.Show(new("timer", "", "0:02", ActivityPriority.Timer));
        _list.Show(new("timer", "", "0:01", ActivityPriority.Timer));
        Assert.Equal("0:01", _list.Current(0)?.Text);
        _list.Clear("timer");
        Assert.Null(_list.Current(0));
    }
}
