# Interpreting diagnostic evidence

All maintenance analysis is deterministic and reads saved evidence. Current diagnostic acquisition stays behind the existing identity checks and transport policy.

## DPF and warm-up

The DPF uses acquisition time and rejects repeated cached timestamps, wrong units, contradictory active/blocked flags and values outside their encoding range. Signed differential pressure within the decoder range is retained. Large gaps end the observed cycle. Success requires a contiguous active-to-inactive transition and both since-success counters falling near zero, without a near-rollover baseline. The associated elapsed and distance readings are estimates of the preceding controller interval. An observed transition after a recording starts mid-cycle can have completion evidence with unknown duration. Repeated blocking after an inactive transition without corroborating counters can indicate possible interruption. Cable loss, missing status and sole soot decreases remain incomplete evidence.

The shorter-interval flag requires at least three prior intervals and two recent intervals each below 75% of the prior median. This is a review heuristic. The car may have regenerated while the cable was disconnected. The app shows pre/post differential pressure only for aligned samples within 100 rpm, 5 km/h and 5 °C coolant with the DPF inactive. Similar road speeds alone do not establish repeatable load or exhaust flow.

Warm-up analysis covers the first continuous engine-on segment with valid RPM, road speed and coolant. It reports measured motion time and temperature, and compares saved traces against elapsed operating time. The 75 °C marker comes from related BMW regeneration service guidance. It is not a verified regulation target for every N57. Long captures below it or a sustained drop under measured steady driving can justify repeat observation. Intake temperature is available as intake context only. Ambient temperature, engine load and weather normalization require more evidence. See the [plan and sources](X5-PREVENTIVE-MAINTENANCE-PLAN.md).

## Electrical system and powertrain

The app analyses ECU supply voltage by observed engine state and shows the existing DDE battery registration history and CBS evidence. The voltage channel is not a measured battery-terminal voltage. Smart charging and electrical load affect interpretation. Charge state, health, IBS current/temperature and discharge history are unsupported in this version.

Powertrain comparisons use steady recorded speed and RPM across consecutive sweeps, and group by matched RPM, speed, coolant, controller and requested-value bands. EGS comparisons additionally use recorded gear and converter state. EGS slip uses a temperature band and the existing sequential engine/turbine speed difference. Known active regeneration is excluded. Engine and DPF trends require a recorded inactive status. Each group needs at least three distinct acquisitions per session. A shift flag uses the vehicle's prior within-group variation across sessions and two consistent recent observations. It remains a hypothesis, especially without verified engine load. Report-to-report fault comparison retains raw values and does not label their difference as deterioration.

The local D73N57D0, GSB233 and LMV_84 file hashes matched the documented definitions. Job inventories contain candidates for operating hours, injector smooth-running and IBS identification. Those names alone do not establish correct requests, validity conditions, signedness or the physical cylinder mapping. Existing grouped rail/charge/air and EGR measurements, DPF status and since-success counters, gearbox temperature/speeds/state, stored clutch corrections and VTG counters are reused. No additional manufacturer channels were activated. DPF ash mass, remaining filter distance, actual EGR position, oil level, cylinder corrections and actual gearbox hydraulic pressure remain unavailable in this dashboard.

## Quality and storage

Reports without confirmed VIN attribution can be reviewed individually and stay out of comparative powertrain trends. Saved and imported reports are historical evidence. Synthetic scenarios always use a simulator profile and do not contribute to vehicle observations. Missing values are absent. Zero remains valid where a channel can measure zero.

The existing measurement table stores raw sweeps. Maintenance adds profile, interval, odometer, service, report-link and summary tables. The dashboard can load up to 14 selected reports and 2,400 archived sweeps per report plus the embedded report tail. A cap or unreadable report is disclosed. Derived cycle summaries reference the session and acquisition times. The dashboard rebuilds estimates from the available evidence when asked.
