# Security

Please report a security problem privately: on the repository page, open
**Security**, then **Report a vulnerability**. Do not open a public issue.

The newest release is the one that gets fixes.

## What to know

- Access keys for Plausible and Stripe are encrypted with Windows DPAPI, for the
  signed-in user only.
- Phone transfer runs only while you have it open. Its address contains a random
  128-bit key. It uses plain HTTP, so use it only on a network you trust.
- Releases are built by GitHub Actions from the tagged source. Check a download with
  `gh attestation verify WinNotch-Setup.exe --repo Ahmed8881/WinNotch`.
