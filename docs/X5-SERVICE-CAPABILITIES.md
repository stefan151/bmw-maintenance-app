# Service capabilities

Factory coding library adds a read-only vehicle baseline, offline drafts and
live review for supported named settings.
Module pages support recorded factory fault details and matched measurements.
See WORKBENCH.md for setup. The reviewed fault clear saves a before-clear
record, clears one selected module and reads it again. The app records an
acknowledged clear separately from any faults reported after the clear.

Personalisation includes guarded C13 HKL remote-closing and C03 cluster
digital-speed coding, original-coding restoration and read-only CIC software
identification. See COMFORT-CODING.md for the procedure and limits.

- KOMB70/E70: matched C03 digital BC speed page, 14-block original snapshot,
  manufacturer checksum update, one guarded block write, ordered restart,
  full verification and exact original-coding restore. Version 2.0.0 adds
  digital speed correction and the empty BC page on this same matched cluster.
  The quick reference
  remains a separate three-request read. No gauge tests or odometer edits.
- HKL_70/C13: enable TASTER_FBD and SCH_FBD while preserving all other flags.
  Eight-block original snapshot, guarded write/restart, full verification
  and original-coding restore. C03 reference reads remain available; C03 writes
  are blocked. Both comfort workflows are simulator-tested; physical
  vehicle validation is pending.
- Configurable Windows live dashboard: supported OBD speed, km/h or mph,
  local themes and pinned measurements. No vehicle change from preferences.
- DPF evidence panel and offline guide. Incomplete/stale/history/simulator
  states cannot become a current service recommendation. No automatic or
  requested regeneration. Further comfort features require their own
  integration and validation; see PERSONALISATION.md and DPF-GUIDE.md.

- CICR/CIC.C1A: reviewed English slot change, master-copy and reference-CRC
  saving, exact original German coding restoration, and save-only recovery
  when the reviewed working bytes are already present. Both save commands
  come from the supplied CICR.PRG; see CIC-SAVE-EVIDENCE.md.
- CIC service history uses the matched `SERVICE_HISTORY` mask in block 3000
  and a separate original coding backup. The factory `C_C_AUFTRAG` replay
  reproduced the working write and its read-back using the saved CIC identity
  and synthetic replies. The controller uses the same master-copy and CRC
  operations as the language workflow. If you enabled service history after
  English, restore service-history coding first when undoing both changes.
- Preflight, immutable snapshots/checksums, portable backups, per-stage intent
  journaling, no automatic retry/reset/rollback and exact captured read-back.
- Read-only comparison against the original German backup. Matching working
  bytes and positive save replies are distinct from observed persistence
  after a normal shutdown/startup. The new save workflow is not real-car tested.
- Offline diagnostics, fault explanations, engine PID readings, timestamped
  history/charts, JSON/CSV/text export/import and simulators remain available.
- VTG LMV_84: oil/service and lifetime counter reads, terminal voltages and a
  reviewed HO oil-service reset with its one required VTG restart. Strict
  identity/layout gating, immutable pre-service records and post-service
  oil/service-zero + lifetime-unchanged checks. Real-car validation is pending.
  Lifetime reset, clutch calibration and standalone resets remain blocked.
- D73N57D0: fixed differential-pressure, calculated-soot, DPF inlet-temperature,
  regeneration active/requested/blocked, distance and operating time reads.
  The supplied driver establishes the decoding; real-car channel validation
  is pending. Cached values retain acquisition time; failed reads are disabled
  until scan/reconnect. No forced regeneration.
- D73N57D0 battery service supports the exact matched engine controller after
  a same-capacity, same-chemistry replacement. Use ignition on, engine off,
  a stationary vehicle and stable external battery support. Select **Prepare
  battery registration**, verify the saved evidence and confirm the replacement
  and power conditions. The app sends one registration and reads the DDE's
  replacement history again. An acknowledgement with unchanged or unavailable
  history remains unconfirmed. Review the saved result before any further
  service. Battery-type/capacity changes and CBS resets are pending. Forced DPF
  regeneration, firmware flashing, arbitrary commands, generic standalone
  module reset, VIN write, security unlock and actuator tests remain outside
  the supported procedures.

Battery reads use `STATUS_SYSTEMCHECK_PM_INFO_1` in the supplied D73N57D0.PRG
(`c19053fbb2f47f27708bdb8df035b76061967344372a4ebd3093626c2c6a2679`). Odometer
and five replacement entries use unsigned big-endian words in 10 km units.
The registration request comes from `STEUERN_BATTERIETAUSCH_REGISTRIEREN`.
The CBS evidence read comes from `CBS_RESET_DATEN_LESEN`. The app checks the
response header and length before reading either layout. Offline replay and
simulator validation used synthetic replies. Vehicle validation is pending.

Original German backups and local diagnostic records are retained during
updates and removal of obsolete application packages. They are coding/data
records, not previous app executables or firmware-recovery images.
## Preventive Maintenance scope

The maintenance dashboard reads existing reports and recordings and applies local scheduling and evidence rules. See [diagnostic evidence](X5-DIAGNOSTIC-EVIDENCE.md) for reused channels and unavailable measurements.
