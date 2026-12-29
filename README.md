# WinNotch

A notch for Windows: a small bar at the top of the screen that shows what is
happening and opens into tools when you hover over it.

Written from scratch. The behaviour was informed by studying an existing notch
app; see [docs/findings.md](docs/findings.md). No code or artwork from that app
is used here.

## Run

Needs Windows 10 2004 or later and the .NET 9 SDK.

    dotnet run --project src/WinNotch
    dotnet test tests/WinNotch.Tests

Right-click the notch to quit.
