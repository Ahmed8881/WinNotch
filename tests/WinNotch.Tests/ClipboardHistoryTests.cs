using WinNotch.Core;
using Xunit;

namespace WinNotch.Tests;

public class ClipboardHistoryTests
{
    private readonly ClipboardHistory _history = new();

    [Fact]
    public void Copying_again_moves_to_top_and_blank_is_ignored()
    {
        foreach (var text in new[] { "a", "b", "a", "  " })
        {
            _history.Add(text);
        }
        Assert.Equal(["a", "b"], _history.Items);
    }

    [Fact]
    public void Drops_the_oldest_past_the_limit()
    {
        for (var i = 0; i <= ClipboardHistory.Limit; i++)
        {
            _history.Add($"{i}");
        }
        Assert.Equal(ClipboardHistory.Limit, _history.Items.Count);
        Assert.DoesNotContain("0", _history.Items);
    }
}
