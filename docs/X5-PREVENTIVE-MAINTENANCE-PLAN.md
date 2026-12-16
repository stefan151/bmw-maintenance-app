# Preventive maintenance implementation plan

1. Add a local SQLite maintenance workspace and connect it to the existing JSON report history and measurement archive. Keep the existing sample table and file formats.
2. Add vehicle profiles, explicitly linked reports, odometer entries, service records, editable interval rules and local import/export. Separate vehicle and simulator profiles by provenance. A report with a full VIN must agree with the profile association. Reports without one require explicit attribution.
3. Analyze timestamped measurements from the recording archive. Reuse exact-profile DDE/EGS and OBD channels. Distinguish a gap or restart from an observed controller state transition. Keep derived evidence reproducible and reference its sample times.
4. Add a separate dashboard with schedule, evidence and configuration views. Keep all maintenance IPC local and independent of the vehicle controller. Test old database compatibility, provenance, incomplete evidence and current diagnostic workflows.
5. Validate the branch on Windows. Record skipped checks and publish a branch for review. Physical validation requires a separate owner-operated session.

## Sources and applicability

- [BMW SI B18 03 10](https://static.nhtsa.gov/odi/tsbs/2017/MC-10146535-9999.pdf) explains short-trip DPF behavior and service prerequisites for its listed applications. Its temperature prerequisite is contextual guidance and does not establish a normal thermostat regulation target for this E70 xDrive30d.
- [BMW CBS bulletin](https://static.nhtsa.gov/odi/tsbs/2013/MC-10150250-9999.pdf) describes mileage/time tracking for covered vehicles. The dates and thresholds in this bulletin do not set schedules for every E70 market.
- [ZF TE-ML 11](https://aftermarket.zf.com/lubricants/en/te-ml_11-en.pdf) recommends 150,000 km for relevant automatic transmissions and permits shorter planning under some conditions. Match the installed transmission before applying the reference. The brief's shorter interval is optional owner policy.
- [Bosch battery sensing](https://www.bosch-mobility.com/en/solutions/sensors/electronic-battery-sensor/) distinguishes measured current, terminal voltage and temperature from derived battery state. ECU supply voltage alone cannot establish battery state.
- [Bosch differential pressure](https://www.boschaftermarket.com/gb/en/parts/products/sensors/) explains the pressure sensor's role. A trend needs comparable operating conditions and plausible sensor readings.
- Existing exact-profile wire definitions and offline replay evidence are described in [powertrain](X5-POWERTRAIN.md) and [DPF/VTG](X5-VTG-DPF-RESEARCH.md). Independent replay is distinct from physical validation.

The factory definitions are local research inputs. No new request is necessary for the analytics below. Candidate channels require a reproducible decoder, appropriate operating context and an independent physical transport gate before they can be added. No chemical oil condition or component life estimate will be inferred.
