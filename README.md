# BMW X5 Diagnostic Center

This is an offline Windows app for diagnosing and maintaining a BMW X5 E70. Plug in a K+DCAN cable to scan the car, or start with the built-in simulator to try the workflow at your desk. Reports and coding backups stay on your computer.

## What you can do

- Scan modules, read fault codes, and compare saved diagnostic reports.
- Record live engine, gearbox, and diesel particulate filter data on supported controllers. Add a timestamped marker when a symptom occurs so you can find it in the recording later.
- Keep a local maintenance schedule, log completed work, and compare saved DPF, warm-up and powertrain evidence. Start with the [Preventive Maintenance guide](docs/X5-PREVENTIVE-MAINTENANCE.md).
- Review supported coding and service actions, such as selected iDrive and cluster settings, transfer case oil service, and battery registration.

The [user guide](docs/X5-USER-GUIDE.md) walks through the app. Check the [capability guide](docs/X5-SERVICE-CAPABILITIES.md) for compatible modules and the steps to follow before making a change.

## Build on Windows

Install Git, Rust with the MSVC toolchain, Node.js, Python 3, and Visual Studio C++ Build Tools with the Windows SDK. Open PowerShell in the repository and run:

```powershell
npm ci
.\scripts\build-x5.ps1 -TestOnly -TargetDir C:\BMWDiagnosticBuild
```

Run the same script without `-TestOnly` to build the Windows x64 installer. Use any writable drive with room for the build. For vehicle use, install your cable's Windows driver. The [workbench guide](docs/X5-WORKBENCH.md) covers optional local factory definitions.

## How it works

Tauri 2 displays the HTML and JavaScript interface in `x5-ui/` through WebView2. The Rust backend in `src-tauri/src/x5/` handles diagnostic workflows and uses the serial transport in `src-tauri/src/transport/`. Python and Node.js helpers handle recording storage, definition imports, and offline job replay. Reports and coding backups use JSON. Full recording sweeps use SQLite.

Try the CSV exporter with the included [schema](database/recordings-schema.sql) and [synthetic sample](database/recordings-sample.sql).

```powershell
python -c "import sqlite3; from pathlib import Path; db=sqlite3.connect('sample-recordings.sqlite3'); db.executescript(Path('database/recordings-schema.sql').read_text()); db.executescript(Path('database/recordings-sample.sql').read_text()); db.close()"
python scripts/recording_store.py export sample-recordings.sqlite3 1-1 --mode simulator --output sample-recordings.csv
```

Use a fresh sample database for the seed and synthetic data in public bug reports.

## Credits

Derived from [BeeEmUu](https://github.com/ohgeeceee/beemuu), with parts of BMWeb used for offline decoding. See the [GPL-3.0-or-later license](LICENSE), [project notice](NOTICE-X5.md), and [third-party notices](THIRD-PARTY-NOTICES.txt).
