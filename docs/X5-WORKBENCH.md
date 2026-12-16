# BMW X5 Diagnostic Center 2.1 workbench

For your diagnostic laptop, extract the private personal data ZIP once. It
contains the catalogue and the ten matching diagnostic definitions from
your local files. Select the extracted JSON and ECU folder in steps 1 and 2.
Keep this private transfer separate from the GPL application and source.

1. Open **Factory coding library**. Choose **Import library JSON** and select
   the personal E70 catalogue, or choose **Compile from factory files** and
   select the local package containing NCSEXPER/DATEN/E70.
2. Choose **Import diagnostic definitions** and select the EDIABAS ECU
   folder. The importer checks the revision of each supported definition.
3. Connect the parked E70 simulator or the vehicle. Select **Read my vehicle
   configuration**. The app saves the 10 core scans, seven additional
   candidate checks, matched module captures and DDE workshop evidence. It
   reads CAS vehicle order when the matching diagnostic definition is installed.
4. Open the ECU scanner, select **Open module**, then choose **Read factory
   diagnostics**. Each module page retains the measured response, timestamp
   and factory result or reason it was unavailable.
5. Browse the coding library in guided or expert view and stage settings.
   Select **Preview changes**. For a supported selection, **Prepare … change**
   checks the complete current module capture, saves original coding and opens
   a separate live review. Other selections are available for offline preview.

Existing E70 library and diagnostic imports work in 2.1. The supported draft
selections are iDrive service history, digital speed, digital speed correction,
the empty board-computer page and the paired HKL remote-closing flags. Preview
several modules together and review one supported change at a time. After a
verified write, the app refreshes the affected coding blocks from read-back.
The cluster review includes its required checksum byte.

## Coverage

- Coding references cover CIC.C1A, KMBI_E70.C03, HKL_70.C13, CAS3.C09,
  JBBFE3R.C40 and FRM3_E7X.C32 on the reviewed identities. The CAS capture
  covers seven ordinary coding regions. The three CBS-related regions are
  listed as missing. The baseline retains any partial reads.
- Factory diagnostics include fault memory and available environmental
  details for the ten matched definitions. Specific measurements cover
  DDE, GSB233, DXC_70, CAS, KOMBI, VTG and CIC. Real responses must pass
  each job's identity, request and response checks.
- CIC.C1A service history changes the menu flag in block 3000, byte 22. The
  workflow backs up all five blocks, verifies the working write, saves master
  coding and reference CRC, and checks all blocks again. Confirm the menu on
  the car after its normal shutdown and startup. It can only display the
  menu that the installed CIC supports.
- Fault clearing applies to one reviewed module. Save the before-clear
  report, perform the repair, confirm the parked/power conditions and type
  the displayed confirmation. The app records the clear acknowledgement and
  reads the selected fault memory again. An empty reread records a clear.
  An uncertain exchange records an uncertain outcome and stops.
- **Module details & services** shows DDE battery replacement history and
  raw CBS evidence. The battery operation applies after a new battery of the
  same capacity and chemistry is installed. The app saves the previous DDE
  history, requires a separate review, sends the registration once and checks
  whether the history recorded the replacement. Use the parked simulator to
  practice. See SERVICE-CAPABILITIES.md for operating conditions.
- Existing guided CIC language, HKL key closing, cluster digital speed and
  VTG oil services have their own controls. Engine-oil and brake CBS resets,
  broader CAS and junction-box changes, and FRM coding are pending.
- Measurement sweeps are saved in the local SQLite archive. **Full recording
  CSV** exports all archived sweeps, including those outside the chart
  window. JSON reports retain the chart window and the archive count.

## Sources and runtime

The BEST/2 interpreter and selected offline compiler sources are from BMWeb
revision `e87138ce7e4a2ef9404c3c79e71d31ea7a3ff04b`. The pinned Node.js and
Python runtimes are local application resources. Rust selects each approved
read, controls K+DCAN and journals service writes. The interpreter receives
recorded replies through stdin. It never opens the cable. The installer and
GPL source exclude BMW PRG files and private vehicle captures.
