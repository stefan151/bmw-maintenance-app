# E70 personalisation and ECU-library findings

The reusable library importer, execution-engine audit and batch setup
workflow are documented in [X5-CODING-ENGINE.md](X5-CODING-ENGINE.md).
The 2026-11-05 development import now includes the exact CIC.C1A,
HKL_70.C13 and KMBI_E70.C03 definitions and their version-specific coding
scripts. The app implements the shared native workflow for the matched
digital-speed and remote-tailgate features. See
[X5-COMFORT-CODING.md](X5-COMFORT-CODING.md) for preparation, backup, application
and restoration. The updated C13 identity
check has been replayed offline, and live tailgate validation is pending.

## Available in this build

Personalisation can enable the digital BC speed page on the matched C03
cluster and key closing on the matched C13 tailgate controller. Preparation
automatically captures and saves complete original coding. Applying requires
an exact review and parked/power checks, then performs a guarded block write,
read-back, one ordered module restart and full coding verification. Original
coding restoration uses the saved checksum-validated original.

The Windows live dashboard has a large standard-OBD vehicle-speed display,
km/h or mph, three colour themes and up to six pinned measurements. Preferences
are saved locally. They change the application, not CIC or the car's cluster.
Unsupported speed is unavailable; actual zero is retained as zero. Acquisition
times, simulator provenance and stale/disconnected status remain visible.

Personalisation → **Read cluster identity + coding reference** performs a
bounded read sequence on the exact matched E70 cluster. The 18-byte coding
block shows whether its digital speed page is enabled. A full scan also
captures this profile. Export JSON to retain the evidence.

The existing reviewed CIC English/save/original-German-restore and VTG oil
service workflows are unchanged. Consult their guides before using them.
Neither the library nor these new appearance controls enable general editing.

## Tailgate and factory iDrive

Connect to the car, open Personalisation, and select **Read tailgate coding reference**
and **Read CIC software reference**. Export a single JSON report after both reads.
The parked E70 simulator can demonstrate this workflow with synthetic replies.

The HKL definition places the E70 controller at address 6B with diagnostic
index 0D70. Coding reference reads require C03 or the matched C13 identity
(part 7317419, HW 10, variant SQ). For that C13 controller, the factory
coding-index job accepts the index in the identity table when the separate
request is unsupported. The app recognizes this response.
Eight fixed blocks from 3000 through 3070 are checked against the matching
lengths. C13 block 3070 is 36 bytes, while C03 uses 32. A mismatch stops the
sequence and retains partial evidence. Block 3010 shows the remote-closing
coding. Export JSON after a read with the real cable to capture the C13 baseline.

Both parameter maps and the matching factory coding scripts were located
and decoded offline. The current workflow implements the matched C13 write,
restart, read-back and restoration sequence. The physical operation remains
to be validated on the car.
The public C03 trace changes both switches and the speed table together. It
supports a check of the decoded fields but supplies no write transaction.

The CIC read captures the raw HMI, speech and text version reference from
CICR STATUS_HMI_VERSION. It requires the CICR/C1A identity. The matching
CIC.C1A parameter definition is now imported for named factory coding options.
The version evidence helps identify applicable software. A launcher or
wallpaper replacement would require a verified CIC software path and recovery.
To save a shortcut, highlight a destination, contact or audio source and hold
a numbered preset button. Open OPTION → Split screen and move the controller
right to select the secondary display. For map colours, use Navigation → Map
→ Options → Settings → Day/night mode. The same settings menu offers 3D
perspective where the map supports it. See pages 22 and 164 of the manual.

For the existing Europe PREMIUM maps, request the newest edition already
covered by the vehicle's FSC activation through BMW. Ask for street and address
coverage for your region in the exact edition before acquiring media.
Europe PREMIUM East 2025-2 is listed under BMW part 65905B79297. The listing
does not verify detailed coverage. BMW's documented update uses the matching
map USB and activation through iDrive. Eligibility and media availability
require BMW confirmation.

- BMW enabling-code bulletin https://static.nhtsa.gov/odi/tsbs/2019/MC-10167992-9999.pdf
- BMW USB guide https://rsu.bmw.de/maps/pdf/content/BMW_USB_LEAFLET_EN_2015.pdf
- BMW owner manual https://www.carmanual.org/OwnersManual/bmw/2012_bmw_x5.pdf
- East media listing https://cars245.com/en/item/bmw-65905B79297-usb-update-navmap-europe-premium/
- HKL reference traces https://github.com/yarik-vv/diesel-x5m

## What could usefully be added to the car

| Candidate | Expected result | Evidence still needed before this app writes |
| --- | --- | --- |
| Digital speed in the board computer | Extra page selected with the BC button on the indicator stalk | Supported on the matched C03 profile |
| Tailgate closing from the key | Enable the existing remote closing option | Implemented for the matched C13 profile; physical validation pending |
| iDrive service-history menu | Show the factory service-history screen | `SERVICE_HISTORY` is off in the captured CIC.C1A data; it does not add service records. Write procedure needs validation |
| Maximum iDrive startup volume | Cap the volume restored at startup | Captured `VOL_MAX_ON` is `standard`; other settings need validation for CIC.C1A |
| Digital speed correction | Toggle factory correction for the existing digital speed page | `BC_DIGITAL_V_KORREKTUR` is off in the captured C03 block; this is a separate feature |
| Remote window operation | Open or close windows by holding the key button | Matching CAS3.C09 definition found; confirm the current coding and installed equipment |
| Mirror folding with convenient closing | Fold already-equipped power-folding mirrors using the existing locking function | Installed hardware, matched live FRM identity/coding and an appropriate FRM health check |
| Welcome-light choices/duration | Adjust existing welcome-light behaviour for installed lighting | Matched live FRM identity/coding, supported values and hardware verification |
| Rear wiper interval or automatic wipe in reverse | Adjust the rear wiper's existing behavior | Matching JBBFE3R.C40 settings found; confirm current coding before planning a change |

Digital speed is an extra board-computer page, not a full-screen digital
cockpit. The existing CIC is not a newer iDrive platform. No verified
arbitrary-wallpaper or modern tile-interface conversion is provided by these
diagnostic files. Deeper graphics/firmware work requires its own recovery
design; this release does not flash CIC or alter its disk/software image.

The published E70 feature list supports the coding candidates, but does not
provide byte offsets, installed-equipment proof or a license to reuse another
app's implementation. FRM needs particular care: some older modules can have
latent internal-memory corruption and fail to restart. This app currently
does not implement the diagnostic health detection described by BimmerCode
and does not offer FRM writes.

## Supplied library, inspected offline on 2026-11-02

1,813 PRG-named files were catalogued; 1,811 had readable object/job tables.
00MDS410.prg and ASA_HSR_I350.prg did not have a recognized EDIABAS object
header. No PRG job was run, and no physical port was opened for this research.
The local catalogue retains file paths, hashes, job names and errors so the
same library can support later work without asking for each file separately.
It is not an executable menu and is not distributed with the app.

The supplied CICR, D73N57D0 and LMV_84 files match the definitions used in
1.2.0. Other variants in the directory are references, not automatic matches.

The supported cluster profile uses target 60, part 9231324, HW 12,
coding index 03, diagnostic index 0CF0, variant NS. T_GRTB's assignment table
maps diagnostic 0CF0 at target 60 to **KOMB70 / D_KOMBI / E70**. KOMBI65 is
assigned to E65 diagnostic indices 03F0/03F1 and is not substituted.

KOMB70.PRG SHA-256:
`eee7b30207d9b05a7b5e5d8ff1bfacf2a5c7c328b3cebb2da0e31200b8d11aa6`
The object has 116 named jobs. IDENT establishes 1A 80; C_CI_LESEN establishes
1A 9B; CODIERDATEN_LESEN establishes 22 plus the two-byte block identifier.
Only block 3000 is selected by this app. KOMB70's documented range is not an
invitation to sweep it. Its checksum helper has no transport call; its
presence does not establish a complete verified coding-write workflow.
STEUERN_TACHO is gauge actuation, and condition-based-service coding jobs
do not encode the board-computer digital-speed setting.

The E70 SP-Daten definitions supplied as data by the BMWeb project were
decoded using its published parser and the E70 SWTFSW11/SWTPSW11 tables.
All offsets below are zero-based within the coding payload.

| Definition | Setting | Block | Byte | Mask |
| --- | --- | --- | --- | --- |
| HKL_70.C13 and C03 | TASTER_FBD | 3010 | 0 | 08 |
| HKL_70.C13 and C03 | SCH_FBD | 3010 | 2 | 08 |
| KMBI_E70.C03 | BC_DIGITAL_V | 3000 | 1 | 02 |

A set bit corresponds to `aktiv` for these fields. The latest C03 cluster
capture has the digital speed bit set. The E70 tailgate's chassis byte in
block 3000 is 03 on both revisions and is separate from the coding index.
The current workflow enables both remote-closing flags while preserving all
other bytes. KOMB70's required checksum is recomputed in byte 0. The selected
coding-data write and ordered reset paths were inspected in the matched
factory procedures and packet-construction probes; no arbitrary job runner
is exposed. Full-image read-back follows the restart. These checks do not
replace validation on physical controllers.

## Independent transport guards

The fixed cluster plan is 1A 80, 1A 9B, 22 30 00. Exact identity is required
before continuing; coding-index response must be exactly 5A 9B 03. A mismatch
or failed read stops without a retry and preserves partial evidence. The
physical serial boundary independently requires matching identity and index
observed on that connection within 120 seconds. Re-reading identity clears
the index cache. No imported capture grants access. Minimum request pacing
and existing cancellation/disconnect handling remain in force.

The quick first-block read is a reference. The separate Prepare controls
capture the complete 14-block cluster or eight-block C13 tailgate profile
before creating a review. The physical transport requires its own fresh
identity/index and block observations; ordinary raw writes remain blocked.
Restart is limited to the same operation's acknowledged, read-back-verified
write. General reset, SecurityAccess, actuator tests and flashing remain
outside the capability surface.

## Primary references

- BimmerCode official E70 feature list:
  https://bimmercode.app/vehicles/e70/
- BMWeb published parser and source data:
  https://github.com/dader34/BMWeb/blob/main/tools/decompile/ncs_daten.py
  https://huggingface.co/datasets/CraigFf/bmw-files/tree/main/coding
- BimmerCode official FRM error explanation:
  https://bimmercode.app/faq/ (BCE-006)
- Example MMI hardware route, subject to fitment:
  https://www.bimmer-tech.net/products-bmw-carplay-mmi-cic-retrofit
- Factual PRG evidence is from the owner-provided local files. No proprietary
  files, complete job disassembly, VINs or coding images are bundled here.
