# DPF regeneration and condition checks

## What regeneration does

The diesel particulate filter traps soot. During active regeneration, the
engine controller raises exhaust temperature to burn that soot. The exhaust
can reach roughly 600 °C. Normal automatic regeneration and a diagnostic
service request are different: a request does not override the controller's
prerequisites or guarantee that a cycle will start or finish.

Regeneration does not remove accumulated ash or repair a pressure sensor,
thermostat, damaged filter or underlying engine fault. Avoid resetting filter
replacement/ash counters when the original filter has not been replaced.

## Should this car have a forced regeneration?

There are no fresh vehicle DPF readings in the reports inspected for this
release. The car's age, a distance counter or one calculated soot number does
not establish a need for forced regeneration. For preventive use with no
warnings or loss of performance, let the car manage its normal cycles.

First read the current DDE faults and record the measurements below. A
blocked flag is evidence to investigate, not a permission to bypass a block.
No universal soot-mass or differential-pressure pass/fail limit has been
verified for this particular software. Differential pressure depends on
exhaust flow; compare values at documented operating points and with the
matching BMW specification, rather than comparing idle and driving numbers.

## Use this app to collect evidence

1. In Connection manager, select **USB K+DCAN · E70 D-CAN** and connect
   explicitly. A simulator banner means every reading is synthetic.
2. Scan vehicle. Keep the DDE fault codes, raw responses and status bytes.
   Failed fault-memory reads mean unknown, not fault-free.
3. Open Live engine data. Read once or start recording after identification.
   For the matched D73N57D0 profile the app reads calculated soot mass,
   differential pressure, temperature before the filter, requested/active/
   blocked status, distance and engine operation since successful regeneration.
   Standard OBD coolant temperature is separate and requires advertised support.
4. Check the measurement timestamps. DPF acquisitions are at least ten seconds
   apart; cached readings retain their original acquisition times. Values more
   than thirty seconds old are excluded from the current status assessment.
5. Save/export JSON before and after a normal drive. Have a passenger operate
   a securely placed laptop; do not interact with diagnostic software while
   driving. A saved report is historical evidence, not current conditions.

The panel distinguishes active, requested, blocked, warming up, incomplete,
stale, historical and simulated evidence. It never authorizes a regeneration.
Missing values stay unavailable. Real-car validation of the driver-derived
DPF channels remains pending; record unexpected responses for review.

## Normal road-driving opportunity, if the car is otherwise healthy

Check fuel is comfortably above reserve, fluid levels are correct, and there
are no relevant warnings, overheating, abnormal smoke or performance problems.
Warm the engine fully. Where traffic and speed limits permit, a continuous
steady road journey of roughly twenty to thirty minutes above about 60 km/h
can provide suitable conditions for an automatic cycle. The DDE decides
whether to regenerate. This is not a guarantee or an instruction to defeat
faults, rev the engine stationary, use an arbitrary gear/RPM, or continue
driving a heavily blocked filter.

BMW's bulletin below describes coolant above 75 °C, exhaust upstream of the
DPF above 240 °C, sufficient fuel and no relevant current faults as service
prerequisites. These are guidance from related variants, not a complete
authorization checklist for this European 2012 xDrive30d. Do not substitute
them for its matching BMW/ISTA test plan.

## If a service regeneration is actually indicated

A technician should confirm the exact DDE variant, investigate the cause,
check sensor plausibility, and follow its BMW service test plan. Severe soot
overload, limp mode, oil above maximum, abnormal temperatures or persistent
relevant faults call for diagnosis before another regeneration attempt.
Use the road/workshop procedure that the matched test plan specifies.
This application sends **no forced-regeneration request**.

Afterwards assess completion using the controller status/counters, the soot
trend and pressure at matching operating conditions. A lower calculated soot
value alone does not establish a healthy filter.

## Concerns

The hot exhaust presents a burn/fire risk. Keep clear of dry vegetation and
combustible materials. Do not improvise a stationary regeneration in a garage
or enclosed space. Repeatedly requesting regeneration is not a repair for
faults or ash accumulation. Stop pursuing a regeneration drive if warnings,
overheating or loss of performance appear and obtain a diagnosis.

## Primary sources and applicability

- BMW SI B18 03 10, February 2017:
  https://static.nhtsa.gov/odi/tsbs/2017/MC-10146535-9999.pdf
  Covers the US E70 35d/M57Y and related N47T/N57T vehicles. It is useful
  background, not an exact procedure or fault-code dictionary for this 30d.
- HELLA, exhaust-gas aftertreatment design and diagnostics:
  https://www.hella.com/techworld/us/technical/exhaust-technology/exhaust-gas-aftertreatment-design-diagnostics/
  Explains soot oxidation, high-temperature control, differential pressure
  and ash accumulation. Its example replacement intervals are not adopted
  as a BMW-specific maintenance interval.
