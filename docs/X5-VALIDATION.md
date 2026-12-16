# BMW X5 Diagnostic Center validation

## Desktop verification

The release checks passed 194 Rust tests, 26 interface tests, 19 static
reader tests and two async command checks (241 total). New coverage checks
the fixed eight-field DDE request, exact header/lengths and source scaling,
EGS state/gear/temperature layouts, signed adaptations including −1 mbar,
nearby acquisition times, independent transport identity gating, disabling
failed reads, profile selection, local event markers and report round-trip.

An independent offline replay executed the supplied D73N57D0
`STATUS_MESSWERTBLOCK_LESEN` job with the complete MODE=JA selection and
synthetic replies. It produced the exact native eight-channel values.
GSB233 speed, gear, converter, temperature and clutch-correction jobs
reproduced their fixed requests and decoded values. Both job groups returned
OKAY. The gear text uses the low byte even when the raw word includes upper
flags. The signed adaptation word FFFF decoded to −1, not unavailable.

The new readings are read-only, require a fresh exact controller identity,
and never open a port automatically. Transmission line pressure, injector
smooth-running, mechanical health scoring and adaptation reset are not
implemented. Live validation of the new readings is pending. See
POWERTRAIN.md for reproducible source hashes, selectors, scaling and limits.

Native desktop control remains unavailable: the Node computer-use runtime
failed to write kernel assets (Windows error 3). Automated interface tests
exercise normal page and command entry points; they are not a native visual
click-through.

The Windows x64 optimized executable built successfully. The compiled
`powertrain_simulator` example used the normal controller scan/sample paths
with real request pacing and a synthetic transport. It acquired 18 standard,
26 engine-comparison and 18 cold-drivetrain channels, then validated and
exported its JSON/CSV/text report with a local user symptom marker. It has
no serial-opening path.

The Windows 10 native launch check created the application's main window
and confirmed executable version 2.2.0, using an isolated WebView2 profile.
The NSIS Windows x64 offline installer completed at approximately 242.23
MiB. No real-car connection or write was made during validation.

The offline WebView2 installer was downloaded directly from Microsoft's
official evergreen x64 endpoint and its Authenticode status was Valid,
publisher Microsoft Corporation. The 214,990,032-byte package SHA-256 is
`1be9d2926954d99dd62653a22efe813160fe0c40f1e422b44e6aaf5473f68eec`.
This replaces the older cached WebView2 package used in 2.1.0.
