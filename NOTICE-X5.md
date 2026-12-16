# BMW X5 Diagnostic Center

Copyright (C) 2026 BMW X5 Diagnostic Center contributors.
Derived from BeeEmUu, Copyright (C) 2025–2026 BeeEmUu Contributors.
Upstream: https://github.com/ohgeeceee/beemuu
Audited base: c1ede90 (feat: integrate self-hosted admin panel, #368).

This modified application is free software under **GPL-3.0-or-later**.
See LICENSE for the complete license. There is no warranty.
Keep this notice, LICENSE, and the corresponding source with redistributed
builds. The original upstream source and notices are retained in this fork;
the dedicated interface is in x5-ui and the product backend is in
src-tauri/src/x5. The transport and protocol changes are documented in
docs/X5-AUDIT.md.

This is independent personal diagnostic software, not an official BMW product.
BMW and X5 names identify the intended vehicle; no affiliation is implied.
The existing BeeEmUu icon is retained with its upstream source and license.

Standard OBD-II formulas were independently implemented from the documented
PID definitions, cross-checked against the python-OBD project (GPL-2.0-or-later):
https://github.com/brendan-w/python-OBD/blob/master/obd/commands.py
https://github.com/brendan-w/python-OBD/blob/master/obd/UnitsAndScaling.py
No python-OBD runtime or proprietary BMW diagnostic database is bundled.

Third-party Rust/JavaScript dependency notices and licenses remain in their
packages and Cargo.lock/package-lock.json. Microsoft WebView2 is a separate
Microsoft runtime included in the offline installer under Microsoft's terms.

E-series read request/address facts were cross-checked against the public
EdiabasX SGBD reference by emdzej. A public E70 CIC capture by yarik-vv was
used only to select five bounded read-block addresses; none of its coding
values or vehicle identifiers are bundled. Sources and limits are listed in
docs/X5-MODULE-PROFILES.md. No proprietary BMW executable/data package is
included in the application.

Version 1.1.0 independently reconstructs the single CIC.C1A language-slot
transition from public before/after traces by yarik-vv. Only factual mapping
constants are incorporated, not another vehicle's coding image. The guarded
operation and limitations are documented in docs/X5-ENGLISH-SERVICE.md.

Version 1.2.0 extracts factual CICR master-copy/reference-CRC request constants
from the owner-supplied diagnostic definition. The BMW file and full job code
are not redistributed or required at runtime. The original offline Python
reader uses BEST format facts documented by lpcvoid's GPL-3.0 bmw-better-vm
(2020), commit 7b1fe6a957f8d41dcb53e505b8180477c7f4c4d5. No third-party VM,
BMW interpreter or generic job runner is included in the application.
See docs/X5-CIC-SAVE-EVIDENCE.md for provenance, checks and validation limits.

The same offline process extracted factual LMV_84 service/counter and D73N57D0
DPF measurement constants from the owner's supplied files. H200/H300 variants
were compared, not blindly selected. No proprietary interpreter, file or full
job disassembly is shipped. See docs/X5-VTG-DPF-RESEARCH.md for hashes, exact
codec scope, independent guards and pending physical-validation limits.

Version 1.3.0 extracts factual KOMB70 first-block read and E70 assignment
constants from the owner's local library. No PRG interpreter, proprietary
file, parameter map, complete disassembly or vehicle coding image is bundled.
The DPF and personalisation guides cite BMW/HELLA and BimmerCode primary
references. These are references, not dependencies or affiliations.

Version 1.5.0 implements a shared native comfort-coding workflow using factual
KMBI_E70.C03/HKL_70.C13 mappings, the manufacturer's checksum and fixed coding
write/restart semantics. Matching E70 data was inspected privately at pinned
revision f743fd5cb15e787da7404f2a0b2d1797af79f8ad of the BMW Advanced Tools
mirror. BMWeb (GPLv3), revision e87138ce7e4a2ef9404c3c79e71d31ea7a3ff04b,
was used as an offline parser/runtime reference. Its runtime, BMW bytecode,
coding images and proprietary data files are not bundled. The independent
importer and native implementation retain their GPL-3.0-or-later notices.
See docs/X5-COMFORT-CODING.md and docs/X5-CODING-ENGINE.md.

Version 2.0.0 bundles the BMWeb BEST/2 interpreter and selected offline
compiler sources under GPLv3 from the revision above. Corresponding source and
the original BMWeb license are in vendor/bmweb. The Windows installer includes
private Node.js and Python runtimes with their licenses in x5-runtime.
Matching BMW definitions are imported from local files. The replay helper
decodes approved recorded exchanges under the Rust application.
