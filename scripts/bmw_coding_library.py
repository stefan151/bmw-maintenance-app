#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compile an entire local NCS coding library and prepare offline coding drafts.

The framed DATEN format and field semantics are documented by BMWeb
(GPL-3.0, dader34/BMWeb, e87138ce7e4a2ef9404c3c79e71d31ea7a3ff04b,
tools/decompile/ncs_daten.py) and NCS Dummy's published DATEN format.
This is an independent strict parser. It never loads executable BMW code,
opens a vehicle interface, downloads data or executes a coding draft.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import tempfile

MAX_FILE = 2 * 1024 * 1024
SCHEMA = "bmw-coding-library/1"
REPORT_BINDINGS = {
    "KMBI_E70": ("KOMB70", 0x60),
    "HKL_70": ("HKL_70", 0x6B),
    "CIC": ("CICR", 0x63),
    "CAS3": ("CAS", 0x40),
    "FRM3_E7X": ("FRM_70", 0x72),
    "JBBFE3R": ("JBBF70", 0x00),
}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def file_digest(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def bounded_bytes(path: Path) -> bytes:
    if path.stat().st_size > MAX_FILE:
        raise ValueError(f"{path.name} exceeds the 2 MiB input limit")
    return path.read_bytes()


class Payload:
    def __init__(self, data: bytes, auftrag: bool = False):
        self.data = data
        self.offset = 0
        self.auftrag = auftrag

    def take(self, size: int) -> bytes:
        if size < 0 or self.offset + size > len(self.data):
            raise ValueError("Truncated DATEN payload")
        value = self.data[self.offset:self.offset + size]
        self.offset += size
        return value

    def scalar(self, code: str):
        if code in ("B", "W", "L"):
            return int.from_bytes(self.take({"B": 1, "W": 2, "L": 4}[code]), "little")
        if code == "S":
            end = self.data.find(b"\0", self.offset)
            if end < 0:
                raise ValueError("Unterminated DATEN string")
            return self.take(end - self.offset + 1)[:-1].decode("latin1")
        if code == "A":
            raw = self.take(self.scalar("B"))
            if self.auftrag:
                # SGET/SGVT use A for a condition, not Cxx's operation list.
                return list(raw)
            if len(raw) % 5:
                raise ValueError("Invalid operation-list length")
            return [[chr(raw[n]), int.from_bytes(raw[n + 1:n + 5], "little")]
                    for n in range(0, len(raw), 5)]
        raise ValueError(f"Unsupported DATEN field type {code!r}")

    def read(self, signature: str) -> list:
        values = []
        pos = 0
        while pos < len(signature):
            code = signature[pos]
            pos += 1
            if code in "{(":
                close = "}" if code == "{" else ")"
                end = signature.find(close, pos)
                if end < 0 or end != pos + 1:
                    raise ValueError("Unsupported compound signature")
                inner = signature[pos]
                pos = end + 1
                if code == "{":
                    present = self.scalar("B")
                    if present not in (0, 1):
                        raise ValueError("Invalid optional-field flag")
                    values.append(self.scalar(inner) if present else None)
                else:
                    count = self.scalar("W")
                    if count > len(self.data):
                        raise ValueError("Invalid repeated-field count")
                    values.append([self.scalar(inner) for _ in range(count)])
            else:
                values.append(self.scalar(code))
        if self.offset != len(self.data):
            raise ValueError("Unconsumed DATEN payload bytes")
        return values


def daten(data: bytes, auftrag: bool = False) -> tuple[dict, list]:
    """Parse every frame in order. Any corrupt or unknown frame rejects the file."""
    if len(data) > MAX_FILE:
        raise ValueError("Oversized DATEN file")
    sections, rows = {}, []
    current = None
    offset = 0
    reading_data = False
    while offset < len(data):
        if offset + 4 > len(data):
            raise ValueError("Truncated DATEN frame")
        size = data[offset]
        frame = data[offset:offset + size + 4]
        if len(frame) != size + 4:
            raise ValueError("Truncated DATEN frame")
        checksum = 0
        for byte in frame:
            checksum ^= byte
        if checksum:
            raise ValueError(f"DATEN checksum mismatch at {offset:#x}")
        kind = int.from_bytes(frame[1:3], "little")
        payload = frame[3:-1]
        offset += len(frame)
        if kind in (0x0100, 0x0200) and not reading_data:
            continue
        if kind == 0x0300 and not reading_data:
            if len(payload) < 3:
                raise ValueError("Truncated section header")
            section_id = int.from_bytes(payload[:2], "little")
            name = Payload(payload[2:]).read("S")[0]
            if section_id in sections or any(s["name"] == name for s in sections.values()):
                raise ValueError("Duplicate DATEN section")
            current = {"name": name, "signature": None, "fields": None}
            sections[section_id] = current
        elif kind == 0x0400 and current is not None and not reading_data:
            if current["signature"] is not None:
                raise ValueError("Duplicate section signature")
            current["signature"] = Payload(payload).read("S")[0]
        elif kind == 0x0500 and current is not None and not reading_data:
            if current["fields"] is not None:
                raise ValueError("Duplicate section field names")
            current["fields"] = Payload(payload).read("S")[0].split(",")
        elif kind == 0xFF00 and not reading_data and not payload:
            reading_data = True
        elif reading_data and kind in sections:
            section = sections[kind]
            if section["signature"] is None:
                raise ValueError("Data section has no signature")
            signature = section["signature"]
            # The E70 selection tables declare A{B}{. Their rows include
            # a final zero extension flag after the optional index. Consume
            # and validate it explicitly; unknown extensions stay rejected.
            extension = auftrag and signature.endswith("A{B}{")
            if extension:
                signature = signature[:-1] + "B"
            values = Payload(payload, auftrag=auftrag).read(signature)
            if extension and values.pop() != 0:
                raise ValueError("Unsupported selection-table extension")
            if len(values) != len(section["fields"] or []):
                raise ValueError("DATEN field-name/value count differs")
            rows.append((section["name"], dict(zip(section["fields"], values))))
        else:
            raise ValueError(f"Unexpected DATEN frame type {kind:#x}")
    if not reading_data or not sections:
        raise ValueError("Missing DATEN schema or data divider")
    return sections, rows


def keywords(path: Path) -> dict[int, str]:
    _, rows = daten(bounded_bytes(path))
    result = {}
    for section, row in rows:
        if section != "SWT_EINTRAG":
            continue
        key, word = row["KEYID"], row["KEYWORD"]
        if key in result:
            raise ValueError(f"Duplicate keyword {key:#x} in {path.name}")
        result[key] = word
    if not result:
        raise ValueError(f"No keywords in {path.name}")
    return result


def compile_module(path: Path, fsw: dict, psw: dict) -> dict:
    raw = bounded_bytes(path)
    _, records = daten(raw)
    groups, fields, coding_indices = [], [], []
    current = None
    declared_name = None
    organisation = None
    for section, row in records:
        if section == "DATEINAME":
            declared_name = row["NAME"]
        elif section == "SGID_CODIERINDEX":
            coding_indices.extend([row["WERT"]] + row.get("WERT2", []))
        elif section == "SPEICHERORG":
            organisation = row
        elif section in ("CODIERDATENBLOCK", "HERSTELLERDATENBLOCK", "RESERVIERTDATENBLOCK"):
            groups.append({"id": row.get("BLOCKNR") or 0, "start": row["WORTADR"],
                           "length": row["BYTEADR"], "name": row["BEZEICHNUNG"],
                           "kind": {"C": "coding", "H": "manufacturer", "R": "reserved"}[section[0]]})
        elif section == "PARZUWEISUNG_FSW":
            current = {
                "id": row["FSW"], "name": fsw.get(row["FSW"]),
                "block": row.get("BLOCKNR") or 0, "offset": row["WORTADR"],
                "width": row["BYTEADR"], "masks": row["MASKE"],
                "index": row.get("INDEX"), "unit": row.get("EINHEIT"),
                "options": [],
            }
            fields.append(current)
        elif section == "PARZUWEISUNG_PSW1":
            if current is None:
                raise ValueError("Parameter has no preceding function")
            current["options"].append({"id": row["PSW"], "name": psw.get(row["PSW"]),
                                       "data": bytes(row["DATUM"]).hex().upper()})
        elif section == "PARZUWEISUNG_PSW2":
            if current is None or not current["options"]:
                raise ValueError("Continuation has no preceding parameter")
            current["options"][-1]["data"] += bytes(row["DATUM"]).hex().upper()
    if declared_name is None or declared_name.upper() != path.name.upper():
        raise ValueError("DATEN filename differs from declared module")
    if not organisation or not coding_indices or not fields:
        raise ValueError("Missing coding organisation, index or functions")
    if int(path.suffix[2:], 16) not in coding_indices:
        raise ValueError("Filename and declared coding indices differ")
    return {"file": path.name.upper(), "sha256": digest(raw),
            "coding_indices": sorted(set(coding_indices)), "organisation": organisation,
            "groups": groups, "fields": fields, "frame_validation": "all_frames_checked"}


def table_file(folder: Path, kind: str) -> Path:
    files = [p for p in folder.iterdir()
             if re.fullmatch(rf"SWT{kind}\d+\.dat", p.name, re.I)]
    if len(files) != 1:
        raise ValueError(f"Expected exactly one {kind} keyword table in {folder}")
    return files[0]


def selection_tables(lookup: dict[str, Path]) -> dict:
    """Retain exact variant bindings and conditions without assuming equipment."""
    variants, versions, errors = [], [], []
    for filename in ("E70SGET.000", "E70SGVT.000"):
        if filename not in lookup:
            continue
        try:
            _, rows = daten(bounded_bytes(lookup[filename]), auftrag=True)
            for section, row in rows:
                if filename == "E70SGET.000" and section.startswith("SGAUSWAHL_"):
                    script = row.get("CABD", "")
                    sgbd = row.get("SGBD", "")
                    variants.append({
                        "definition": f'{row["SGNAME"]}.{row["CBD"]}',
                        "family": row["UMRSG"], "script": script, "sgbd": sgbd,
                        "condition_hex": bytes(row["AUFTRAGSAUSDRUCK"]).hex().upper(),
                        "index": row["INDEX"], "condition_evaluated": False,
                        "script_present": script.upper() + ".IPO" in lookup,
                        "sgbd_present": any(sgbd.upper() + suffix in lookup for suffix in (".PRG", ".GRP")),
                    })
                elif filename == "E70SGVT.000" and section == "AUFTRAGSAUSDRUCK":
                    versions.append({
                        "family": row["SG_FAM"], "coding_variant": row["CBD"],
                        "condition_hex": bytes(row["AUFTRAGSAUSDRUCK"]).hex().upper(),
                        "index": row["INDEX"], "condition_evaluated": False,
                    })
        except (ValueError, KeyError, TypeError) as error:
            errors.append({"file": filename, "error": str(error)})
            # A partially decoded table cannot supply variant bindings.
            if filename == "E70SGET.000":
                variants.clear()
            else:
                versions.clear()
    return {"variant_dispatchers": variants, "variant_selection": versions,
            "invalid_selection_tables": errors}


def audit_data(root: Path, ecu: Path | None) -> dict:
    """Inventory all selected inputs once, including script/routing gaps."""
    paths = sorted(p for p in root.rglob("*") if p.is_file())
    by_name = {}
    for path in paths:
        by_name.setdefault(path.name.upper(), []).append(path)
    lookup, duplicates, conflicts = {}, [], []
    for name, matches in by_name.items():
        if len(matches) == 1:
            lookup[name] = matches[0]
            continue
        hashes = {file_digest(path) for path in matches}
        entry = {"file": name, "paths": [str(p.relative_to(root)) for p in matches]}
        if len(hashes) == 1:
            lookup[name] = matches[0]
            duplicates.append({**entry, "sha256": hashes.pop()})
        else:
            # A basename alone must never select between different revisions.
            conflicts.append(entry)
    dependencies = [
        "BR_REF.DAT", "E70SGET.000", "E70SGVT.000",
        "E70SGFAM.DAT", "E70AT.000",
    ]
    missing = [name for name in dependencies if name not in lookup]
    dispatchers = []
    family = lookup.get("E70SGFAM.DAT")
    if family:
        for line in bounded_bytes(family).decode("latin1").splitlines():
            parts = line.split()
            if len(parts) >= 4 and parts[0] == "S":
                module, script, sgbd = parts[1:4]
                script_file = lookup.get(script.upper() + ".IPO")
                diagnostic = [lookup[name] for name in (sgbd.upper() + ".PRG", sgbd.upper() + ".GRP")
                              if name in lookup]
                dispatchers.append({"module": module, "script": script,
                                    "sgbd": sgbd, "script_present": script_file is not None,
                                    "script_sha256": file_digest(script_file) if script_file else None,
                                    "sgbd_present": bool(diagnostic),
                                    "diagnostic_files": [{"file": p.name, "sha256": file_digest(p)}
                                                         for p in diagnostic]})
    prgs, invalid, routing = [], [], []
    if ecu is not None:
        # Reuse the existing static reader. No BMW instructions are executed.
        from importlib.util import module_from_spec, spec_from_file_location
        spec = spec_from_file_location("bmw_definition_reader", Path(__file__).with_name("inspect-bmw-definitions.py"))
        reader = module_from_spec(spec)
        spec.loader.exec_module(reader)
        for path in sorted(ecu.rglob("*")):
            if path.is_file() and path.suffix.lower() == ".prg":
                try:
                    entry = reader.Definition(path).catalogue()
                    prgs.append(entry)
                    if path.name.upper() == "T_GRTB.PRG":
                        routing = reader.Definition(path).tables(["ZUORDNUNGSTABELLE"])["ZUORDNUNGSTABELLE"]["rows"]
                except (ValueError, OSError, UnicodeError) as error:
                    invalid.append({"file": path.name, "error": str(error)})
    return {
        "data_files": len(paths), "missing_chassis_files": missing,
        "missing_optional_chassis_files": [
            # E70's factory package uses SGVT/SGET and FA/AT. Some third-party
            # loaders require a DST table; its absence is not a missing E70 file.
            name for name in ("E70DST.000", "E70ZST.000", "E70ZCSUT.000", "E70CVT.000", "E70AT.M00", "E70AT.ZUS")
            if name not in lookup
        ],
        "coding_dispatchers": dispatchers,
        "ambiguous_chassis_files": [entry["file"] for entry in conflicts if entry["file"] in dependencies],
        "identical_duplicate_files": duplicates,
        "conflicting_files": conflicts,
        **selection_tables(lookup),
        "ecu_routing": routing,
        "ipo_files": sorted(p.name for p in paths if p.suffix.lower() == ".ipo"),
        "ecu_definitions": prgs, "invalid_ecu_definitions": invalid,
        "execution_ready": False,
        "execution_status": "Coding executor integration and vehicle validation required",
    }


def compile_library(folder: Path, data_root: Path, ecu: Path | None = None) -> dict:
    fsw_file, psw_file = table_file(folder, "FSW"), table_file(folder, "PSW")
    if re.search(r"\d+", fsw_file.stem)[0] != re.search(r"\d+", psw_file.stem)[0]:
        raise ValueError("FSW/PSW keyword table families differ")
    fsw, psw = keywords(fsw_file), keywords(psw_file)
    modules, rejected = [], []
    for path in sorted(folder.iterdir()):
        if path.is_file() and re.fullmatch(r".+\.C[0-9A-F]{2}", path.name, re.I):
            try:
                modules.append(compile_module(path, fsw, psw))
            except (ValueError, KeyError, TypeError) as error:
                rejected.append({"file": path.name, "error": str(error)})
    if not modules:
        raise ValueError("No valid coding definitions were found")
    return {
        "schema": SCHEMA, "chassis": folder.name.upper(),
        "tables": [{"file": p.name, "sha256": digest(bounded_bytes(p))} for p in (fsw_file, psw_file)],
        "modules": modules, "rejected_modules": rejected,
        "audit": audit_data(data_root, ecu),
        "counts": {
            "module_families": len({m["file"].split(".")[0] for m in modules}),
            "coding_variants": len(modules),
            "functions": sum(len(m["fields"]) for m in modules),
            "named_functions": sum(f["name"] is not None for m in modules for f in m["fields"]),
            "rejected_variants": len(rejected),
        },
    }


def snapshot(report: dict, definition: dict) -> tuple[dict, dict[int, bytes]]:
    # Match the profiles already captured by this application's normal scan.
    family = definition["file"].split(".")[0]
    if family not in REPORT_BINDINGS:
        raise ValueError("This report format has no module binding for the selected family")
    profile, address = REPORT_BINDINGS[family]
    identities = [i for i in report.get("identities", [])
                  if i.get("address") == address and i.get("profile") == profile
                  and i.get("coding_index") in definition["coding_indices"]]
    if len(identities) != 1:
        raise ValueError("A unique matching ECU identity and coding index are required")
    captures = [c for c in report.get("module_details", []) if c.get("address") == address]
    if len(captures) != 1 or not captures[0].get("finished"):
        raise ValueError("A completed matching module capture is required")
    capture = captures[0]
    identity_items = [i for i in capture["items"] if i["request"] == "1A 80" and not i.get("error")]
    if (len(identity_items) != 1 or identity_items[0].get("data") != identities[0]["raw_record"]
            or identity_items[0].get("response") != f"5A 80 {identity_items[0].get('data')}"):
        raise ValueError("Capture and recorded module identity differ")
    ci = identities[0]["coding_index"]
    index_items = [i for i in capture["items"] if i["request"] == "1A 9B" and not i.get("error")]
    index_response = index_items[0].get("response") if len(index_items) == 1 else None
    if index_response != f"5A 9B {ci:02X}":
        # HKL_70 C_CI_LESEN can use the preceding complete identity table.
        # Match the same raw identity and unsupported reply as the native app.
        identity_data = identity_items[0]["data"]
        raw = bytes.fromhex(identity_data) if isinstance(identity_data, str) else b""
        hkl_fallback = (definition["file"].upper() == "HKL_70.C13" and ci == 0x13
                and index_response == "7F 1A 12"
                and len(raw) in (29, 58)
                and raw.startswith(bytes.fromhex("00 00 07 31 74 19 10 13 0D 70 53 51")))
        body_fallback = False
        if index_response == "7F 1A 12" and family in {"CAS3", "FRM3_E7X", "JBBFE3R"} and len(raw) in (29, 58):
            profiles = json.loads(Path(__file__).with_name("factory_profiles.json").read_text())
            body_fallback = any(
                p["address"] == address and p["coding"] == ci
                and raw[:6].hex().lstrip("0") == p["part"]
                and raw[6] == p["hardware"] and raw[7] == ci
                and int.from_bytes(raw[8:10], "big") == p["diagnostic"]
                and raw[10:12] == p["variant"].encode("ascii")
                for p in profiles
            )
        if not (hkl_fallback or body_fallback):
            raise ValueError("Coding index could not be confirmed from the recorded responses")
    blocks = {}
    for item in capture["items"]:
        request = bytes.fromhex(item["request"])
        if len(request) != 3 or request[0] != 0x22 or not item.get("coding_block") or item.get("error"):
            continue
        data = bytes.fromhex(item["data"])
        if bytes.fromhex(item["response"]) != bytes([0x62]) + request[1:] + data:
            raise ValueError("Saved coding response differs from its payload")
        block = int.from_bytes(request[1:], "big")
        lengths = [g["length"] for g in definition["groups"]
                   if g["id"] == block and g["start"] == 0 and g["kind"] == "coding"]
        if lengths != [len(data)] or block in blocks:
            raise ValueError("Duplicate coding block or mismatched definition length")
        blocks[block] = data
    return identities[0], blocks


def vehicle_coverage(library: dict, report: dict) -> list:
    definitions = {m["file"]: m for m in library["modules"]}
    bindings = library["audit"].get("variant_dispatchers", [])
    result = []
    for identity in report.get("identities", []):
        match = next((name for name, (profile, address) in REPORT_BINDINGS.items()
                      if identity.get("profile") == profile and identity.get("address") == address), None)
        candidates = [binding for binding in bindings
                      if identity.get("profile") and binding["sgbd"].upper() == identity["profile"].upper()
                      and binding["definition"].upper().endswith(f'.C{identity["coding_index"]:02X}')]
        entry = {"address": identity["address"], "profile": identity.get("profile"),
                 "coding_index": identity["coding_index"], "write_ready": False}
        filenames = {binding["definition"].upper() for binding in candidates}
        if match is None and len(filenames) != 1:
            entry["status"] = "No unique factory coding binding for the recorded profile and index"
        else:
            filename = f'{match}.C{identity["coding_index"]:02X}' if match else filenames.pop()
            entry["required_definition"] = filename
            entry["definition_present"] = filename in definitions
            entry["factory_variant_bindings"] = [b for b in candidates if b["definition"].upper() == filename]
            if filename in definitions:
                try:
                    _, blocks = snapshot(report, definitions[filename])
                    entry["captured_blocks"] = [f"{b:04X}" for b in sorted(blocks)]
                    required = {g["id"] for g in definitions[filename]["groups"] if g["kind"] == "coding"}
                    entry["missing_blocks"] = [f"{b:04X}" for b in sorted(required - set(blocks))]
                    entry["status"] = "Saved capture indexed"
                except ValueError as error:
                    entry["status"] = str(error)
            else:
                entry["status"] = "The exact coding definition is absent"
        result.append(entry)
    return result


def offline_draft(library: dict, report: dict, filename: str, edits: list[str]) -> dict:
    if library.get("schema") != SCHEMA or library.get("chassis") != "E70":
        raise ValueError("Expected an E70 coding library")
    definitions = [m for m in library["modules"] if m["file"] == filename.upper()]
    if len(definitions) != 1:
        raise ValueError("Select one exact coding definition")
    definition = definitions[0]
    if definition["organisation"] != {"STRUKTUR": "BYTE", "TYP": "BLOCK"}:
        raise ValueError("Offline drafts currently require byte-organized coding blocks")
    identity, blocks = snapshot(report, definition)
    after = {key: bytearray(value) for key, value in blocks.items()}
    claimed = {}
    selections = []
    for edit in edits:
        name, separator, option = edit.partition("=")
        if not separator:
            raise ValueError("An edit must use FUNCTION=parameter")
        fields = [f for f in definition["fields"] if f["name"] == name]
        if len(fields) != 1:
            raise ValueError(f"Function {name!r} is missing or indexed/ambiguous")
        field = fields[0]
        choices = [p for p in field["options"] if p["name"] == option]
        if len(choices) != 1:
            raise ValueError(f"Parameter {option!r} is missing or ambiguous for {name}")
        block, offset, width = field["block"], field["offset"], field["width"]
        masks = field["masks"]
        value = bytes.fromhex(choices[0]["data"])
        if block not in after or offset + width > len(after[block]):
            raise ValueError(f"The saved report is missing the complete block for {name}")
        if len(masks) != width or len(value) != width or not width:
            raise ValueError(f"{name} requires an unsupported field encoding")
        if width > 1 and any(mask != 0xFF for mask in masks):
            raise ValueError(f"{name} requires a multi-byte bit-field encoder")
        for n, (mask, byte) in enumerate(zip(masks, value)):
            if not mask:
                raise ValueError("An empty bit mask cannot be edited")
            shift = (mask & -mask).bit_length() - 1
            normalized = mask >> shift
            if normalized & (normalized + 1) or byte & ~normalized:
                raise ValueError("Value does not fit a contiguous field mask")
            location = (block, offset + n)
            if claimed.get(location, 0) & mask:
                raise ValueError("Staged edits overlap or repeat")
            claimed[location] = claimed.get(location, 0) | mask
            after[block][offset + n] = (after[block][offset + n] & ~mask) | (byte << shift)
        selections.append({"function": name, "parameter": option, "block": f"{block:04X}"})
    changes = []
    for block, before in blocks.items():
        proposed = bytes(after[block])
        if before != proposed:
            changes.append({"block": f"{block:04X}", "before": before.hex(" ").upper(),
                            "after": proposed.hex(" ").upper(), "before_sha256": digest(before),
                            "after_sha256": digest(proposed),
                            "changed_offsets": [n for n, (a, b) in enumerate(zip(before, proposed)) if a != b]})
    captured = set(blocks)
    required = {g["id"] for g in definition["groups"] if g["kind"] == "coding"}
    snapshot_bytes = bytes.fromhex(identity["raw_record"]) + b"".join(
        block.to_bytes(2, "big") + len(data).to_bytes(2, "big") + data
        for block, data in sorted(blocks.items())
    )
    return {
        "schema": "bmw-offline-coding-draft/1", "mode": report.get("mode"),
        "report_id": report.get("id"), "definition": filename.upper(),
        "definition_sha256": definition["sha256"], "identity": identity,
        "snapshot_sha256": digest(snapshot_bytes),
        "selections": selections, "changes": changes,
        "missing_coding_blocks": [f"{b:04X}" for b in sorted(required - captured)],
        "write_ready": False, "vehicle_requests": [],
        "status": "Offline draft. Requires a fresh complete backup and verified coding executor.",
    }


def save_json(path: Path, data: dict) -> None:
    """Publish complete JSON atomically, preserving an existing file on failure."""
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False, encoding="utf-8") as stream:
            temporary = Path(stream.name)
            json.dump(data, stream, indent=2, ensure_ascii=True)
            stream.write("\n")
        temporary.replace(path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    compile_cmd = commands.add_parser("compile", help="Compile a whole chassis directory in one pass")
    compile_cmd.add_argument("--daten", type=Path, required=True)
    compile_cmd.add_argument("--data-root", type=Path)
    compile_cmd.add_argument("--ecu", type=Path)
    compile_cmd.add_argument("--report", type=Path, help="Audit an existing report against every known family binding")
    compile_cmd.add_argument("--output", type=Path, required=True)
    draft_cmd = commands.add_parser("draft", help="Prepare an offline draft from a saved vehicle report")
    draft_cmd.add_argument("--library", type=Path, required=True)
    draft_cmd.add_argument("--report", type=Path, required=True)
    draft_cmd.add_argument("--module", required=True)
    draft_cmd.add_argument("--set", action="append", required=True, dest="edits")
    draft_cmd.add_argument("--output", type=Path, required=True)
    search_cmd = commands.add_parser("search", help="Search all imported module variants and function names")
    search_cmd.add_argument("--library", type=Path, required=True)
    search_cmd.add_argument("--query", required=True)
    args = parser.parse_args()
    if args.command == "compile":
        for source in (args.daten, args.data_root, args.ecu):
            if source is not None and args.output.resolve().is_relative_to(source.resolve()):
                raise ValueError("Write the compiled library outside the source-data folders")
        result = compile_library(args.daten, args.data_root or args.daten, args.ecu)
        if args.report:
            report = json.loads(args.report.read_text(encoding="utf-8-sig"))
            result["audit"]["vehicle_coverage"] = vehicle_coverage(result, report)
        summary = result["counts"]
    elif args.command == "draft":
        if args.output.resolve() in (args.library.resolve(), args.report.resolve()):
            raise ValueError("A draft cannot overwrite its source library or report")
        library = json.loads(args.library.read_text(encoding="utf-8-sig"))
        report = json.loads(args.report.read_text(encoding="utf-8-sig"))
        result = offline_draft(library, report, args.module, args.edits)
        summary = {"changed_blocks": len(result["changes"]), "write_ready": False}
    else:
        library = json.loads(args.library.read_text(encoding="utf-8-sig"))
        query = args.query.casefold()
        for module in library["modules"]:
            for field in module["fields"]:
                if query in (module["file"] + " " + (field["name"] or "")).casefold():
                    print(json.dumps({"module": module["file"], "function": field["name"],
                                      "options": [o["name"] for o in field["options"]]}))
        return
    save_json(args.output, result)
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
