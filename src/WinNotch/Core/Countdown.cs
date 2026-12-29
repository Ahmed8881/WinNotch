namespace WinNotch.Core;

public sealed class Countdown
{
    private long? _endsAt;

    public bool IsRunning => _endsAt is not null;

    public void Start(TimeSpan duration, long nowMs) => _endsAt = nowMs + (long)duration.TotalMilliseconds;

    public void Cancel() => _endsAt = null;

    public TimeSpan Remaining(long nowMs) => TimeSpan.FromMilliseconds(Math.Max(0, (_endsAt ?? nowMs) - nowMs));

    /// <summary>True once, on the first call after the time is up.</summary>
    public bool TryFinish(long nowMs)
    {
        if (_endsAt is null || nowMs < _endsAt)
        {
            return false;
        }
        _endsAt = null;
        return true;
    }

    /// <summary>Rounds up, so a new one-minute timer reads 1:00 and zero means done.</summary>
    public static string Format(TimeSpan left)
    {
        var seconds = (long)Math.Ceiling(left.TotalSeconds);
        return $"{seconds / 60}:{seconds % 60:00}";
    }
}
