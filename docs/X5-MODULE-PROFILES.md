# E70 module profiles

Current profiles retain raw identification and require the matched part/HW/
coding/diagnostic/variant before any specialised operation. 1.2.0 added fixed
D73N57D0 DPF and LMV_84 status reads and separately guarded CIC save/VTG oil
services; see X5-VTG-DPF-RESEARCH.md and X5-CIC-SAVE-EVIDENCE.md.

1.3.0 adds KOMB70/E70 target 60: part 9231324, HW 12, CI 03, diagnostic 0CF0,
variant NS. The owner-supplied T_GRTB table distinguishes KOMB70 from KOMBI65
(E65). The plan is exactly 1A 80, 1A 9B, 22 30 00; the independent index must
be 5A 9B 03. A mismatch or any failed read stops the sequence. The physical
transport independently requires matching fresh identity/index on that
connection. Only the first raw block is captured; this is not a complete
backup or a parameter map. No cluster write is implemented. Details and
definition hash are in X5-PERSONALISATION.md. A session may now contain three
distinct module captures; old schema-1 reports continue to import.

The normal scan selects matched CIC, VTG and KOMB70 captures. Unsupported
variants remain identification evidence, not permission to probe blocks.
Default requests remain reads; existing CIC/VTG writes use separate typed
capabilities. Nothing imported from a report or PRG is executable.

## Historical 1.1.0 read-profile research

The notes below document the initial read implementation. Their then-pending
service work is superseded by the current guides above.

Current 1.1.0 update: identification-table fixed fields (29/58-byte layouts)
are independently reconstructed and matched against the public T_GRTB
address/diagnostic/variant mapping. N57 D73N57D0 matching additionally requires
variant XY and diagnostic index 0010. Raw records remain in the report.
CICR/1A and LMV_84 matches select automatic read capture after a normal scan.
The read policy below remains the default; a separate one-use CIC language
capability is the only write exception (X5-ENGLISH-SERVICE.md).


Reviewed 2026-10-31. These are diagnostic read profiles, not coding-write or
oil-reset implementations. No vehicle communication was performed by the
agent. The owner's earlier capture did not include these three modules.

## Address and protocol evidence

The public EdiabasX SGBD reference is a reverse-engineered rendering of BMW
diagnostic definitions. Its `T_GRTB` phonebook maps the following E-series
roles. A role is only a scan candidate; a successful identification response
is required before the application marks it detected.

| Address | E-series role | Referenced variants |
| --- | --- | --- |
| `00` | Junction box / diagnostic gateway | JBBF70, E70 |
| `19` | Transfer-case controller | VGSG70, E70; LMV_84 and other variants also use this role |
| `63` | Head unit | CICR, CICMR, CHAMP2R and other variants |

Source: https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/T_GRTB.md

`D_MMI` and `D_VGSG` document KWP identification, and `CICR` / `VGSG70`
document identification (`1A`), faults (`18`) and their coding-read services.
The separate UDS `cic` definition is not the E-series `CICR` definition.
Do not replace E-series requests with F-series requests just because both
modules are called CIC or share an address.

- https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/D_MMI.md
- https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/D_VGSG.md
- https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/CICR.md
- https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/vgsg70.md
- https://github.com/emdzej/ediabasx-docs-sgbd/blob/main/docs/sgbd/JBBF70.md

## Exact additional read set

Scanning adds only `1A 80`, then `18 02 FF FF` after positive identification,
at the three addresses above. Existing candidates and engine measurement
requests remain unchanged. This is a fixed list, not an address sweep.

The explicit **Read module details** action is restricted to `19` and `63`:

| Request | Meaning documented by the E-series definition |
| --- | --- |
| `1A 80` | Identification table, retained as raw evidence |
| `1A 9B` | Coding index; a one-byte result is displayed in hex and decimal |
| `1A 91` | Manufacturer hardware identification |
| `1A 87` | Physical hardware identification |
| `1A 89` | Supplier serial number |
| `22 25 02` | Hardware reference |
| `22 25 03` | Program reference |
| `22 25 04` | Data reference |
| `22 3F FF` | Coding change index |

Binary values remain hex unless a documented scalar layout is implemented.
Printable strings are displayed as strings, with the raw response retained.
The combined **Read details + coding blocks** action at `63` additionally
requests only `22 30 00` through `22 30 04`. CICR documents the `3000–3EFF`
coding-data read range. The five selected blocks also appear in a public E70
CIC.C1A NETTODAT capture:
https://github.com/yarik-vv/diesel-x5m/blob/main/Default%20ECUs/CIC%20(CIC.C1A)/NETTODAT.TRC

Only the existence of those block addresses was used. No values, vehicle
identifiers, coding images or copyrighted BMW software packages are bundled
from that car. A different coding index can have different blocks or lengths;
this fixed capture is explicitly **not a verified complete coding backup**.
An unsupported block stops the sequence instead of advancing through a range.
The public example does not establish compatibility with a physical vehicle.

## Execution and evidence handling

- Both the wrapper and physical serial writer enforce target, service,
  identifier and request-length checks. No new write service is allowed.
- A detail capture always identifies its fixed target first. Only a valid
  positive reply permits subsequent reads. This works without a completed
  full scan, so a stopped EGS scan does not prevent CIC/VTG identification.
  Newly identified modules have unknown fault counts until fault memory is read.
- Serial work stays on the blocking worker. Existing pacing is at least
  150 ms between requests; the same module cannot be recaptured within 30 s.
- Each request is attempted once. Optional identification fields can return
  an explicit unavailable error. A failed initial identification, malformed
  response/identifier, or failed coding block stops the capture.
- USB I/O errors, bad frames and incomplete pending responses stop the
  connection. Partial capture records are retained and saved on error/cancel.
- A rescan clears detail captures so a changed/unanswered module cannot
  retain a stale current capture. Previously exported reports remain files.
- Import/export adds an optional `module_details` field to schema 1;
  earlier reports default to an empty collection. Imported requests are
  evidence only and are never executable plans.
- The simulator wraps the upstream E90/N52 engine with explicit synthetic
  CIC, VTG and JBE fixtures. It cannot establish vehicle support or provide
  a real coding image. Real serial connections never fall back to it.

## Remaining work after a vehicle capture

Match the returned ECU identity and coding index to the actual coding
definition and complete transfer-case service procedure. English display
coding must preserve unrelated bits, retain a complete original backup,
show the intended change and verify the read-back. An oil-service function
needs its exact variant-specific sequence, preconditions and result check.
Firmware flashing needs an independently verified programming/recovery path
and official matching firmware; a map version does not establish a need to flash.

The next architectural additions should be versioned per-ECU profiles with
sources, replay tests against owner captures, and operation-specific service
workflows. A generic raw-command console or guessed reset table would not
provide those guarantees.
