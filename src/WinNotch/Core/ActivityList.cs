namespace WinNotch.Core;

/// <summary>Lower values win.</summary>
public enum ActivityPriority { Alert, Timer, Notice, Media }

public sealed record Activity(string Id, string Icon, string Text, ActivityPriority Priority, long? ExpiresAtMs = null);

/// <summary>Holds everything that wants the resting notch and picks one to show.</summary>
public sealed class ActivityList
{
    private readonly List<Activity> _items = [];

    /// <summary>Adds the activity, or replaces the one with the same id.</summary>
    public void Show(Activity activity)
    {
        Clear(activity.Id);
        _items.Add(activity);
    }

    public void Clear(string id) => _items.RemoveAll(a => a.Id == id);

    /// <summary>The most important activity, newest first among equals.</summary>
    public Activity? Current(long nowMs)
    {
        _items.RemoveAll(a => a.ExpiresAtMs <= nowMs);
        return _items.AsEnumerable().Reverse().MinBy(a => a.Priority);
    }
}
