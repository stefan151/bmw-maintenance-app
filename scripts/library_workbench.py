#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Desktop library queries and offline drafts. This helper has no vehicle I/O."""
import argparse
import json
from pathlib import Path
import re
import sys

from bmw_coding_library import SCHEMA, compile_library, digest, offline_draft, save_json, snapshot


CATALOGUE_LIMIT = 64 * 1024 * 1024
DEFINITION = re.compile(r"[A-Z0-9_]{1,32}\.C[0-9A-F]{2}\Z")
HASH = re.compile(r"[0-9a-f]{64}\Z")

# Candidate matches established from the recorded E70 identities and SGET.
# These matches are for browsing. Only snapshot() can supply observed bytes.
FAMILIES = {
    "D73N57D0": (0x12, "DDE731"),
    "CAS": (0x40, "CAS3"),
    "KOMB70": (0x60, "KMBI_E70"),
    "CICR": (0x63, "CIC"),
    "HKL_70": (0x6B, "HKL_70"),
    "FRM_70": (0x72, "FRM3_E7X"),
    "JBBF70": (0x00, "JBBFE3R"),
}
GUIDED = {
    "SERVICE_HISTORY": ("iDrive service history", "Show the factory service-history menu."),
    "VOL_MAX_ON": ("iDrive startup volume", "Limit the volume when iDrive starts."),
    "CDMM_USB_COVER_ART": ("USB cover art", "Show album artwork for supported USB media."),
    "BC_DIGITAL_V": ("Digital speed page", "Show a numeric speed page in the board computer."),
    "BC_DIGITAL_V_KORREKTUR": ("Digital speed correction", "Apply the factory correction to the digital page."),
    "BC_LEERZEILE": ("Empty board-computer page", "Include a blank page in the board computer."),
    "TASTER_FBD": ("Tailgate key control", "One of the two factory flags used for remote closing."),
    "SCH_FBD": ("Tailgate key closing", "One of the two factory flags used for remote closing."),
    "KOMFORTOEFFNUNG_FB": ("Remote window opening", "Open supported windows by holding unlock."),
    "KOMFORTSCHLIESSUNG_FB": ("Remote window closing", "Close supported windows by holding lock."),
    "WELCOME_LIGHT_ACTIVE": ("Welcome lights", "Use the installed welcome lighting."),
    "ASP_KOMFORT_EINKLAPP": ("Comfort mirror folding", "Fold electrically folding mirrors with comfort closing."),
    "INTERVAL_HECKWISCHER": ("Rear wiper interval", "Change the interval of the rear wiper."),
    "HECKWISCHER_EIN_RUECKWGAN": ("Rear wiper in reverse", "Enable the supported automatic reverse-wipe behavior."),
}


def read_bytes(path: Path, limit: int) -> bytes:
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if not data or len(data) > limit:
        raise ValueError("The selected file is empty or exceeds its size limit")
    return data


def load_library(path: Path) -> tuple[dict, str]:
    raw = read_bytes(path, CATALOGUE_LIMIT)
    library = json.loads(raw.decode("utf-8-sig"))
    check_library(library)
    return library, digest(raw)


def check_library(library: dict) -> None:
    if library["schema"] != SCHEMA or library["chassis"] != "E70":
        raise ValueError("Select a compiled BMW E70 coding library")
    modules = library["modules"]
    if not isinstance(modules, list) or not 1 <= len(modules) <= 1024:
        raise ValueError("Invalid module inventory")
    seen = set()
    for module in modules:
        name = module["file"]
        if not DEFINITION.fullmatch(name) or name in seen or not HASH.fullmatch(module["sha256"]):
            raise ValueError("Invalid or duplicate module definition")
        seen.add(name)
        if len(module["groups"]) > 512 or len(module["fields"]) > 2048:
            raise ValueError(f"Definition {name} exceeds its layout limits")
        for field in module["fields"]:
            if (field["name"] is not None and
                    (not isinstance(field["name"], str) or len(field["name"]) > 160)):
                raise ValueError(f"Invalid function name in {name}")
            if (not 0 <= field["block"] <= 65535 or not 0 <= field["offset"] <= 65535
                    or not 1 <= field["width"] <= 256
                    or not 1 <= len(field["masks"]) <= field["width"]
                    or any(type(mask) is not int or not 0 <= mask <= 255 for mask in field["masks"])
                    or len(field["options"]) > 512):
                raise ValueError(f"Invalid function layout in {name}")
            for option in field["options"]:
                if (option["name"] is not None and
                        (not isinstance(option["name"], str) or len(option["name"]) > 160)):
                    raise ValueError(f"Invalid option name in {name}")
                if len(option["data"]) > 512:
                    raise ValueError(f"Option exceeds its size limit in {name}")
                bytes.fromhex(option["data"])


def vehicle_matches(report: dict) -> dict:
    matched = {}
    for identity in report.get("identities", []):
        binding = FAMILIES.get(identity.get("profile"))
        if not binding or identity.get("address") != binding[0]:
            continue
        name = f"{binding[1]}.C{identity['coding_index']:02X}"
        matched[name] = identity
    return matched


def module_summary(module: dict, matches: dict, report: dict) -> dict:
    name = module["file"]
    identity = matches.get(name)
    blocks = {}
    if identity is not None:
        try:
            _, blocks = snapshot(report, module)
        except ValueError:
            pass
    needed = {g["id"] for g in module["groups"] if g["kind"] == "coding"}
    return {
        "definition": name,
        "sha256": module["sha256"],
        "functions": len(module["fields"]),
        "address": identity["address"] if identity else None,
        "captured_blocks": len(blocks),
        "expected_blocks": len(needed),
        "missing_blocks": [f"{b:04X}" for b in sorted(needed - blocks.keys())],
    }, blocks


def field_row(field: dict, blocks: dict, unique: bool) -> dict:
    block = blocks.get(field["block"])
    start, width = field["offset"], field["width"]
    options = [o for o in field["options"] if isinstance(o["name"], str)]
    current = None
    masks = field["masks"]
    observed = block is not None and start + width <= len(block) and len(masks) == width
    editable = bool(unique and observed and all(masks) and
                    (width == 1 or all(mask == 255 for mask in masks)))
    if observed and all(masks):
        shifts = [(mask & -mask).bit_length() - 1 for mask in masks]
        value = bytes((block[start+i] & mask) >> shifts[i] for i, mask in enumerate(masks))
        known = [o["name"] for o in options if bytes.fromhex(o["data"]) == value]
        current = known[0] if len(known) == 1 else f"Raw value {value.hex(' ').upper()}"
    label, detail = GUIDED.get(field["name"], (None, None))
    return {
        "name": field["name"],
        "label": label,
        "detail": detail,
        "current": current,
        "block": f"{field['block']:04X}",
        "offset": start,
        "options": [o["name"] for o in options],
        "draftable": editable,
    }


def browse(library: dict, checksum: str, report: dict, request: dict) -> dict:
    matches = vehicle_matches(report)
    modules = library["modules"]
    view = {
        "sha256": checksum,
        "module_count": len(modules),
        "function_count": sum(len(m["fields"]) for m in modules),
        "report_id": report.get("id"),
        "report_mode": report.get("mode"),
        "definitions": [
            {"name": m["file"], "matched": m["file"] in matches}
            for m in sorted(modules, key=lambda m: (m["file"] not in matches, m["file"]))
        ],
    }
    definition = request.get("definition")
    if not definition:
        return view
    module = next((m for m in modules if m["file"] == definition), None)
    if module is None:
        raise ValueError("Definition is unavailable in this library")
    summary, blocks = module_summary(module, matches, report)
    query = request.get("query", "").casefold()[:160]
    expert = request.get("expert") is True
    page = request.get("page", 0)
    if type(page) is not int or not 0 <= page < 100:
        raise ValueError("Invalid catalogue page")
    fields = [f for f in module["fields"] if f["name"]]
    counts = {}
    for f in fields:
        counts[f["name"]] = counts.get(f["name"], 0) + 1
    found = [f for f in fields if (expert or f["name"] in GUIDED) and
             query in f"{f['name']} {' '.join(GUIDED.get(f['name'], ())) }".casefold()]
    view.update(summary=summary, total=len(found), page=page, fields=[
        field_row(f, blocks, counts[f["name"]] == 1) for f in found[page*24:(page+1)*24]
    ])
    return view


def run() -> dict:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("browse", "import", "compile", "draft"))
    parser.add_argument("--library", type=Path, required=True)
    parser.add_argument("--source", type=Path)
    parser.add_argument("--daten", type=Path)
    parser.add_argument("--data-root", type=Path)
    parser.add_argument("--ecu", type=Path)
    args = parser.parse_args()
    if args.action == "import":
        library, _ = load_library(args.source)
        save_json(args.library, library)
    if args.action == "compile":
        if not args.daten.is_dir() or not args.data_root.is_dir() or (args.ecu and not args.ecu.is_dir()):
            raise ValueError("Select existing BMW data directories")
        library = compile_library(args.daten, args.data_root, args.ecu)
        if not library["modules"]:
            raise ValueError("The selected folder contains no usable E70 coding definitions")
        check_library(library)
        save_json(args.library, library)
    library, checksum = load_library(args.library)
    if args.action in ("import", "compile"):
        return browse(library, checksum, {}, {})
    raw = sys.stdin.buffer.read(20 * 1024 * 1024 + 1)
    if len(raw) > 20 * 1024 * 1024:
        raise ValueError("Diagnostic evidence exceeds the helper limit")
    request = json.loads(raw)
    report = request.get("report") or {}
    if args.action == "browse":
        return browse(library, checksum, report, request)
    if checksum != request.get("library_sha256"):
        raise ValueError("The library has changed. Reload the catalogue before staging.")
    edits = request["edits"]
    if not report or not 1 <= len(edits) <= 16 or sum(map(len, edits.values())) > 128:
        raise ValueError("Select a report and between 1 and 128 options")
    return {
        "schema": "bmw-x5-staged-coding/1",
        "library_sha256": checksum,
        "report_id": report["id"],
        "mode": report["mode"],
        "write_ready": False,
        "drafts": [
            offline_draft(library, report, name, selections)
            for name, selections in sorted(edits.items())
        ],
    }


if __name__ == "__main__":
    try:
        print(json.dumps(run(), ensure_ascii=True, separators=(",", ":")))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, OverflowError) as error:
        print(f"Factory library: {str(error)[:1200]}", file=sys.stderr)
        sys.exit(1)
