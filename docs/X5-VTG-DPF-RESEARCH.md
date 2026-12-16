# LMV_84 oil service and N57 DPF evidence

2026-11-01. These are static findings from the owner's supplied definitions,
implemented with original Rust code. No BEST job is executed, no diagnostic
interpreter is installed, and no proprietary PRG or full disassembly is bundled.
The static reader follows format facts from lpcvoid's GPL-3.0 bmw-better-vm,
commit 7b1fe6a957f8d41dcb53e505b8180477c7f4c4d5.

## Definition comparison

| File | SHA-256 | Jobs |
| --- | --- | --- |
| d73n57d0.prg | c19053fbb2f47f27708bdb8df035b76061967344372a4ebd3093626c2c6a2679 | 280 |
| lmv_84.prg | 492d7368084a7d6001d3c07f68b26168009d71b4a4c0cbd6a452c8fda3a5d817 | 73 |
| LMV_84_H200.prg | c3f724bf17caf6ec73a93968040233c6aa8f9ddda73456438e18436ddc79e09b | 73 |
| LMV_84_H300.prg | cc6c3648b99fd9c62d4338977268ca5015c313dc7e060cea7db586a529692bae | 68 |

The H200 chassis table lists F01/F02/F07/F10/F11/F12/F13; the other two
list E70/E71/E84. Their counter layouts and scaling differ. The application
uses the generic LMV_84 definition's exact layouts, gated by the owner's
reported part 7633956, HW10, coding index 00, diagnostic 1230, variant XB.
An old H300/H200 layout is rejected rather than silently substituted. A
chassis name in a driver table alone is not live vehicle identification.

## VTG reads and reviewed oil service

All requests target 19. Physical transport independently requires a recent
matching 1A80 identity before manufacturer reads.

| Request payload | Complete positive response | Interpretation |
| --- | --- | --- |
| 22 40 0A | 62 40 0A + ten BE u32, 43 bytes total | HO/service counters |
| 22 40 09 | 62 40 09 + seven BE u32, 31 bytes total | Lifetime counters |
| 22 40 00 | 62 40 00 + two BE u16, 7 bytes total | Terminal 30/30g, raw / 512 volts |

HO words are gear wear 1/2, clutch wear 1/2/3, distance since oil change,
run-in counters 1/2/3, then oil wear. Lifetime words are gear wear 1/2,
clutch wear 1/2/3, distance, then oil wear. Gear scaling is
5.555556e-7 * 4 kWh/count, clutch 5.555556e-7 kWh/count, distance km/count,
oil 0.0625 kWh/count; run-in counts are unscaled. All-ones counters are
ambiguous and unavailable. No remaining-life percentage is invented.

STEUERN_INTEGRATOREN_LOESCHEN contains two xsend sites in sequence:

1. 31 20 F0 03, accepted only with exactly 71 20.
2. 11 01, accepted only with exactly 51, after that acknowledged service.

Its documented conditions are ignition on, engine off and speed below
3 km/h. The app requires speed zero and two stable supported voltage
readings instead. It does not copy the driver's busy retries. The separate
lifetime-clear job uses F0 05 and is never enabled. Calibration,
classification, actuator tests, counter writers and standalone resets remain
blocked. This service resets HO gear/clutch/oil integrators, not just an
on-screen reminder. It is only appropriate after physically replacing oil.

Prepare saves an immutable pre-service identity/counter record with SHA-256;
this is not a restorable software backup. Apply requires the exact plan and
RESET VTG OIL confirmation plus completed-oil-change/ignition/power review.
Identity, counters, supported stationary/engine-off readings and stable
DDE/VTG voltages are rechecked before each command. Two expiring one-use
capabilities are independently checked at the physical serial boundary.
The restart needs a same-workflow positive service receipt. Each intent is
flushed before transmission. After a two-second recovery pause, one read
capture checks oil/service wear and distance zero and lifetime unchanged.
Run-in counters are recorded; they are not assumed to have a particular
reset result. Uncertain/failed steps stop and disconnect without retry,
rollback, fault clearing or another reset. Read-only status is available
after manual reconnection. All-ones or different-length layouts block service.

BMW's E61 training manual explains separate oil/gear/clutch monitoring and
reset/adaptation service functions; it is context, not the E70 wire definition:
https://bmwtechinfo.bmwgroup.com/tech_training_manual/ST046b%20E61%20Complete%20Vehicle.pdf
The newer ATX13-X bulletin is a different generation and is not substituted:
https://static.nhtsa.gov/odi/tsbs/2024/MC-11000500-0001.pdf
No electronic reset is asserted for either differential's oil change.

## DPF monitoring

The engine gate is reported part 8517015, HW00, coding 02, diagnostic 0010,
variant XY, matching D73N57D0 / DDE7.31 / N57 family. This does not establish
an exact N57D30 suffix. The physical transport also verifies identity on its
own connection. Identity is refreshed during long recordings.

2C 10 is the BMW measurement-block read used by this driver. It is not
exposed as arbitrary UDS dynamically-defined identifiers. Only these four
fixed requests exist:

| Payload at target 12 | Complete response | Decode |
| --- | --- | --- |
| 2C 10 04 24 | 6C 10 + BE u16 | (raw * 0.045777 - 1000) hPa, divided by 10 for kPa |
| 2C 10 03 EA | 6C 10 + BE u16 | Calculated soot: raw * 0.015259 g |
| 2C 10 04 2E | 6C 10 + BE u16 | Temperature before DPF: raw * 0.031281 - 50 degrees C |
| 2C 10 04 04 05 AA 03 EE 03 EB 04 08 | 6C 10 + 14 data bytes | Five fields below, 16 bytes total |

MesswerteTab gives the IDs, types, scales and offsets. The named pressure
job constructs the scalar request; STATUS_MESSWERTBLOCK_LESEN establishes
the same read shape for selected table measurements. The regeneration job
appends fields in this exact order:

- 0404: request code, u8. Codes 4 through 6 mean requested. Undefined codes
  above 7 are unavailable instead of being reported as off.
- 05AA: operation-mode flags, BE u32. Active regeneration is low-byte bit 1.
- 03EE: blocking status, u8. Nonzero is blocked per the named job.
- 03EB: distance since successful regeneration, BE u32 metres, /1000 for km.
- 0408: operating time since successful regeneration, BE u32 seconds, /3600
  for hours. This is engine operating time, not elapsed wall-clock time.

Alternative xsend branches in the job are protocol/framing variants, not
a definition request followed by a second live read. The app sends one
request per selected block. ABGLEICH_CSF_LESEN uses service 30 and is not
added merely because its name says read. No parameter/counter write or
forced regeneration command is permitted.

DPF acquisitions are at least ten seconds apart. Cached channels retain the
original acquisition timestamp, and charts remove duplicate acquisitions.
Rejected/invalid channels remain unavailable until scan/reconnect. Exact raw
responses are retained. Header/length errors and ambiguous all-ones data are
not displayed as zero or false. Negative pressure is not clamped to zero;
no diagnosis or regeneration recommendation is inferred from one reading.

## Verification limits and reuse

Command and decoding facts have been checked statically and tested with
synthetic replies, including error paths. The compiled simulator exercise is
not real-car validation. The owner must initiate physical tests; this work
never opens a real COM port. English saving has its own independent evidence
and normal shutdown/startup verification requirement.

scripts/inspect-bmw-definitions.py can catalogue an entire owner-selected
local diagnostic data folder offline. It records job names/offsets and file
hashes without executing them. A catalogue does not auto-enable jobs.
This allows future additions to reuse the available definitions without
asking for individual files repeatedly. Corresponding GPL source includes
the original static reader, tests, fixed codecs and guarded workflows.
