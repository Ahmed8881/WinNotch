namespace WinNotch.Core;

/// <summary>Recent copied text, newest first. Kept in memory only.</summary>
public sealed class ClipboardHistory
{
    public const int Limit = 20;

    private readonly List<string> _items = [];

    public IReadOnlyList<string> Items => _items;

    public void Add(string text)
    {
        if (string.IsNullOrWhiteSpace(text))
        {
            return;
        }
        _items.Remove(text);
        _items.Insert(0, text);
        if (_items.Count > Limit)
        {
            _items.RemoveAt(Limit);
        }
    }

    public void Clear() => _items.Clear();
}
