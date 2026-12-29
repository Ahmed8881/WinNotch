namespace WinNotch.Core;

public enum NotchPhase { Hidden, Resting, Opening, Open, Closing }

/// <summary>Decides when the notch opens and closes, from pointer position and time only.</summary>
public sealed class NotchState
{
    public const int HoverDelayMs = 120;
    public const int LeaveGraceMs = 150;
    public const int AnimationMs = 200;

    private long _phaseSince;
    private long? _pointerSince;
    private bool _pointerInside;

    public NotchPhase Phase { get; private set; } = NotchPhase.Resting;

    public void Update(bool pointerInside, bool canShow, long nowMs)
    {
        if (pointerInside != _pointerInside || _pointerSince is null)
        {
            _pointerInside = pointerInside;
            _pointerSince = nowMs;
        }
        var held = nowMs - _pointerSince.Value;
        var elapsed = nowMs - _phaseSince;

        var next = Phase switch
        {
            _ when !canShow => NotchPhase.Hidden,
            NotchPhase.Hidden => NotchPhase.Resting,
            NotchPhase.Resting when pointerInside && held >= HoverDelayMs => NotchPhase.Opening,
            NotchPhase.Opening or NotchPhase.Open when !pointerInside && held >= LeaveGraceMs => NotchPhase.Closing,
            NotchPhase.Opening when elapsed >= AnimationMs => NotchPhase.Open,
            NotchPhase.Closing when pointerInside => NotchPhase.Opening,
            NotchPhase.Closing when elapsed >= AnimationMs => NotchPhase.Resting,
            _ => Phase,
        };
        if (next != Phase)
        {
            Phase = next;
            _phaseSince = nowMs;
        }
    }
}
