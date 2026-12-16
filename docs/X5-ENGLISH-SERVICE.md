# CIC.C1A English language and coding save

The original configuration is German. English (UK) replaces the French menu
entry in slot 2; German slot 1, the German master-language setting and every
other captured byte remain unchanged.

The app uses the CIC master-copy and reference-CRC save jobs. See CIC-SAVE-EVIDENCE.md for the definition and response handling. The workflow has simulator coverage. Confirm persistence after a normal vehicle shutdown and restart.

## Procedure for the matched German configuration

1. Keep the car parked, engine off, with a stable external power supply.
   Connect the cable and select the vehicle COM port. Nothing starts by itself.
2. Open **Module details & services**. Choose **Find original German backups**
   and select your VEHICLE original. Use **Import original backup copy** if it
   is elsewhere; its JSON and adjacent SHA-256 file must be together.
3. **Check current coding against original (read-only)** can confirm whether
   the original French configuration, English-only change, or other changes
   are currently present. It performs no coding. Allow 30 seconds between
   direct CIC captures. A failed or partial read is unavailable, not a match.
4. If French is present, choose **Prepare English (UK)**. With an original
   selected, all captured live coding must match it. Preparation is read-only:
   it checks the exact CIC identity, captures five blocks, verifies supported
   RPM/speed/voltage readings, and flushes a new snapshot and SHA-256.
5. Review the one-byte working change and the save sequence. Original German
   backups are never overwritten. Type **ENABLE ENGLISH**, acknowledge parked,
   engine-off and stable external power, then Apply.
6. Apply rechecks everything, journals each stage before transmission, writes
   the reviewed working block if necessary, verifies the five blocks, copies
   coding into master storage, saves its reference CRC, then reads back again.
   Identity, vehicle state, voltage and all five blocks are rechecked before
   each save. No automatic retry, reboot, reset or flash is sent.
7. A result of **save_acknowledged_read_back** means both save jobs were
   positively acknowledged and the captured working bytes match. It is not
   yet proof of persistence after shutdown. Select English (UK) in iDrive when
   available. Disconnect the app, allow normal locked vehicle sleep, then check
   after startup, including the next morning. Do not disconnect the battery.
8. Reconnect and use the read-only comparison with the original backup. English
   should be the sole captured difference. Retain the report. If the menu or
   bytes revert, export the evidence rather than repeatedly recoding.

The real-car duration has not been measured. This workflow includes repeated
state checks and two additional save requests; the old five-second simulator
timing is not an estimate for it. Keep power and the cable stable until the
result and local report have been saved. First-response and pending-response
timeouts remain bounded. Engine running, speed nonzero, unsupported/missing
readings or voltage outside 12.4–14.9 V stop the next write/save. Two voltage
samples must differ by at most 0.3 V. External-power acknowledgement is also
required; a voltage snapshot cannot guarantee future power stability.

## If English coding is already present

Select the exact pre-English original German backup, then **Prepare save
existing English**. The live configuration must match that original except
slot 2 being English. Review and type **SAVE ENGLISH**. This workflow saves
master storage and its CRC without rewriting the working block. It supports
reviewed recovery from an old working-only write or an uncertain partial save;
it never guesses another setting or retries automatically.

## Restore original German coding

Select the original backup and **Prepare restore original German coding**.
Only the same live CIC identity and original/English-only captured states are
accepted. Review and type **RESTORE ORIGINAL**. A new before-change snapshot
preserves the current state separately. The app writes the inverse slot change
only if needed, then performs master-copy and CRC saving and compares all five
captured blocks with the original. It also saves when the original working
bytes are already present, since that alone does not prove master-memory state.
Check the result after normal shutdown/startup and select German if needed.

The first original backup remains unchanged. **Export original backup copy**
copies its exact JSON and adjacent SHA-256, without replacing existing files.
Keep a copy elsewhere. Import validates both files and does not contact the car.
Vehicle and simulator originals cannot be interchanged. Backups remain in the
app's per-user sessions/cic-language-backups directory across app upgrades.

## Uncertain results and backup limits

The journal records working-write, master-copy and reference-CRC intent/replies
separately. If a request times out, is rejected, read-back differs, storage fails
or Stop is used after transmission, some change may already have occurred.
The app disconnects after an uncertain attempt and does not retry or roll back.
Preserve the original and the report; re-identify before reviewing a recovery.
Stop cannot undo a request already transmitted.

These are snapshots of coding blocks 3000–3004, a fixed reference set. They are
not a certified complete master-memory dump, firmware image, bootloader or disk
backup. They cannot recover a head unit that no longer communicates or repair
interrupted flashing. Firmware flashing, generic module resets, SecurityAccess,
arbitrary commands and general editing remain unavailable.

The protected master *coding storage domain* is different from the German
LANGUAGE_MASTER setting. Copying the reviewed coding does not translate or
replace the German bytes. English voice resources and cluster language are not
promised by this head-unit menu change.

## Developer reference

The slot mapping was reconstructed from paired E70 CIC.C1A FSW/NETTODAT traces:
https://github.com/yarik-vv/diesel-x5m/tree/main/Default%20ECUs/CIC%20(CIC.C1A)
https://github.com/yarik-vv/diesel-x5m/tree/main/Coded%20ECUs/CIC%20(CIC.C1A)
Block 3000 offset 0B changes 06 to 02; protected German offsets 0A and 2A stay 01.
The full 120-byte working block is transmitted with all other bytes preserved.

Ordinary diagnostic requests remain read-only. The private physical transport
capabilities permit only the reviewed slot change and the two fixed save jobs
at CIC address 63, with fresh connection-local evidence and ordered receipts.
The BMW PRG is not required on the diagnostic laptop and is not bundled.
