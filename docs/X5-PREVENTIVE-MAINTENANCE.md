# Preventive Maintenance

Open **Preventive Maintenance** and create a vehicle profile. Enter the odometer and its observation date in Configuration, and enter driving estimates if known. The displayed vehicle age uses model year. Typical trip distance and short-trip share come from your entries. A weekly estimate can supply an annual estimate for planning.

Record completed work in Service history. Mileage, date, costs, parts, fluid specifications and notes are optional where the form allows. The schedule needs a completion date for a calendar rule and mileage at the last service and a current odometer for a distance rule. A blank history stays unknown.

Under Configuration, load the saved report list and associate reports with the profile. Full VINs are constrained to one matching vehicle profile. Explicitly attribute reports without a full VIN to the correct vehicle. A simulator profile accepts simulator reports and the synthetic scenario picker never adds data to a vehicle. Under Diagnostic evidence, choose a date range and analyse the associated reports. The dashboard shows the scope and freshness of the historical evidence.

A JSON export is a portable backup of a profile, schedule overrides, odometer entries and service history. You can restore it without overwriting conflicting records. Service CSV is for inspection and spreadsheet use. Keep invoice files outside the app. The JSON carries invoice references and notes, so share it only with the intended recipient.

Keep the existing app data when upgrading. With the app closed, back up the local `recordings` directory, including any SQLite sidecars, and the existing roaming `sessions` directory. The portable maintenance JSON deliberately omits reports, VIN associations, raw SQLite measurements and coding backups. Copy the original directories for whole-machine recovery. Restore them to a separate, closed app account when preserving a destination's existing history.

See [rules](X5-MAINTENANCE-RULES.md), [evidence methodology](X5-DIAGNOSTIC-EVIDENCE.md), and [validation checklist](X5-REAL-CAR-VALIDATION.md).
