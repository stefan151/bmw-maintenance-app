# E70 comfort coding

The app supports reviewed digital-speed and remote-tailgate coding on matched E70 modules. Use the simulator to rehearse preparation, verification, and restoration.

## Procedure

1. Install the current build. Existing sessions and original German CIC backups
   stay in the same application-data folder.
2. For the offline rehearsal, open Connection manager and select the parked
   E70/N57 service simulator. All results in this mode are synthetic.
3. Open Personalisation and prepare the feature. A preceding full scan is
   optional. To use the factory workbench, first read the vehicle configuration
   and stage the named feature as described in WORKBENCH.md.
4. Preparation checks the live identity and coding index, then captures every
   declared coding block. For the matched C13 tailgate, the app uses the index
   from the fresh identity table when the separate index query is unsupported.
   It then checks stationary/engine-off readings and supply voltage. A
   mismatched, missing, short or invalid response stops preparation.
5. Review the saved backup path and proposed changes. **Export this original
   coding backup** copies its JSON and adjacent SHA-256 file for safekeeping.
   Keep both files together. The automatic local backup is already saved.
6. For a real-car operation, use ignition on, engine off, vehicle stationary,
   stable external battery support and a connected laptop. Keep the tailgate
   closed and its movement area clear. Confirm these conditions in the app.
7. Type the displayed confirmation exactly and select **Apply reviewed
   comfort coding**. The review expires after two minutes. A fresh complete
   read must still match the prepared original before a write is allowed.
8. Leave the connection and power in place until the recorded outcome is
   shown. The app writes one block and verifies it. The cluster and tailgate
   use one ordered restart. CIC uses master copy and reference CRC after
   rechecking the working bytes. Each procedure verifies all declared coding
   blocks. A failed step stops the operation and saves its outcome.
9. Check the actual feature. Cycle the BC pages for digital speed. Check key
   closing while observing the tailgate and keeping its movement area clear.
   Check the iDrive menu and confirm persistence after the next normal
   shutdown and startup.

The engine must remain off. OBD support must advertise RPM, speed and ECU
supply voltage; their actual responses must be valid. The supply must be
12.4–14.9 V and stable within the checked interval. A voltage measurement
does not prove reserve battery capacity or replace stable external support.

The simulator exercises the same preparation and confirmation workflow. To
test another preparation immediately, allow the displayed 30-second interval.
Simulator originals cannot authorize a vehicle write.

## Restore and interrupted operations

Use **Find original comfort-coding backups**, select the matching original
and choose **Prepare original comfort-coding restore**. The app verifies the
backup checksum, provenance, module identity and complete current coding.
Current bytes must match that original with only this feature enabled.
Unrelated changes prevent restoration. Restore creates a new before-change
snapshot and uses the same review, power checks and verification as enabling.

Portable backups can be imported with **Import comfort-coding backup**.
An import reads files only. The adjacent SHA-256 file is required and existing
originals are never overwritten. Original German CIC backups use their
separate existing controls and are not modified by either comfort feature.

Every critical step is saved before transmission. A lost acknowledgement or
failed read-back is recorded as a stopped operation, not success. After an
uncertain result, preserve/export the session and original backup. Reconnect
and inspect the module before deciding on another operation. A module that
does not communicate cannot be restored by this coding-data workflow.

These backups contain module coding data, not firmware or disk images.
Firmware flashing, arbitrary reset/actuator commands, VIN/odometer changes,
FRM coding and forced DPF regeneration remain unavailable.

## Implementation and evidence

The shared native workflow is in `x5/coding.rs`. Transport capabilities in
`transport/comfort_coding.rs` independently require fresh identity, coding
index and a matching physical block read. A restart capability requires the
same operation's positive write acknowledgement and exact read-back.
Normal transport requests cannot send either writes or resets.

The HKL_70 `C_CI_LESEN` job first tries `1A 9B`. Replaying a reference
`7F 1A 12` and `5A 80` payloads through that job returned index `13`. The
native app reuses the matched `1A 80` identity it already read and retains
the raw rejection in the report. This applies to the exact C13 controller.
A conflicting positive index, missing reply or other negative reply stops
the capture. See the [HKL_70 coding-index job](https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/HKL_70.md#job-c-ci-lesen).

The complete KMBI_E70.C03 profile declares 14 blocks. HKL_70.C13 declares
eight. Capture lengths, names and bit masks were checked against the pinned
E70 data import; full-byte originals are retained rather than filled from
defaults. Coding maps and manufacturer bytecode are not bundled into the
GPL source distribution.

- KMBI_E70.C03 SHA-256:
  `86ef7f847969ce3fea1910cc9c80bcae7a0dd1b665b50edf230177c3a07b17b3`.
- HKL_70.C13 SHA-256:
  `fdc19971078052a3632624ab9ba0c7aff10f38ad0c316ff01a05758cc1d269ae`.
- Data source commit: `f743fd5cb15e787da7404f2a0b2d1797af79f8ad` in
  https://git.0x45.cz/em/bmw-advanced-tools.
- Decoder/runtime reference commit:
  `e87138ce7e4a2ef9404c3c79e71d31ea7a3ff04b` in
  https://github.com/dader34/BMWeb.

Factory A_E60KMB/A_E65R procedures select C_C_SCHREIBEN for the coding-data
write and STEUERGERAETE_RESET after it. The coding-data path does not select
the separate VIN or coding-change-index write paths. Matched PRG probes
confirm payload 2E + block ID + complete block data, followed by 11 01.
KOMB70 C_CHECKSUMME recomputes the first byte as XOR of the remaining block
bytes. For the recorded example, digital speed changes byte 1 AD to AF and
the checksum byte 0 from 05 to 07. Tailgate coding changes only TASTER_FBD
(block 3010, byte 0, mask 08) and SCH_FBD (byte 2, mask 08). Manufacturer reset
jobs accept positive payload 51 and 51 01; both are followed by full native
read-back verification.

The tests cover exact restoration, unchanged unrelated bits/blocks, original
backup integrity, portable import/export, incorrect identity/index, short
reads, wrong confirmation, expired plans, changed live coding, storage
failure, lost/rejected/ignored writes, wrong acknowledgements, voltage drop,
post-restart differences and both reset acknowledgement forms. No test in
this development session opened a physical vehicle connection.
