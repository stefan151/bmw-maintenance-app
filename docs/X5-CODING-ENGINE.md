# Reusable E70 coding engine

The application needs a complete local coding library and an execution
runtime that follows the module's factory coding procedure. A feature
selects named settings. The runtime handles identification, coding index,
coding reads, checksums, saving and verification.

`scripts/bmw_coding_library.py` now compiles every supplied chassis definition
in one pass, checks every frame checksum, preserves identifiers and masks,
indexes the local PRG catalogue and reports missing chassis files. Searches
and offline drafts use the compiled catalogue. New named settings use the
same draft function.

The importer also decodes the E70 SGET and SGVT selection tables, preserving
their conditions. SGET supplies version-specific script bindings. SGFAM
supplies the family fallback. They can differ, so a family fallback must not
override a matching version-specific procedure. Identical duplicate files
are deduplicated by SHA-256; conflicting revisions remain unresolved.

The importer and planner are development tools. Version 1.5.0 integrates a
shared native prepare/backup/write/restart/verify/restore workflow for the
matched digital-speed and remote-tailgate features. A general executor for
all imported NCS settings remains future work. See
[X5-COMFORT-CODING.md](X5-COMFORT-CODING.md).

## Engine audit on 2026-11-05

| Component | Source findings | Integration use |
| --- | --- | --- |
| EdiabasLib / Deep OBD | GPLv3 interpreter for BMW PRG/GRP definitions, including D-CAN. Deep OBD's separate BMW coding service is online and targets F-series or newer. | Established local diagnostic interpreter and protocol reference. |
| BMWeb | GPLv3 parser, BEST interpreter and coding dispatcher. Its write wrapper flattens BLOCK layouts before dispatch and checks whether the SGBD can address the blocks distinctly. The dispatcher rejects an unflattened layout. | Reusable architecture and components. The adapter, job runtime and transport bridge need E70 integration and validation. |
| NCSX | NCS Expert data model and IPO/CABI dispatcher. Published hardware tests cover E46 KMB, AKMB and GM5. Authentication and checksum verification have unfinished items. Root license is PolyForm Noncommercial. | Source reference for the factory workflow. Its implementation has not been copied into this GPL fork. |
| BMW NCS Expert / EDIABAS | Existing factory coding runtime and matching data. | A local helper using an owner-supplied compatible installation is the alternative execution route. Its API and script bindings need inspection before integration. |

The target architecture uses a local execution service behind the Windows
interface. Established interpreters and the matched factory procedures
provide the reusable execution path. The Rust backend owns the single
vehicle connection and authorizes a prepared operation for its specific ECU.

## Completed data import on 2026-11-05

The initial coding-only archive accepted 188 variants and lacked CIC.C1A
and the chassis selection tables. A subsequent direct data import resolves
those gaps. The source is the BMW Advanced Tools mirror at commit
`f743fd5cb15e787da7404f2a0b2d1797af79f8ad`. Its README declares SP-DATEN 67.1.
This is a third-party historical source, without an OEM authenticity
attestation. Matching a Git object verifies the retrieved bytes, not the
procedure on a physical vehicle.

The private import contains 347 files (103,166,629 bytes), including 26
coding IPO scripts, CABI.H and 84 PRG definitions. Every file matches its
pinned Git blob and has a local SHA-256 record. No installer or driver from
this source was downloaded or executed. The larger Hugging Face archive
transfer was stopped after stalling; it was never fully downloaded or
verified and is not the basis of this import.

The strict compiler accepted 212 coding variants across 93 module families
and resolved all 23,533 named functions. RDCLCE89.C00 has no usable coding
layout/functions and remains rejected. Every accepted variant's field
identities, locations, masks, indices, units and complete option bytes match
the pinned BMWeb parser. All 213 SGET bindings also match its independent
SGET reader. The SGVT table supplied 183 family/version-selection records.
Their conditions are retained and have not been evaluated against a live
vehicle order. The imported PRGs index 10,123 jobs, all statically readable.
Every script and diagnostic definition referenced by SGET and SGFAM is
present. Routing records do not establish that a module is installed.

The files needed by the three immediate coding targets are present.

| Recorded module | Exact definition | SGET coding script | Saved report coverage |
| --- | --- | --- | --- |
| CIC / CICR, CI 1A | CIC.C1A | A_CIC | All five declared coding blocks match the recorded lengths. |
| Tailgate / HKL_70, CI 13 | HKL_70.C13 | A_E65R | Identity is recorded; the old report lacks a completed coding capture. |
| Cluster / KOMB70, CI 03 | KMBI_E70.C03 | A_E60KMB | Block 3000 is recorded; thirteen other declared coding blocks remain uncaptured. |

The general SGFAM table lists A_E65 for CIC. The exact CIC.C1A SGET row lists
A_CIC. The importer retains both sources and reports the exact row for the
recorded CIC revision. Its digital-speed draft changes only block 3000,
byte 1, from AD to AF in the saved cluster data. The saved CIC report already
contains English UK in slot 2, so its equivalent language draft is a no-op.
This historical report does not prove persistence after vehicle shutdown.

The E70 package contains SGET, SGVT, SGFAM, AT and BR_REF. It does not contain
E70DST.000; the earlier requirement for that file came from a third-party
loader assumption and was incorrect for this package. DST, ZST and ZCSUT
are reported as optional companions. E70's vehicle-order data uses AT.

All 26 matched IPO scripts were decoded offline. Eighteen include numeric
callbacks 0x21, 0x22 and 0x23. Although the Python decoder leaves their names
unresolved, dispatch.js already aliases them to fileopen, fileclose and
filewrite. In the CIC and tailgate scripts these occur in debug helpers.
The earlier audit missed these aliases and the wrapper's flattenBlocked
adapter. An unflattened BLOCK description is rejected; the wrapper supplies
blockStride and checks distinct block addressing before a write. These are
available implementation paths rather than missing manufacturer data.

The earlier offline dispatcher checks passed 41 assertions and its simulated
write-runner checks passed; vehicle-fixture tests were skipped. A subsequent
offline job probe decoded all three matched PRGs with no unresolved jumps.
It ran KOMB70's checksum job without IO and stopped the two modules' write
and reset jobs at their first would-be telegram. With the observed cluster
block, setting BC_DIGITAL_V changes byte 1 from AD to AF and the manufacturer
checksum job changes byte 0 from 05 to 07. This illustrates why the mask-only
draft must not be transmitted directly. These probes bypassed initialization
and do not establish a complete coding transaction, initialized target
address or safe live operation.

The subsequent 1.5.0 integration implements the two reviewed native comfort
paths with complete backups, a protected transport bridge, checksum handling,
verification and original-coding restoration. Static decoding and packet
construction are not execution coverage for a general factory-script runtime.

Eighteen local static-reader and draft tests pass, including conflict
handling, distinct predicate/operation-list formats, variant-specific
selection, corruption rejection and preserving unselected coding bits.
The data import preceded the packaged 1.5.0 release. The owner confirmed the
digital speed change, with read-back of the intended bit and checksum. The
tailgate attempt exposed an unsupported index query. Replaying its recorded
responses through HKL_70's `C_CI_LESEN` job returned C13 via the identity
table. Version 1.5.1 implements that same index source for the matched
controller in the native workflow. The offline draft reader recognizes the
same exact identity and raw rejection in a completed capture. The imported
catalogue and offline interpreter support this analysis during development.

## Vehicle workflow

1. Import the complete local DATEN, SGDAT and ECU directories together.
   Store hashes, coverage, script references and unresolved dependencies.
2. Run an owner-initiated commissioning session for vehicle identity, vehicle
   order, module identities, coding indices and the coding regions declared
   by the matched procedures. Save original coding locally.
3. Show settings for the matched module versions. Stage several named
   changes and calculate differences while preserving unselected bits.
4. Before an approved write, automatically recheck identity, current coding,
   power and operating conditions. Execute the matched procedure.
5. Record each stage, compare read-back with the intended result and provide
   separately reviewed restoration. Check shutdown/startup persistence where
   the procedure requires it.

An unavailable host function, failed command, unexpected response or changed
identity stops execution and retains the outcome. Historical and simulated
data keep their provenance. Imported files and frontend selections must not
grant unrestricted bus access.

The commissioning read supplies a reusable baseline. Later automatic reads
check current state immediately before a change. The owner should import the
data once instead of obtaining a definition file for every option.

## Development usage

Generated catalogues contain BMW-derived definitions and private paths.
They are stored outside the GPL source archive.

```powershell
python scripts/bmw_coding_library.py compile --daten "path/to/DATEN/E70" --data-root "path/to/StandardTools" --ecu "path/to/EDIABAS/ECU" --output "path/to/catalogue.json"
python scripts/bmw_coding_library.py search --library "path/to/catalogue.json" --query TASTER_FBD
python scripts/bmw_coding_library.py draft --library "path/to/catalogue.json" --report "path/to/report.json" --module KMBI_E70.C03 --set BC_DIGITAL_V=aktiv --output "path/to/draft.json"
python -m unittest discover -s scripts -p "test_inspect_*.py"
```

Drafts contain original/proposed bytes, hashes, selections and missing coding
blocks. The compiler supports ordinary single-byte fields and full-byte
buffers. It rejects ambiguous names, overlapping selections, invalid values
and unsupported multi-byte bit fields. Partial reports retain explicit
missing-block lists. Drafts currently have `write_ready=false` and an empty
vehicle-request list. They do not execute vehicle operations.

## Primary sources

- https://github.com/uholeschak/ediabaslib
- https://github.com/uholeschak/ediabaslib/blob/master/docs/BMW_Coding.md
- https://github.com/dader34/BMWeb/tree/e87138ce7e4a2ef9404c3c79e71d31ea7a3ff04b
- https://github.com/emdzej/ncsx/blob/main/docs/STATUS.md
- https://github.com/emdzej/ncsx/blob/main/LICENSE
- https://huggingface.co/datasets/CraigFf/bmw-files/tree/main/coding
- https://git.0x45.cz/em/bmw-advanced-tools/src/commit/f743fd5cb15e787da7404f2a0b2d1797af79f8ad/README.md
