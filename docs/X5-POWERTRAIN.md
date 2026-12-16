# Engine and transmission recording

This update adds read-only measurements for the exact D73N57D0 and GSB233
controller identities listed below. It does not enable
transmission adaptation resets, actuator tests or regeneration requests.
The native reader includes fixed requests and decoding; no new PRG import
is needed for these recording profiles. An updated real-car report is not
required to install or rehearse the update.

## Recording a cold light-throttle symptom

1. Close the previous app and install the 2.2.0 update. Existing German
   coding backups, reports and local measurement archives remain in place.
2. Rehearse in **Connection manager → Simulator · E70/N57 parked service
   test**. Connect, scan, open **Live engine data**, and choose **Cold
   drivetrain jerking**. Simulator values are synthetic.
3. On the car, select the actual USB K+DCAN COM port, connect and scan once.
   Verify the VEHICLE CONNECTION banner. Manufacturer reads require the
   exact fresh controller identity on the current cable connection.
4. Before driving, choose **Cold drivetrain jerking** and start recording.
   With a passenger operating the laptop, mark **Jerking** and **Smooth**
   periods. Record ordinary gentle driving while cold and comparable
   conditions after warming up. The driver must not operate the laptop.
5. Stop recording. Markers show nearby coolant/oil temperature, gear,
   converter state and sampled speed difference when available. Context
   further than six seconds from an event stays unavailable.
6. While stopped and recording paused, **Read gearbox adaptations** captures
   learned clutch filling-pressure corrections A–E. These are stored
   corrections, not measured hydraulic line pressure or a wear percentage.
7. Save and export JSON and session CSV. These include event markers and the
   adaptation capture. **Full recording CSV** exports the separate SQLite
   measurement archive; retain the session JSON alongside it for events.
   JSON retains the most recent 1,200 sweeps; SQLite retains earlier sweeps
   on this laptop. Imported JSON cannot recreate an absent SQLite archive.

## Available profiles

| Profile | Recorded evidence |
| --- | --- |
| Standard engine + DPF | Advertised standard OBD values and the existing matched DPF fields |
| Engine air and fuel comparison | Standard/DPF fields plus DDE actual and target rail pressure, charge pressure and air mass, EGR command and reported deviation |
| Cold drivetrain jerking | RPM, road speed, coolant, eight DDE fields, EGS engine/turbine/output speeds, gearbox oil temperature, actual gear and converter state, sampled engine–turbine difference |

The cold-drivetrain profile pauses DPF polling to bound traffic. Use the
standard or engine profile for DPF evidence. Each physical request is paced
at least 150 ms apart; sweeps start at least two seconds apart, and slow
responses lengthen that interval. Failed channels remain unavailable until
scan or reconnect. There is no automatic exploratory request or retry.
DPF acquisitions remain at least ten seconds apart.

Actual and target traces share units and a common time axis. Red/green
event lines are user observations. Each measurement retains its own time
and raw response. No data is sent online.

## Interpretation and service

Cold light-throttle jerking can have several causes. Compare rail, charge
and air-mass tracking alongside engine/gearbox temperatures and converter
state. EGR command is a requested percentage, not a measured physical
valve position. A control deviation or transient tracking difference does
not by itself identify a failed component.

Controlled converter slip can be normal. The engine–turbine difference uses
two adjacent sequential EGS reads no more than 750 ms apart. It can include
acceleration between reads. This is not simultaneous measured converter
slip, cannot resolve rapid shudder vibration, and has no automatic fault
threshold. Gear retains the raw word; the displayed gear follows the
definition's low-byte text mapping.

Gearbox hydraulic line pressure is unavailable: no verified request for
this GSB233 revision was found. Filling-pressure adaptations are signed
stored values. Even −1 mbar is a valid signed correction. No universal
wear, clutch condition or replacement limit is inferred.

Injector smooth-running jobs are not enabled. The supplied definitions
use system-check state and firing-order results. Test validity and physical
cylinder mapping must be established before displaying them as cylinder
corrections. A scan cannot certify compression, injector delivery or
mechanical engine health. Inspection or mechanical tests may be needed.

ZF recommends an oil change after 150,000 km for its relevant automatic
transmissions, with earlier intervals under higher loads or unknown past
use. Confirm the actual gearbox and use its specified fluid, oil/filter
procedure and temperature-dependent level check. Preserve codes and
diagnose existing symptoms before service; an oil change is not a promised
repair for existing wear. Do not reset adaptations as a diagnostic shortcut.
See [ZF TE-ML 11](https://aftermarket.zf.com/lubricants/en/te-ml_11-en.pdf)
and [ZF oil-change instructions](https://aftermarket.zf.com/sg/aftermarket-portal/for-workshops/useful-tips/transmission-oil-change-pc/).

BMW's E70-inclusive xDrive shudder bulletin lists engine, wheel/tyre,
suspension and transfer-case causes. It does not diagnose every cold light-throttle symptom. See [BMW SI B27 04 15](https://static.nhtsa.gov/odi/tsbs/2015/MC-10147241-9999.pdf).

## Definition evidence and limits

Offline replay used the supplied original jobs, synthetic measurement
responses and the pinned BEST/2 interpreter. Native decoding is covered
separately by Rust tests. No original PRG is included in the installer or
GPL source. Original PRGs remain in the separate personal data archive.

- D73N57D0.PRG SHA-256:
  `c19053fbb2f47f27708bdb8df035b76061967344372a4ebd3093626c2c6a2679`.
- GSB233.PRG SHA-256:
  `a4ff338c786ac883384866e8649760b30809dd565fdd21372882e3d20fdeb5a6`.
- Matched DDE: part 8517015, HW 00, coding 02, diagnostic 0010, variant XY.
- Matched EGS: part 7630461, HW 55 hex, coding 08, diagnostic 1220, variant QO.

The DDE job `STATUS_MESSWERTBLOCK_LESEN` with MODE=JA sends the complete
inline measurement list on every acquisition. MODE=NEIN and a bare `2C 10`
are not permitted. This temporary diagnostic selection does not code the
ECU or start a system-check routine. The exact selection is
`2C 10 06 72 06 41 07 6D 01 F4 07 09 07 9E 00 2C 00 2D`.
The response is exactly `6C 10`, six big-endian unsigned words, then two
bytes, in the selected order:

| Identifier | Meaning | Native decode |
| --- | --- | --- |
| 0672 / 0641 | Actual / target rail pressure | word × 0.045777 bar |
| 076D / 01F4 | Actual / target charge pressure | word × 0.091554 hPa |
| 0709 | Actual air mass | word × 0.024414 mg/stroke |
| 079E | Target air mass | word × 0.030518 mg/stroke |
| 002C | EGR command | byte × 0.392157 % |
| 002D | Reported EGR control deviation | byte × 0.781255 − 100 % |

Charge pressure is the definition's pressure value, not calculated gauge
boost. IPRDR describes the maximum rail reading over the preceding 10 ms.
These exact source constants are retained rather than substituted with
generic OBD formulas. Ambiguous all-ones words are unavailable.

EGS `21 06`, `21 05`, `21 04` read engine/turbine/output unsigned RPM.
`21 01` reads signed word − 48 °C; `21 0A` gives the gear low byte (0=N,
1–8=gear, 10=R); `21 0B` gives converter state (0=open, 1=controlled,
2=closed). Replies must be exactly `61 <identifier> <word>`.
`22 41 3A` reads five signed big-endian mbar corrections after `62 41 3A`.
Requests are fixed in Rust, rechecked at the physical transport and require
a fresh exact identity. No generic raw/job execution is exposed.

**Live validation of the new readings is pending.** A successful offline
job replay or simulator run does not validate the car, gearbox health,
road safety or diagnosis.
