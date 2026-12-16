# BMW X5 Diagnostic Center

Open **Preventive Maintenance** to create a local profile, enter known service work and review associated diagnostic recordings. See [the maintenance guide](X5-PREVENTIVE-MAINTENANCE.md) for setup and backup options.

Live engine data now offers engine actual/target comparisons and a cold
drivetrain recording profile with gearbox speeds, oil temperature and
converter state. Symptom markers and learned clutch corrections help retain
evidence for investigation. Read POWERTRAIN.md for the cold/warm procedure,
exact support and limits. These new diagnostic measurements are read-only.

Personalisation now includes guarded digital-speed and remote-tailgate coding,
complete original coding backups and exact restoration. See COMFORT-CODING.md
for the procedure, parked/power requirements and simulator rehearsal. Live tailgate validation is pending.

Quick HKL/cluster references and CIC software identification remain available.
See PERSONALISATION.md for factory iDrive and map eligibility information.

Windows 10 x64, offline, for supported BMW X5 E70 modules. No account,
telemetry, cloud backend or development tools are required on the diagnostic
laptop. The installer includes the Microsoft WebView2 offline runtime.
The local installer is unsigned. Keep its matching GPL source/notices.

## Install and choose the source

Close the old app and run the new installer to upgrade the same per-user app.
Do not uninstall with any option that deletes application data. Original German
coding backups and sessions are kept separately in the app data directory.
Obsolete application packages are removed from the development release folders
only after replacement validation; diagnostic records remain preserved.

Start with **Connection manager → Simulator · E70/N57 parked service test**
for the English, VTG and DPF workflows. All identities, counters, VIN and
measurements are synthetic; this is not validation on your vehicle. The
separate general E90/N52 simulator remains available for diagnostics and
deliberately does not match the language/DPF service profiles.

For the vehicle, install the cable manufacturer's official driver if necessary.
Use **USB K+DCAN · E70 D-CAN**, select the detected COM port or enter it manually,
then Connect. FTDI is identified only as an adapter candidate. Check Windows
Device Manager advanced port settings: FTDI latency timer 1 ms. Use the cable's
D-CAN switch position as documented by its manufacturer. Close other diagnostic
software so only this app owns the port. No car connection starts automatically.

## Diagnostics

- **Overview:** owner-supplied vehicle information is labelled separately from
  ECU evidence. VIN, chassis and engine details remain unconfirmed if unavailable.
- **ECU & fault scanner:** reads fixed E-series candidates. A module is detected
  only after a valid identification. Failed fault reads mean unknown fault count.
  Engine, CIC and HKL descriptions use matched identities and preserve the raw
  code and status. The app shows present or inactive for the exact fault
  records verified with the supplied definitions. HKL A2C7 describes the
  close-button illumination circuit.
- **Module details & services:** read CIC or VTG directly, even before a full
  scan. The matched normal scan also captures their bounded detail sets. Reads
  may show unavailable fields. CIC blocks 3000–3004 are a fixed reference set.
- **Personalisation:** read the E70 cluster's digital speed setting and the
  matched HKL tailgate's remote-closing setting. The app keeps the raw
  responses and reports an incomplete capture if a check fails. These two
  quick references remain read-only. The Prepare controls above them create
  complete backups for the two guarded comfort-coding workflows. See
  COMFORT-CODING.md and PERSONALISATION.md for details.
- **Live engine data:** scan the engine ECU first. Choose standard/DPF,
  engine comparison or cold-drivetrain recording. Only advertised standard
  OBD-II PIDs and fixed exact-profile manufacturer reads are sampled. Charts use timestamps
  and units. Unsupported or failed fields remain unavailable, not zero.
  The desktop speed display supports km/h/mph, three local themes and up to
  six pinned channels. Appearance preferences change the Windows app only.
  The DPF panel differentiates requested, active, blocked, missing and stale
  data; it never authorizes regeneration. Read DPF-GUIDE.md before planning
  a drive or service. A saved report is historical; simulator data is synthetic.
- **Diagnostic insights:** local deterministic descriptions, evidence, possible
  causes and inspection suggestions. A code alone does not prove a failed part.
- **Session history:** save, reopen and export/import local reports. Comparison
  requires matching recorded full VINs and the same simulator/vehicle provenance.
  A VIN suffix alone cannot authorize cross-session comparison.

Use JSON for complete evidence and coding checks, CSV for tabular analysis, or
Printable text for a readable report. Imported reports never supply executable
commands. Exports may contain VIN/vehicle data; they are sent nowhere automatically.

Stop requests cancellation; USB failures preserve recorded data and close the
connection. Reconnect explicitly. The app does not repeatedly retry failed ECUs.

## English language and original German coding

**Read ENGLISH-SERVICE.md before a vehicle write.** The CIC workflow uses master-copy and reference-CRC saving. The supplied CICR definition provides the commands;
the new full workflow remains subject to real-car shutdown/startup verification.

1. Park with the engine off and stable external power. Connect in vehicle mode.
2. Module details & services → Find original German backups. Select the original
   VEHICLE backup; import its JSON/checksum pair if needed. The original is never
   overwritten. Export a copy elsewhere if you have not already done so.
3. Check current coding against original (read-only) can distinguish original
   French-slot coding, the English-only difference, or unrelated changes.
4. With French present, Prepare English (UK) reads/checks the live configuration
   and creates a new snapshot/checksum. Review the working-byte change and both
   save steps. Type ENABLE ENGLISH and acknowledge the stated power/state checks.
5. Apply rechecks identity, supported RPM/speed/voltage and coding, then journals
   and performs working write/read-back, master copy, reference CRC and final
   read-back. Vehicle state and all captured blocks are rechecked before each save.
6. Acknowledge/read-back success is labelled save_acknowledged_read_back. Select
   English when available, disconnect and allow normal locked shutdown/sleep.
   Check at startup and the next morning. Reconnect and perform the read-only
   comparison. Do not disconnect the battery or assume a flash is needed.

If English working coding is already present, select the original German backup
and **Prepare save existing English**. Review and type SAVE ENGLISH. This validates
that single difference and saves it without another working-block rewrite.

**Prepare restore original German coding** requires that exact original, the
same live CIC and no unrelated captured differences. Review and type RESTORE
ORIGINAL. The original coding is saved to master/CRC as well, even if its working
bytes already match. Select German if needed and verify after normal shutdown.

A new before-change snapshot is always separate from the first original. The
backup/checksum is flushed before Apply is offered. Plans expire after two
minutes and are discarded on disconnect, scan, comparison or cancellation.
The backend requires engine off, speed zero, voltage 12.4–14.9 V on two supported
samples with variation at most 0.3 V, plus stable external-power acknowledgement.
Running the engine or missing readings cannot bypass these checks.

If a stage fails or Stop is used after transmission, some working/master change
may already have occurred. The app records stage intent and replies, disconnects
and does not automatically retry, reset or roll back. Preserve the report and
original backup, then re-identify before reviewing recovery. If the head unit
stops communicating, these coding snapshots cannot provide firmware recovery.
They are not a complete master-memory, bootloader, firmware or disk backup.

## Transfer-case oil service

1. Complete the physical transfer-case oil change with the correct fluid/fill
   procedure. This service does not perform the mechanical work and is not a
   differential-oil or automatic-transmission reset.
2. Park with ignition on, engine off and stable external power. Stop live
   monitoring. Open Module details & services → VTG → Read oil/service counters.
3. Prepare transfer-case oil service reads the exact supported LMV_84 identity,
   ten service and seven lifetime counters, and terminal voltages. It saves an
   immutable pre-service JSON/checksum record before offering Apply.
4. Review that the service resets HO gear/clutch/oil integrators and includes
   one VTG restart. Lifetime reset and clutch calibration are not included.
   Type RESET VTG OIL and acknowledge the completed oil change and stated
   vehicle/power conditions. Plans expire after two minutes.
5. Apply rechecks the live state and counters before each of its two commands,
   journals each intent, then reads back oil/service wear/distance zero and
   lifetime counters unchanged. Success is acknowledged_read_back, with raw
   evidence retained. Real-car service validation remains pending.

A pre-service counter record is not a restorable firmware/coding backup.
This reset cannot be undone automatically. If acknowledgement or verification
fails, stop and retain the report: the counters may already have changed.
Reconnect manually and read status before reviewing another action. The app
never repeats the reset, clears faults, calibrates the actuator or resets
lifetime wear to hide an uncertain result. Unknown hardware/layouts are blocked.

## N57 DPF monitoring

Scan first, then Live engine data → Read once or Start recording. The exact
D73N57D0 identity must match the implemented profile. DPF channels are pressure,
calculated soot mass, temperature before the filter, regeneration active,
requested and blocked flags, distance since the last successful regeneration,
and engine operating time since that event. These are read-only.

The supplied N57 definition establishes these requests/formulas, but physical
channel validation is pending. DPF acquisition is limited to one sweep per ten
seconds. Between acquisitions the card keeps its actual last-read timestamp;
the chart does not create additional points for cached values. A rejected or
invalid channel stays unavailable until an explicit scan/reconnect. No missing
reading is treated as zero and no unsupported status is treated as off.

Soot is an ECU calculation; the app does not infer that regeneration is safe or
needed from it. There is no forced-regeneration button or command. See
VTG-DPF-RESEARCH.md for definition hashes, protocol evidence and limitations.
